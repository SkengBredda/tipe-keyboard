//! The TSF text service: watches edits, finds the English word before the cursor and
//! drives the bubble.

use std::cell::{Cell, RefCell};
use std::io::Write;
use std::rc::Rc;
use std::sync::atomic::Ordering;
use std::sync::{Mutex, OnceLock};

use tipe_core::{context, sentence, Dictionary, Entry, Form, Suggester, WordTracker};
use tipe_settings::{FirstForm, Settings};
use windows::core::{implement, IUnknown, Interface, Result, VARIANT};
use windows::Win32::Foundation::{BOOL, POINT, RECT};
use windows::Win32::Graphics::Gdi::ClientToScreen;
use windows::Win32::System::Com::CoTaskMemFree;
use windows::Win32::UI::TextServices::{
    ITfContext, ITfDocumentMgr, ITfEditRecord, ITfEditSession, ITfEditSession_Impl, ITfInputScope,
    ITfRange, ITfSource, ITfTextEditSink, ITfTextEditSink_Impl, ITfTextInputProcessor,
    ITfTextInputProcessor_Impl, ITfThreadMgr, ITfThreadMgrEventSink, ITfThreadMgrEventSink_Impl,
    GUID_PROP_INPUTSCOPE, IS_ALPHANUMERIC_PIN, IS_NUMERIC_PASSWORD, IS_NUMERIC_PIN, IS_PASSWORD,
    IS_PRIVATE, TF_ANCHOR_END, TF_ANCHOR_START, TF_DEFAULT_SELECTION, TF_ES_ASYNCDONTCARE,
    TF_ES_READWRITE, TF_SELECTION,
};
use windows::Win32::UI::WindowsAndMessaging::{GetGUIThreadInfo, GUITHREADINFO};
use windows_core::IUnknownImpl;

use crate::bubble::{Bubble, Kind, Line, Replace};
use crate::com::OBJECTS;

/// How many characters before the cursor Tipe reads to find the current word and its sentence.
const LOOK_BACK: i32 = 400;
const TF_INVALID_COOKIE: u32 = u32::MAX;

fn dictionary() -> &'static Dictionary {
    static DICT: OnceLock<Dictionary> = OnceLock::new();
    DICT.get_or_init(Dictionary::bundled)
}

/// Suggestions and learned history, shared by every text service in this process.
struct Learning {
    suggester: Suggester,
    history_version: u32,
}

fn learning(settings: &Settings) -> std::sync::MutexGuard<'static, Learning> {
    static LEARNING: OnceLock<Mutex<Learning>> = OnceLock::new();
    let m = LEARNING.get_or_init(|| {
        let mut suggester = Suggester::bundled();
        load_history(&mut suggester);
        Mutex::new(Learning {
            suggester,
            history_version: settings.history_version,
        })
    });
    let mut guard = m.lock().unwrap_or_else(|e| e.into_inner());
    if guard.history_version != settings.history_version {
        // The tray app cleared the history: start again from the file (now empty).
        guard.suggester.forget();
        load_history(&mut guard.suggester);
        guard.history_version = settings.history_version;
    }
    guard
}

fn load_history(s: &mut Suggester) {
    if let Some(text) = tipe_settings::history_path().and_then(|p| std::fs::read_to_string(p).ok())
    {
        s.load_history(&text);
    }
}

fn append_history(prev: &str, word: &str) {
    let Some(path) = tipe_settings::history_path() else {
        return;
    };
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    if let Ok(mut f) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
    {
        let _ = f.write_all(tipe_core::suggest::history_line(prev, word).as_bytes());
    }
}

#[derive(Default)]
struct State {
    thread_mgr: Option<ITfThreadMgr>,
    client_id: u32,
    thread_sink_cookie: Option<u32>,
    /// The context we watch for edits, and our sink's cookie on it.
    edit_sink: Option<(ITfContext, u32)>,
    bubble: Option<Rc<Bubble>>,
    /// The word being typed and the word before it, learned once the word is finished.
    pending: Option<(String, String)>,
    /// The selected text the bubble shows, if it shows one.
    selection: Option<String>,
}

