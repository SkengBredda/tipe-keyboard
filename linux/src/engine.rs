//! The IBus engine: follows what you type, shows Japanese in IBus's popup near the
//! cursor, and puts the Japanese in when you click a line.

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use zbus::object_server::ObjectServer;
use zbus::zvariant::{OwnedObjectPath, Value};
use zbus::{interface, Connection};

use crate::content::{self, Content};
use crate::ibus::{self, Prop};
use crate::{log, translator};

const ENGINE_IFACE: &str = "org.freedesktop.IBus.Engine";

// Key state bits and key codes (X11 keysyms) that IBus uses.
const SHIFT: u32 = 1 << 0;
const LOCK: u32 = 1 << 1;
const CONTROL: u32 = 1 << 2;
const MOD1: u32 = 1 << 3; // Alt
const MOD4: u32 = 1 << 6; // Super
const SUPER: u32 = 1 << 26;
const RELEASE: u32 = 1 << 30;
const KEY_BACKSPACE: u32 = 0xff08;
const CAP_SURROUNDING_TEXT: u32 = 1 << 5;
/// Input purposes (from the app) where Tipe stays out of the way.
const PURPOSE_PASSWORD: u32 = 8;
const PURPOSE_PIN: u32 = 9;
/// How much text before the cursor Tipe keeps, like Windows' LOOK_BACK.
const LOOK_BACK: usize = 400;

#[derive(Default)]
pub struct State {
    /// The text before the cursor, as far as Tipe knows it.
    text: String,
    /// The app's own copy of the text before the cursor, when it shares one; it is used
    /// for the next key and then replaced by Tipe's own record.
    surrounding: Option<String>,
    capabilities: u32,
    purpose: u32,
    content: Option<Content>,
    pending: Option<(String, String)>,
    /// The sentence translation the popup is waiting for.
    waiting: u64,
    /// The selected text the popup shows, if it shows one.
    selection: Option<String>,
}

pub struct Shared {
    pub state: Mutex<State>,
    pub settings: Mutex<tipe_settings::Cached>,
    pub conn: Connection,
    pub path: OwnedObjectPath,
}

pub struct Engine {
    shared: Arc<Shared>,
}

fn keep_tail(s: &mut String) {
    let n = s.chars().count();
    if n > LOOK_BACK {
        *s = s.chars().skip(n - LOOK_BACK).collect();
    }
}

/// What a key does to the text before the cursor. `None`: Tipe loses track (the cursor
/// moved, or a shortcut ran), so it starts again from nothing.
fn apply_key(text: &str, keyval: u32, state: u32) -> Option<String> {
    if state & (CONTROL | MOD1 | MOD4 | SUPER) != 0 {
        return None;
    }
    let mut t = text.to_string();
    match keyval {
        0x20..=0x7e => t.push(char::from_u32(keyval)?),
        KEY_BACKSPACE => {
            t.pop();
        }
        _ => return None,
    }
    keep_tail(&mut t);
    Some(t)
}

/// Keys that change nothing by themselves: Shift, Caps Lock, AltGr and friends.
fn is_modifier(keyval: u32) -> bool {
    (0xffe1..=0xffee).contains(&keyval) || (0xfe01..=0xfe0f).contains(&keyval)
}

static NEXT_REQUEST: AtomicU64 = AtomicU64::new(1);

impl Shared {
    fn settings(&self) -> tipe_settings::Settings {
        self.settings.lock().map(|s| s.get()).unwrap_or_default()
    }

    /// Shows `content` in the popup, or hides it.
    pub async fn show(&self, content: Option<&Content>) {
        let lines: Vec<(String, String)> = content
            .map(|c| {
                c.lines
                    .iter()
                    .map(|l| (l.label.clone(), l.insert.clone()))
                    .collect()
            })
            .unwrap_or_default();
        let visible = !lines.is_empty();
        let aux = content
            .filter(|_| visible)
            .map(|c| {
                if c.footer.is_empty() {
                    c.header.clone()
                } else {
                    format!("{}\n{}", c.header, shorten(&c.footer, 110))
                }
            })
            .unwrap_or_default();
        let _ = self
            .emit("UpdateAuxiliaryText", &(ibus::text(&aux), visible))
            .await;
        let _ = self
            .emit("UpdateLookupTable", &(ibus::lookup_table(&lines), visible))
            .await;
    }

    async fn emit<B>(&self, name: &str, body: &B) -> zbus::Result<()>
    where
        B: serde::Serialize + zbus::zvariant::DynamicType,
    {
        self.conn
            .emit_signal(None::<&str>, &self.path, ENGINE_IFACE, name, body)
            .await
    }

