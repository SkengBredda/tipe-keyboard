//! The TSF text service: watches edits, finds the English word before the cursor and
//! drives the bubble.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::atomic::Ordering;
use std::sync::OnceLock;

use tipe_core::{Dictionary, Form, WordTracker};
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

use crate::bubble::{Bubble, Line};
use crate::com::OBJECTS;

/// How many characters before the cursor Tipe reads to find the current word.
const LOOK_BACK: i32 = 48;
const TF_INVALID_COOKIE: u32 = u32::MAX;

fn dictionary() -> &'static Dictionary {
    static DICT: OnceLock<Dictionary> = OnceLock::new();
    DICT.get_or_init(Dictionary::bundled)
}

#[derive(Default)]
struct State {
    thread_mgr: Option<ITfThreadMgr>,
    client_id: u32,
    thread_sink_cookie: Option<u32>,
    /// The context we watch for edits, and our sink's cookie on it.
    edit_sink: Option<(ITfContext, u32)>,
    bubble: Option<Rc<Bubble>>,
}

#[implement(ITfTextInputProcessor, ITfThreadMgrEventSink, ITfTextEditSink)]
pub struct TextService {
    state: RefCell<State>,
    /// Set while Tipe edits the text itself, so its own edit does not re-open the bubble.
    editing: Cell<bool>,
}

impl TextService {
    pub fn new() -> Self {
        OBJECTS.fetch_add(1, Ordering::SeqCst);
        TextService {
            state: RefCell::new(State::default()),
            editing: Cell::new(false),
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
        // Load the word list now rather than on the first key press.
        let _ = dictionary();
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
            b.set_on_pick(Box::new(move |text: String| {
                me.insert(&text);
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
        let Some(ctx) = ctx else { return Ok(()) };
        match read_word(ctx, ec) {
            Some(found) => self.show(ctx, found),
            None => self.hide(),
        }
        Ok(())
    }
}

/// The word at the cursor, what Tipe found for it, and where it is on screen.
struct WordAtCaret {
    phrase: String,
    rect: Option<RECT>,
}

impl TextService {
    fn show(&self, ctx: &ITfContext, found: WordAtCaret) {
        let entries = dictionary().lookup(&found.phrase);
        let Some(first) = entries.first() else {
            self.hide();
            return;
        };
        let bubble = self.state.borrow().bubble.clone();
        let Some(bubble) = bubble else { return };
        let mut lines = Vec::new();
        for form in [Form::Kana, Form::Kanji, Form::Romaji] {
            let text = first.text(form);
            if lines.iter().any(|l: &Line| l.insert == text) {
                continue;
            }
            lines.push(Line {
                label: match form {
                    Form::Kana => "kana",
                    Form::Kanji => "kanji",
                    Form::Romaji => "romaji",
                }
                .to_string(),
                insert: text,
                big: form == Form::Kana,
            });
        }
        let others: Vec<String> = entries
            .iter()
            .skip(1)
            .take(3)
            .map(|e| {
                let word = if e.kanji.is_empty() {
                    e.kana.clone()
                } else {
                    format!("{} {}", e.kana, e.kanji)
                };
                // Show what each alternative means when it is narrower than the typed word,
                // so ごちそうさま reads as "thank you (for the meal)", not a general thanks.
                let plain = e.meaning.eq_ignore_ascii_case(&found.phrase)
                    || e.meaning
                        .eq_ignore_ascii_case(&format!("to {}", found.phrase));
                if plain {
                    word
                } else {
                    format!("{word} ({})", e.meaning)
                }
            })
            .collect();
        let header = if first.meaning.eq_ignore_ascii_case(&found.phrase)
            || first
                .meaning
                .eq_ignore_ascii_case(&format!("to {}", found.phrase))
        {
            found.phrase.clone()
        } else {
            format!("{}  ·  {}", found.phrase, first.meaning)
        };
        let footer = if others.is_empty() {
            String::new()
        } else {
            format!("Also: {}", others.join(";  "))
        };
        let rect = found.rect.or_else(|| caret_rect_fallback(ctx));
        bubble.show(header, lines, footer, rect);
    }

    /// Replaces the English word before the cursor with `text`.
    fn insert(&self, text: &str) {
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
            EditSession::new(move |ec| replace_word(&ctx2, ec, &text)).into();
        self.hide();
        self.editing.set(true);
        unsafe {
            let _ =
                ctx.RequestEditSession(client_id, &session, TF_ES_ASYNCDONTCARE | TF_ES_READWRITE);
        }
        self.editing.set(false);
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
    Some(WordAtCaret {
        phrase: found.phrase,
        rect,
    })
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

/// Edit session body: swap the English word before the cursor for `text`.
fn replace_word(ctx: &ITfContext, ec: u32, text: &[u16]) -> Result<()> {
    let fail = || windows::core::Error::from(windows::Win32::Foundation::E_FAIL);
    let caret = caret_range(ctx, ec).ok_or_else(fail)?;
    let before = before_caret(&caret, ec).ok_or_else(fail)?;
    let typed = range_text(&before, ec).ok_or_else(fail)?;
    let dict = dictionary();
    let found = WordTracker::find(&typed, |p| dict.contains(p)).ok_or_else(fail)?;
    let target = phrase_range(&caret, ec, found.start_back, found.len).ok_or_else(fail)?;
    unsafe { target.SetText(ec, 0, text)? };
    if found.start_back == found.len {
        // The word ended at the cursor: put the cursor after the Japanese.
        unsafe {
            target.Collapse(ec, TF_ANCHOR_END)?;
            let sel = TF_SELECTION {
                range: std::mem::ManuallyDrop::new(Some(target.clone())),
                style: Default::default(),
            };
            let r = ctx.SetSelection(ec, std::slice::from_ref(&sel));
            drop(std::mem::ManuallyDrop::into_inner(sel.range));
            r?;
        }
    }
    Ok(())
}