#[implement(ITfTextInputProcessor, ITfThreadMgrEventSink, ITfTextEditSink)]
pub struct TextService {
    state: RefCell<State>,
    /// Set while Tipe edits the text itself, so its own edit does not re-open the bubble.
    editing: Cell<bool>,
    settings: tipe_settings::Cached,
}

impl TextService {
    pub fn new() -> Self {
        OBJECTS.fetch_add(1, Ordering::SeqCst);
        TextService {
            state: RefCell::new(State::default()),
            editing: Cell::new(false),
            settings: tipe_settings::Cached::default(),
        }
    }

    fn hide(&self) {
        if let Some(b) = self.state.borrow().bubble.clone() {
            b.hide();
        }
    }

    /// Stops watching the old context and starts watching the top context of `doc`.
    fn watch(&self, sink: ITfTextEditSink, doc: Option<&ITfDocumentMgr>) {
        let old = self.state.borrow_mut().edit_sink.take();
        if let Some((ctx, cookie)) = old {
            if let Ok(source) = ctx.cast::<ITfSource>() {
                unsafe {
                    let _ = source.UnadviseSink(cookie);
                }
            }
        }
        let Some(doc) = doc else { return };
        let Ok(ctx) = (unsafe { doc.GetTop() }) else {
            return;
        };
        let Ok(source) = ctx.cast::<ITfSource>() else {
            return;
        };
        if let Ok(cookie) = unsafe { source.AdviseSink(&ITfTextEditSink::IID, &sink) } {
            if cookie != TF_INVALID_COOKIE {
                self.state.borrow_mut().edit_sink = Some((ctx, cookie));
            }
        }
    }
}

impl Drop for TextService {
    fn drop(&mut self) {
        OBJECTS.fetch_sub(1, Ordering::SeqCst);
    }
}

impl ITfTextInputProcessor_Impl for TextService_Impl {
    fn Activate(&self, thread_mgr: Option<&ITfThreadMgr>, client_id: u32) -> Result<()> {
        let Some(tm) = thread_mgr else { return Ok(()) };
        // Load the word lists now rather than on the first key press.
        let _ = dictionary();
        drop(learning(&self.settings.get()));
        let me = self.to_object();
        let thread_sink: ITfThreadMgrEventSink = me.to_interface();
        let edit_sink: ITfTextEditSink = me.to_interface();
        let cookie = unsafe {
            tm.cast::<ITfSource>()?
                .AdviseSink(&ITfThreadMgrEventSink::IID, &thread_sink)?
        };

        // Clicking a line in the bubble asks the service to insert that text.
        let bubble = Bubble::new();
        if let Some(b) = &bubble {
            let me = me.clone();
            b.set_on_pick(Box::new(move |text: String, replace: Replace| {
                me.insert(&text, replace);
            }));
        }
        {
            let mut st = self.state.borrow_mut();
            st.thread_mgr = Some(tm.clone());
            st.client_id = client_id;
            st.thread_sink_cookie = Some(cookie);
            st.bubble = bubble;
        }
        let focus = unsafe { tm.GetFocus() }.ok();
        self.watch(edit_sink, focus.as_ref());
        Ok(())
    }

    fn Deactivate(&self) -> Result<()> {
        let me = self.to_object();
        let edit_sink: ITfTextEditSink = me.to_interface();
        self.watch(edit_sink, None);
        let (tm, cookie, bubble) = {
            let mut st = self.state.borrow_mut();
            (
                st.thread_mgr.take(),
                st.thread_sink_cookie.take(),
                st.bubble.take(),
            )
        };
        if let (Some(tm), Some(cookie)) = (tm, cookie) {
            if let Ok(source) = tm.cast::<ITfSource>() {
                unsafe {
                    let _ = source.UnadviseSink(cookie);
                }
            }
        }
        if let Some(b) = bubble {
            b.destroy();
        }
        Ok(())
    }
}