    async fn hide(&self) {
        if let Ok(mut st) = self.state.lock() {
            st.content = None;
            st.waiting = 0;
        }
        self.show(None).await;
    }

    pub async fn refresh_menu(&self) {
        self.register_properties().await;
    }

    async fn register_properties(&self) {
        let props = properties(&self.settings());
        let _ = self
            .emit("RegisterProperties", &(ibus::prop_list(&props),))
            .await;
    }

    /// Called by the translator with a finished sentence translation.
    pub fn translation_arrived(&self, id: u64, reply: &str) {
        let content = {
            let Ok(mut st) = self.state.lock() else {
                return;
            };
            if st.waiting != id {
                return;
            }
            let Some(before) = st.content.as_ref() else {
                return;
            };
            let Some(c) = content::for_translation(reply, before) else {
                return;
            };
            st.content = Some(c.clone());
            st.waiting = 0;
            c
        };
        zbus::block_on(self.show(Some(&content)));
    }
}

fn shorten(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        s.to_string()
    } else {
        let mut t: String = s.chars().take(max - 1).collect();
        t.push('…');
        t
    }
}

/// The Tipe menu in the top bar's keyboard menu.
fn properties(s: &tipe_settings::Settings) -> Vec<Prop> {
    use tipe_settings::FirstForm;
    let radio = |key, label, on| Prop {
        checked: on,
        ..Prop::new(key, ibus::PROP_RADIO, label)
    };
    let mut form = Prop::new("form", ibus::PROP_MENU, "Show first");
    form.sub = vec![
        radio("form-kana", "Kana (かな)", s.first_form == FirstForm::Kana),
        radio(
            "form-kanji",
            "Kanji (漢字)",
            s.first_form == FirstForm::Kanji,
        ),
        radio("form-romaji", "Romaji", s.first_form == FirstForm::Romaji),
    ];
    let translator = if translator::installed() || translator::downloading() {
        let mut p = Prop::new("translator", ibus::PROP_NORMAL, translator::status());
        p.sensitive = false;
        p
    } else {
        Prop::new(
            "translator",
            ibus::PROP_NORMAL,
            "Download sentence translator (about 125 MB)",
        )
    };
    let learned = content::learned_words(s);
    vec![
        Prop::toggle("pause", "Pause Tipe", s.paused),
        form,
        Prop::toggle("all-forms", "Show kana, kanji and romaji", s.all_forms),
        Prop::toggle("context", "Use earlier words for the meaning", s.context),
        Prop::toggle("suggestions", "Suggest words", s.suggestions),
        Prop::toggle("learn", "Learn from my typing", s.learn),
        Prop::toggle("sentences", "Show whole sentences", s.sentences),
        translator,
        Prop::new(
            "forget",
            ibus::PROP_NORMAL,
            format!("Forget learned words ({learned})"),
        ),
    ]
}

impl Engine {
    pub fn new(conn: Connection, path: OwnedObjectPath) -> Engine {
        Engine {
            shared: Arc::new(Shared {
                state: Mutex::new(State::default()),
                settings: Mutex::new(tipe_settings::Cached::default()),
                conn,
                path,
            }),
        }
    }

    async fn reset(&self) {
        if let Ok(mut st) = self.shared.state.lock() {
            st.text.clear();
            st.surrounding = None;
            st.pending = None;
            st.selection = None;
        }
        self.shared.hide().await;
    }
}

#[interface(name = "org.freedesktop.IBus.Engine")]
impl Engine {
    async fn process_key_event(&self, keyval: u32, _keycode: u32, state: u32) -> bool {
        if state & RELEASE != 0 || is_modifier(keyval) {
            return false;
        }
        let settings = self.shared.settings();
        let shown = {
            let Ok(mut st) = self.shared.state.lock() else {
                return false;
            };
            let base = st.surrounding.take().unwrap_or_else(|| st.text.clone());
            let next = apply_key(&base, keyval, state & !(SHIFT | LOCK));
            st.text = next.clone().unwrap_or_default();
            st.selection = None;
            if settings.paused
                || next.is_none()
                || st.purpose == PURPOSE_PASSWORD
                || st.purpose == PURPOSE_PIN
            {
                if next.is_none() {
                    st.pending = None;
                }
                None
            } else {
                let mut pending = st.pending.take();
                let c = content::update(&st.text, &settings, &mut pending);
                st.pending = pending;
                st.waiting = 0;
                if let Some(sentence) = &c.sentence {
                    let id = NEXT_REQUEST.fetch_add(1, Ordering::Relaxed);
                    st.waiting = id;
                    translator::request(self.shared.clone(), id, sentence.clone());
                }
                let show = (!c.lines.is_empty()).then_some(c);
                st.content = show.clone();
                show
            }
        };
        self.shared.show(shown.as_ref()).await;
        // The app always gets the key: Tipe only watches.
        false
    }