impl ITfThreadMgrEventSink_Impl for TextService_Impl {
    fn OnInitDocumentMgr(&self, _doc: Option<&ITfDocumentMgr>) -> Result<()> {
        Ok(())
    }
    fn OnUninitDocumentMgr(&self, _doc: Option<&ITfDocumentMgr>) -> Result<()> {
        Ok(())
    }
    fn OnSetFocus(
        &self,
        focus: Option<&ITfDocumentMgr>,
        _prev: Option<&ITfDocumentMgr>,
    ) -> Result<()> {
        self.hide();
        self.state.borrow_mut().pending = None;
        let edit_sink: ITfTextEditSink = self.to_object().to_interface();
        self.watch(edit_sink, focus);
        Ok(())
    }
    fn OnPushContext(&self, _ctx: Option<&ITfContext>) -> Result<()> {
        Ok(())
    }
    fn OnPopContext(&self, _ctx: Option<&ITfContext>) -> Result<()> {
        Ok(())
    }
}

impl ITfTextEditSink_Impl for TextService_Impl {
    fn OnEndEdit(
        &self,
        ctx: Option<&ITfContext>,
        ec: u32,
        _record: Option<&ITfEditRecord>,
    ) -> Result<()> {
        if self.editing.get() {
            return Ok(());
        }
        let settings = self.settings.get();
        if settings.paused {
            self.hide();
            return Ok(());
        }
        let Some(ctx) = ctx else { return Ok(()) };
        // Selected text: its translation, straight away.
        if let Some((selected, rect)) = read_selection(ctx, ec) {
            let same = self.state.borrow().selection.as_deref() == Some(selected.as_str());
            if !same {
                self.state.borrow_mut().selection = Some(selected.clone());
                self.show_sentence(ctx, &selected, rect, &settings, Replace::Selection);
            }
            return Ok(());
        }
        if self.state.borrow_mut().selection.take().is_some() {
            self.hide();
        }
        match read_word(ctx, ec) {
            Some(found) => {
                self.learn(&found, &settings);
                self.show(ctx, found, &settings)
            }
            None => {
                let pending = self.state.borrow_mut().pending.take();
                let ended = read_sentence(ctx, ec);
                // A word finished by a full stop rather than a space is learned too.
                if let (Some((p, w)), Some((sentence, _))) = (pending, &ended) {
                    let last = sentence
                        .trim_end_matches(['.', '!', '?'])
                        .rsplit(' ')
                        .next()
                        .unwrap_or("")
                        .to_lowercase();
                    if w == last && settings.learn {
                        learning(&settings).suggester.learn(&p, &w);
                        append_history(&p, &w);
                    }
                }
                match ended.filter(|_| settings.sentences) {
                    Some((sentence, rect)) => {
                        // A click swaps the typed sentence for the Japanese.
                        let n = sentence.encode_utf16().count();
                        self.show_sentence(ctx, &sentence, rect, &settings, Replace::Back(n))
                    }
                    None => self.hide(),
                }
            }
        }
        Ok(())
    }
}

/// The word at the cursor, the words of the sentence before it, and where it is on screen.
struct WordAtCaret {
    phrase: String,
    before: Vec<String>,
    /// True while the word is still being typed (no space after it yet).
    typing: bool,
    rect: Option<RECT>,
}

fn label(form: Form) -> &'static str {
    match form {
        Form::Kana => "kana",
        Form::Kanji => "kanji",
        Form::Romaji => "romaji",
    }
}

fn forms_in_order(s: &Settings) -> Vec<Form> {
    let first = match s.first_form {
        FirstForm::Kana => Form::Kana,
        FirstForm::Kanji => Form::Kanji,
        FirstForm::Romaji => Form::Romaji,
    };
    let mut forms = vec![first];
    if s.all_forms {
        forms.extend(Form::ALL.iter().copied().filter(|f| *f != first));
    }
    forms
}

fn is_plain(meaning: &str, phrase: &str) -> bool {
    meaning.eq_ignore_ascii_case(phrase) || meaning.eq_ignore_ascii_case(&format!("to {phrase}"))
}

impl TextService {
    /// Learns a word once it is finished (a space typed after it).
    fn learn(&self, found: &WordAtCaret, settings: &Settings) {
        let last = found.phrase.rsplit(' ').next().unwrap_or("").to_lowercase();
        // The word before the last one: inside a phrase ("thank you") or from the sentence.
        let in_phrase: Vec<&str> = found.phrase.split(' ').collect();
        let prev = if in_phrase.len() > 1 {
            in_phrase[in_phrase.len() - 2].to_lowercase()
        } else {
            found.before.last().cloned().unwrap_or_default()
        };
        let mut st = self.state.borrow_mut();
        if found.typing {
            st.pending = Some((prev, last));
        } else if let Some((p, w)) = st.pending.take() {
            if w == last && settings.learn {
                learning(settings).suggester.learn(&p, &w);
                append_history(&p, &w);
            }
        }
    }

    fn show(&self, ctx: &ITfContext, found: WordAtCaret, settings: &Settings) {
        let mut entries = dictionary().lookup(&found.phrase);
        if settings.context {
            entries = context::rank(&entries, &found.before);
        }
        let mut lines: Vec<Line> = Vec::new();
        let mut header = found.phrase.clone();
        let mut footer = String::new();
        if let Some(first) = entries.first() {
            if !is_plain(first.meaning, &found.phrase) {
                header = format!("{}  ·  {}", found.phrase, first.meaning);
            }
            for (i, form) in forms_in_order(settings).into_iter().enumerate() {
                let text = first.text(form);
                if lines.iter().any(|l| l.insert == text) {
                    continue;
                }
                lines.push(Line {
                    label: label(form).to_string(),
                    insert: text,
                    kind: Kind::Form { big: i == 0 },
                    replace: Replace::Word,
                });
            }
            let others: Vec<String> = entries
                .iter()
                .skip(1)
                .take(3)
                .map(|e| describe(e, &found.phrase))
                .collect();
            if !others.is_empty() {
                footer = format!("Also: {}", others.join(";  "));
            }
        }
        if settings.suggestions {
            let dict = dictionary();
            let known = |w: &str| dict.contains(w);
            let prev = found.before.last().cloned().unwrap_or_default();
            let words = {
                let l = learning(settings);
                if found.typing && !found.phrase.contains(' ') {
                    l.suggester.complete(&found.phrase, &prev, 4, known)
                } else if !found.typing {
                    let last = found.phrase.rsplit(' ').next().unwrap_or("");
                    l.suggester.next_words(last, 2, known)
                } else {
                    Vec::new()
                }
            };
            let first_form = forms_in_order(settings)[0];
            for w in words {
                let mut ranked = dict.lookup(&w);
                if settings.context {
                    ranked = context::rank(&ranked, &found.before);
                }
                if let Some(e) = ranked.first() {
                    lines.push(Line {
                        label: w.clone(),
                        insert: e.text(first_form),
                        kind: Kind::Suggestion,
                        replace: if found.typing {
                            Replace::Word
                        } else {
                            Replace::Nothing
                        },
                    });
                }
            }
        }
        if lines.is_empty() {
            self.hide();
            return;
        }
        let bubble = self.state.borrow().bubble.clone();
        let Some(bubble) = bubble else { return };
        let rect = found.rect.or_else(|| caret_rect_fallback(ctx));
        let look = self.settings.get();
        bubble.set_style(
            *look.palette(),
            look.background.then_some(look.background_version),
            look.background_fade,
        );
        bubble.show(header, lines, footer, rect);
    }

    /// Puts `text` in place of the English word before the cursor (or at the cursor).
    /// Word-by-word Japanese for the sentence that just ended.
    fn show_sentence(
        &self,
        ctx: &ITfContext,
        sentence: &str,
        rect: Option<RECT>,
        settings: &Settings,
        replace: Replace,
    ) {
        let pieces = sentence::gloss(dictionary(), sentence, settings.context);
        if pieces.is_empty() {
            // Only small words ("Is that so?"): selected text still gets a translation.
            let translator = tipe_settings::model::model_dir()
                .is_some_and(|d| tipe_settings::model::is_installed(&d));
            let bubble = self.state.borrow().bubble.clone();
            match bubble {
                Some(b) if replace == Replace::Selection && translator => {
                    let rect = rect.or_else(|| caret_rect_fallback(ctx));
                    b.set_style(
                        *settings.palette(),
                        settings.background.then_some(settings.background_version),
                        settings.background_fade,
                    );
                    b.show(
                        "Translating the selected text...".into(),
                        Vec::new(),
                        String::new(),
                        rect,
                    );
                    b.translate_sentence(sentence.to_string(), replace);
                }
                _ => self.hide(),
            }
            return;
        }
        let forms = forms_in_order(settings);
        let mut lines = Vec::new();
        for (i, form) in forms.iter().enumerate() {
            let words: Vec<String> = pieces.iter().map(|p| p.entry.text(*form)).collect();
            let sep = if *form == Form::Romaji { " " } else { "・" };
            lines.push(Line {
                label: label(*form).to_string(),
                insert: words.join(sep),
                kind: Kind::Form { big: i == 0 },
                replace,
            });
        }
        let pairs: Vec<String> = pieces
            .iter()
            .map(|p| format!("{} = {}", p.english, p.entry.text(forms[0])))
            .collect();
        let header = if replace == Replace::Selection {
            "Selected text, word by word"
        } else {
            "Sentence, word by word"
        }
        .to_string();
        let footer = pairs.join(";  ");
        let bubble = self.state.borrow().bubble.clone();
        let Some(bubble) = bubble else { return };
        let rect = rect.or_else(|| caret_rect_fallback(ctx));
        bubble.set_style(
            *settings.palette(),
            settings.background.then_some(settings.background_version),
            settings.background_fade,
        );
        bubble.show(header, lines, footer, rect);
        // The tray app's offline translator adds the grammatical sentence when ready.
        bubble.translate_sentence(sentence.to_string(), replace);
    }