    async fn candidate_clicked(&self, index: u32, _button: u32, _state: u32) {
        let (line, caps) = {
            let Ok(st) = self.shared.state.lock() else {
                return;
            };
            let Some(line) = st
                .content
                .as_ref()
                .and_then(|c| c.lines.get(index as usize).cloned())
            else {
                return;
            };
            (line, st.capabilities)
        };
        self.shared.hide().await;
        if line.replace > 0 {
            if caps & CAP_SURROUNDING_TEXT != 0 {
                let _ = self
                    .shared
                    .emit(
                        "DeleteSurroundingText",
                        &(-(line.replace as i32), line.replace as u32),
                    )
                    .await;
            } else {
                for _ in 0..line.replace {
                    let _ = self
                        .shared
                        .emit("ForwardKeyEvent", &(KEY_BACKSPACE, 14u32, 0u32))
                        .await;
                    let _ = self
                        .shared
                        .emit("ForwardKeyEvent", &(KEY_BACKSPACE, 14u32, RELEASE))
                        .await;
                }
            }
        }
        let _ = self
            .shared
            .emit("CommitText", &(ibus::text(&line.insert),))
            .await;
        if let Ok(mut st) = self.shared.state.lock() {
            // Over a selection, Tipe can't tell what came before it: start again.
            let before = if st.selection.take().is_some() {
                String::new()
            } else {
                st.text.clone()
            };
            let keep = before.chars().count().saturating_sub(line.replace);
            let mut t: String = before.chars().take(keep).collect();
            t.push_str(&line.insert);
            keep_tail(&mut t);
            st.text = t;
            st.surrounding = None;
            st.pending = None;
        }
    }

    async fn property_activate(&self, name: String, state: u32) {
        let mut s = tipe_settings::load();
        let on = state == 1;
        match name.as_str() {
            "pause" => s.paused = on,
            "all-forms" => s.all_forms = on,
            "context" => s.context = on,
            "suggestions" => s.suggestions = on,
            "learn" => s.learn = on,
            "sentences" => s.sentences = on,
            "form-kana" if on => s.first_form = tipe_settings::FirstForm::Kana,
            "form-kanji" if on => s.first_form = tipe_settings::FirstForm::Kanji,
            "form-romaji" if on => s.first_form = tipe_settings::FirstForm::Romaji,
            "translator" => {
                translator::start_download(self.shared.clone());
            }
            "forget" => {
                if let Some(p) = tipe_settings::history_path() {
                    let _ = std::fs::write(p, "");
                }
                s.history_version = s.history_version.wrapping_add(1);
            }
            _ => return,
        }
        if let Err(e) = tipe_settings::save(&s) {
            log(&format!("couldn't save settings: {e}"));
        }
        if let Ok(c) = self.shared.settings.lock() {
            c.refresh();
        }
        if s.paused {
            self.shared.hide().await;
        }
        self.shared.register_properties().await;
    }

    async fn set_capabilities(&self, caps: u32) {
        if let Ok(mut st) = self.shared.state.lock() {
            st.capabilities = caps;
        }
    }

    async fn set_surrounding_text(&self, text: Value<'_>, cursor_pos: u32, anchor_pos: u32) {
        let Some(t) = ibus::text_of(&text) else {
            return;
        };
        let settings = self.shared.settings();
        // Some(None): hide the popup; Some(Some(c)): show c; None: leave it as it is.
        let change: Option<Option<Content>> = {
            let Ok(mut st) = self.shared.state.lock() else {
                return;
            };
            if cursor_pos == anchor_pos {
                let mut before: String = t.chars().take(cursor_pos as usize).collect();
                keep_tail(&mut before);
                st.surrounding = Some(before);
                // The selection is gone: so is its translation.
                st.selection.take().map(|_| None)
            } else {
                // Text is selected: typing replaces it, so start again.
                st.surrounding = Some(String::new());
                let (a, b) = (cursor_pos.min(anchor_pos), cursor_pos.max(anchor_pos));
                let selected: String = t.chars().skip(a as usize).take((b - a) as usize).collect();
                if st.selection.as_deref() == Some(selected.as_str())
                    || settings.paused
                    || st.purpose == PURPOSE_PASSWORD
                    || st.purpose == PURPOSE_PIN
                {
                    None
                } else {
                    let c = content::for_selection(&selected, &settings);
                    st.selection = Some(selected);
                    st.waiting = 0;
                    if let Some(sentence) = c.as_ref().and_then(|c| c.sentence.clone()) {
                        let id = NEXT_REQUEST.fetch_add(1, Ordering::Relaxed);
                        st.waiting = id;
                        translator::request(self.shared.clone(), id, sentence);
                    }
                    st.content = c.clone();
                    Some(c)
                }
            }
        };
        match change {
            Some(Some(c)) => self.shared.show(Some(&c)).await,
            Some(None) => self.shared.hide().await,
            None => {}
        }
    }