    fn insert(&self, text: &str, replace: Replace) {
        let (ctx, client_id) = {
            let st = self.state.borrow();
            match &st.edit_sink {
                Some((ctx, _)) => (ctx.clone(), st.client_id),
                None => return,
            }
        };
        let text: Vec<u16> = text.encode_utf16().collect();
        let ctx2 = ctx.clone();
        let session: ITfEditSession =
            EditSession::new(move |ec| replace_word(&ctx2, ec, &text, replace)).into();
        self.hide();
        self.state.borrow_mut().pending = None;
        self.editing.set(true);
        unsafe {
            let _ =
                ctx.RequestEditSession(client_id, &session, TF_ES_ASYNCDONTCARE | TF_ES_READWRITE);
        }
        self.editing.set(false);
    }
}

/// "ごちそうさま (thank you (for the meal))": an alternative with its own meaning.
fn describe(e: &Entry, phrase: &str) -> String {
    let word = if e.kanji.is_empty() {
        e.kana.to_string()
    } else {
        format!("{} {}", e.kana, e.kanji)
    };
    if is_plain(e.meaning, phrase) {
        word
    } else {
        format!("{word} ({})", e.meaning)
    }
}

/// Runs a closure as a TSF edit session.
#[implement(ITfEditSession)]
struct EditSession {
    f: Box<dyn Fn(u32) -> Result<()>>,
}

impl EditSession {
    fn new(f: impl Fn(u32) -> Result<()> + 'static) -> Self {
        EditSession { f: Box::new(f) }
    }
}

impl ITfEditSession_Impl for EditSession_Impl {
    fn DoEditSession(&self, ec: u32) -> Result<()> {
        (self.f)(ec)
    }
}

/// The current selection, if it is a plain cursor (nothing selected).
fn caret_range(ctx: &ITfContext, ec: u32) -> Option<ITfRange> {
    let mut sel = [TF_SELECTION::default()];
    let mut fetched = 0u32;
    unsafe {
        ctx.GetSelection(ec, TF_DEFAULT_SELECTION, &mut sel, &mut fetched)
            .ok()?
    };
    if fetched == 0 {
        return None;
    }
    let range = unsafe { std::mem::ManuallyDrop::take(&mut sel[0].range) }?;
    if !unsafe { range.IsEmpty(ec).ok()? }.as_bool() {
        return None;
    }
    Some(range)
}

fn range_text(range: &ITfRange, ec: u32) -> Option<String> {
    let mut buf = [0u16; LOOK_BACK as usize + 8];
    let mut len = 0u32;
    unsafe { range.GetText(ec, 0, &mut buf, &mut len).ok()? };
    Some(String::from_utf16_lossy(&buf[..len as usize]))
}

/// A range covering the `look` characters just before the cursor.
fn before_caret(caret: &ITfRange, ec: u32) -> Option<ITfRange> {
    let before = unsafe { caret.Clone().ok()? };
    let mut moved = 0i32;
    unsafe {
        before
            .ShiftStart(ec, -LOOK_BACK, &mut moved, std::ptr::null())
            .ok()?
    };
    Some(before)
}

/// The phrase's own range: `start_back` characters before the cursor, `len` long.
fn phrase_range(caret: &ITfRange, ec: u32, start_back: usize, len: usize) -> Option<ITfRange> {
    let r = unsafe { caret.Clone().ok()? };
    let mut moved = 0i32;
    unsafe {
        r.ShiftStart(ec, -(start_back as i32), &mut moved, std::ptr::null())
            .ok()?;
        r.Collapse(ec, TF_ANCHOR_START).ok()?;
        r.ShiftEnd(ec, len as i32, &mut moved, std::ptr::null())
            .ok()?;
    }
    Some(r)
}

fn is_password(ctx: &ITfContext, ec: u32, range: &ITfRange) -> bool {
    let check = || -> Option<bool> {
        let prop = unsafe { ctx.GetProperty(&GUID_PROP_INPUTSCOPE).ok()? };
        let value: VARIANT = unsafe { prop.GetValue(ec, range).ok()? };
        let unknown = IUnknown::try_from(&value).ok()?;
        let scope = unknown.cast::<ITfInputScope>().ok()?;
        let mut scopes = std::ptr::null_mut();
        let mut count = 0u32;
        unsafe { scope.GetInputScopes(&mut scopes, &mut count).ok()? };
        if scopes.is_null() {
            return Some(false);
        }
        let list = unsafe { std::slice::from_raw_parts(scopes, count as usize) };
        let secret = list.iter().any(|s| {
            [
                IS_PASSWORD,
                IS_NUMERIC_PASSWORD,
                IS_NUMERIC_PIN,
                IS_ALPHANUMERIC_PIN,
                IS_PRIVATE,
            ]
            .contains(s)
        });
        unsafe { CoTaskMemFree(Some(scopes as *const _)) };
        Some(secret)
    };
    check().unwrap_or(false)
}

fn read_word(ctx: &ITfContext, ec: u32) -> Option<WordAtCaret> {
    let caret = caret_range(ctx, ec)?;
    let before = before_caret(&caret, ec)?;
    if is_password(ctx, ec, &caret) {
        return None;
    }
    let text = range_text(&before, ec)?;
    let dict = dictionary();
    let found = WordTracker::find(&text, |p| dict.contains(p))?;
    let rect = phrase_range(&caret, ec, found.start_back, found.len)
        .and_then(|r| screen_rect(ctx, ec, &r));
    // Byte index where the phrase starts, to read the words of the sentence before it.
    let units_before = text.encode_utf16().count().saturating_sub(found.start_back);
    let mut byte = 0;
    let mut units = 0;
    for (i, c) in text.char_indices() {
        if units >= units_before {
            byte = i;
            break;
        }
        units += c.len_utf16();
        byte = i + c.len_utf8();
    }
    let before_words = context::sentence_words(&text, byte);
    Some(WordAtCaret {
        typing: found.start_back == found.len,
        phrase: found.phrase,
        before: before_words,
        rect,
    })
}

/// The sentence that just ended before the cursor, and where the cursor is on screen.
fn read_sentence(ctx: &ITfContext, ec: u32) -> Option<(String, Option<RECT>)> {
    let caret = caret_range(ctx, ec)?;
    if is_password(ctx, ec, &caret) {
        return None;
    }
    let before = before_caret(&caret, ec)?;
    let text = range_text(&before, ec)?;
    let sentence = sentence::ended_sentence(&text)?.to_string();
    let rect = phrase_range(&caret, ec, 1, 1).and_then(|r| screen_rect(ctx, ec, &r));
    Some((sentence, rect))
}

fn screen_rect(ctx: &ITfContext, ec: u32, range: &ITfRange) -> Option<RECT> {
    let view = unsafe { ctx.GetActiveView().ok()? };
    let mut rect = RECT::default();
    let mut clipped = BOOL(0);
    unsafe { view.GetTextExt(ec, range, &mut rect, &mut clipped).ok()? };
    if rect.right <= rect.left && rect.bottom <= rect.top {
        return None;
    }
    Some(rect)
}