    async fn focus_in(&self) {
        self.reset().await;
        self.shared.register_properties().await;
        let _ = self.shared.emit("RequireSurroundingText", &()).await;
    }

    async fn focus_in_id(&self, _object_path: String, _client: String) {
        self.focus_in().await;
    }

    async fn focus_out(&self) {
        self.reset().await;
    }

    async fn focus_out_id(&self, _object_path: String) {
        self.reset().await;
    }

    #[zbus(name = "Reset")]
    async fn reset_method(&self) {
        self.reset().await;
    }

    async fn enable(&self) {
        self.shared.register_properties().await;
        let _ = self.shared.emit("RequireSurroundingText", &()).await;
    }

    async fn disable(&self) {
        self.reset().await;
    }

    async fn set_cursor_location(&self, _x: i32, _y: i32, _w: i32, _h: i32) {}
    async fn set_cursor_location_relative(&self, _x: i32, _y: i32, _w: i32, _h: i32) {}
    async fn page_up(&self) {}
    async fn page_down(&self) {}
    async fn cursor_up(&self) {}
    async fn cursor_down(&self) {}
    async fn property_show(&self, _name: String) {}
    async fn property_hide(&self, _name: String) {}
    async fn process_hand_writing_event(&self, _coordinates: Vec<f64>) {}
    async fn cancel_hand_writing(&self, _n_strokes: u32) {}
    async fn panel_extension_received(&self, _event: Value<'_>) {}
    async fn panel_extension_register_keys(&self, _data: Value<'_>) {}

    #[zbus(property)]
    async fn content_type(&self) -> (u32, u32) {
        let p = self.shared.state.lock().map(|s| s.purpose).unwrap_or(0);
        (p, 0)
    }

    #[zbus(property)]
    async fn set_content_type(&self, value: (u32, u32)) {
        if let Ok(mut st) = self.shared.state.lock() {
            st.purpose = value.0;
        }
    }

    #[zbus(property, name = "FocusId")]
    async fn focus_id(&self) -> bool {
        true
    }

    #[zbus(property)]
    async fn active_surrounding_text(&self) -> bool {
        true
    }
}

/// `org.freedesktop.IBus.Service` on each engine: IBus calls Destroy when it is done
/// with an engine.
pub struct Service {
    pub path: OwnedObjectPath,
}

#[interface(name = "org.freedesktop.IBus.Service")]
impl Service {
    async fn destroy(&self, #[zbus(object_server)] server: &ObjectServer) {
        let _ = server.remove::<Engine, _>(&self.path).await;
        let _ = server.remove::<Service, _>(&self.path).await;
    }
}

/// `org.freedesktop.IBus.Factory`: IBus asks it for an engine for each text box.
pub struct Factory {
    next: AtomicU64,
}

impl Factory {
    pub fn new() -> Factory {
        Factory {
            next: AtomicU64::new(1),
        }
    }
}

#[interface(name = "org.freedesktop.IBus.Factory")]
impl Factory {
    async fn create_engine(
        &self,
        name: String,
        #[zbus(connection)] conn: &Connection,
        #[zbus(object_server)] server: &ObjectServer,
    ) -> zbus::fdo::Result<OwnedObjectPath> {
        let n = self.next.fetch_add(1, Ordering::Relaxed);
        let path = OwnedObjectPath::try_from(format!("/org/freedesktop/IBus/Engine/Tipe/{n}"))
            .map_err(|e| zbus::fdo::Error::Failed(e.to_string()))?;
        log(&format!("create engine {name} at {}", path.as_str()));
        server
            .at(&path, Engine::new(conn.clone(), path.clone()))
            .await?;
        server.at(&path, Service { path: path.clone() }).await?;
        Ok(path)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_build_the_text() {
        let t = apply_key("I go", b' ' as u32, 0).unwrap();
        assert_eq!(t, "I go ");
        assert_eq!(apply_key(&t, KEY_BACKSPACE, 0).unwrap(), "I go");
        assert_eq!(apply_key("I go", b'a' as u32, CONTROL), None);
        assert_eq!(apply_key("I go", 0xff51, 0), None); // Left arrow
    }
}