/// When the app can't say where its text is, use the system caret of the focused window.
fn caret_rect_fallback(_ctx: &ITfContext) -> Option<RECT> {
    let mut info = GUITHREADINFO {
        cbSize: std::mem::size_of::<GUITHREADINFO>() as u32,
        ..Default::default()
    };
    unsafe { GetGUIThreadInfo(0, &mut info).ok()? };
    if info.hwndCaret.0.is_null() {
        return None;
    }
    let mut tl = POINT {
        x: info.rcCaret.left,
        y: info.rcCaret.top,
    };
    let mut br = POINT {
        x: info.rcCaret.right,
        y: info.rcCaret.bottom,
    };
    unsafe {
        let _ = ClientToScreen(info.hwndCaret, &mut tl);
        let _ = ClientToScreen(info.hwndCaret, &mut br);
    }
    Some(RECT {
        left: tl.x,
        top: tl.y,
        right: br.x,
        bottom: br.y,
    })
}

/// Edit session body: put `text` in place of the English word before the cursor, or at
/// the cursor when `replace` is false.
fn replace_word(ctx: &ITfContext, ec: u32, text: &[u16], replace: Replace) -> Result<()> {
    let fail = || windows::core::Error::from(windows::Win32::Foundation::E_FAIL);
    if replace == Replace::Selection {
        let target = selection_range(ctx, ec).ok_or_else(fail)?;
        unsafe { target.SetText(ec, 0, text)? };
        return put_cursor_after(ctx, ec, &target);
    }
    let caret = caret_range(ctx, ec).ok_or_else(fail)?;
    let (target, at_end) = match replace {
        Replace::Word => {
            let before = before_caret(&caret, ec).ok_or_else(fail)?;
            let typed = range_text(&before, ec).ok_or_else(fail)?;
            let dict = dictionary();
            let found = WordTracker::find(&typed, |p| dict.contains(p)).ok_or_else(fail)?;
            let target = phrase_range(&caret, ec, found.start_back, found.len).ok_or_else(fail)?;
            (target, found.start_back == found.len)
        }
        Replace::Back(n) => (phrase_range(&caret, ec, n, n).ok_or_else(fail)?, true),
        _ => (caret, true),
    };
    unsafe { target.SetText(ec, 0, text)? };
    if at_end {
        // The word ended at the cursor: put the cursor after the Japanese.
        put_cursor_after(ctx, ec, &target)?;
    }
    Ok(())
}

fn put_cursor_after(ctx: &ITfContext, ec: u32, target: &ITfRange) -> Result<()> {
    unsafe {
        target.Collapse(ec, TF_ANCHOR_END)?;
        let sel = TF_SELECTION {
            range: std::mem::ManuallyDrop::new(Some(target.clone())),
            style: Default::default(),
        };
        let r = ctx.SetSelection(ec, std::slice::from_ref(&sel));
        drop(std::mem::ManuallyDrop::into_inner(sel.range));
        r
    }
}

/// The selected text's range, when something is selected.
fn selection_range(ctx: &ITfContext, ec: u32) -> Option<ITfRange> {
    let mut sel = [TF_SELECTION::default()];
    let mut fetched = 0u32;
    unsafe {
        ctx.GetSelection(ec, TF_DEFAULT_SELECTION, &mut sel, &mut fetched)
            .ok()?
    };
    if fetched == 0 {
        return None;
    }
    let range = unsafe { std::mem::ManuallyDrop::take(&mut sel[0].range) }?;
    if unsafe { range.IsEmpty(ec).ok()? }.as_bool() {
        return None;
    }
    Some(range)
}

/// The selected text and where it is on screen, when it is short English text.
fn read_selection(ctx: &ITfContext, ec: u32) -> Option<(String, Option<RECT>)> {
    let range = selection_range(ctx, ec)?;
    if is_password(ctx, ec, &range) {
        return None;
    }
    // range_text reads at most LOOK_BACK characters: longer selections are skipped.
    let text = range_text(&range, ec)?;
    let trimmed = text.trim();
    if text.encode_utf16().count() >= LOOK_BACK as usize
        || trimmed.chars().count() > 300
        || !trimmed.chars().any(|c| c.is_ascii_alphabetic())
    {
        return None;
    }
    let rect = screen_rect(ctx, ec, &range);
    Some((trimmed.to_string(), rect))
}
