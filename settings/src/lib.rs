//! Tipe's settings. They live in `HKEY_CURRENT_USER\Software\Tipe` so the tray app can
//! change them and every app's copy of the input method sees the change within a second.

use std::path::PathBuf;

mod theme;
pub use theme::{Palette, THEMES};

/// Which writing form the bubble shows first (big) and in what order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FirstForm {
    Kana = 0,
    Kanji = 1,
    Romaji = 2,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Settings {
    pub first_form: FirstForm,
    /// Show all three forms, not only the first.
    pub all_forms: bool,
    /// Use the words before to pick the right meaning.
    pub context: bool,
    /// Suggest words while typing.
    pub suggestions: bool,
    /// Learn from typed words to improve suggestions.
    pub learn: bool,
    /// Show word-by-word Japanese when a sentence ends.
    pub sentences: bool,
    /// Tipe shows nothing while paused.
    pub paused: bool,
    /// Bumped by the tray app when the learned history is cleared.
    pub history_version: u32,
    /// Index into [`THEMES`].
    pub theme: u32,
    /// Show the picture at [`background_path`] behind the bubble.
    pub background: bool,
    /// Bumped by the tray app when a new picture is chosen, so the bubble reloads it.
    pub background_version: u32,
    /// How strongly the theme colour is laid over the picture, in percent (0 to 90).
    pub background_fade: u32,
}

impl Settings {
    pub fn palette(&self) -> &'static Palette {
        &THEMES.get(self.theme as usize).unwrap_or(&THEMES[0]).1
    }
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            first_form: FirstForm::Kana,
            all_forms: true,
            context: true,
            suggestions: true,
            learn: true,
            sentences: true,
            paused: false,
            history_version: 0,
            theme: 0,
            background: false,
            background_version: 0,
            background_fade: 60,
        }
    }
}

/// Tipe's folder for per-user files: `%APPDATA%\Tipe`.
pub fn data_dir() -> Option<PathBuf> {
    let base = std::env::var_os("APPDATA")?;
    Some(PathBuf::from(base).join("Tipe"))
}

/// Where learned words are kept: `%APPDATA%\Tipe\history.txt`. Never leaves the PC.
pub fn history_path() -> Option<PathBuf> {
    Some(data_dir()?.join("history.txt"))
}

/// The bubble's background picture: a copy of the file the user chose, in any format
/// Windows can open (PNG, JPEG, BMP, GIF, ...).
pub fn background_path() -> Option<PathBuf> {
    Some(data_dir()?.join("background"))
}

#[cfg(windows)]
mod registry {
    use super::{FirstForm, Settings};
    use windows::core::{w, HSTRING, PCWSTR};
    use windows::Win32::Foundation::ERROR_SUCCESS;
    use windows::Win32::System::Registry::{
        RegCloseKey, RegCreateKeyExW, RegGetValueW, RegSetValueExW, HKEY, HKEY_CURRENT_USER,
        KEY_WRITE, REG_DWORD, REG_OPTION_NON_VOLATILE, RRF_RT_REG_DWORD,
    };

    const KEY: PCWSTR = w!("Software\\Tipe");

    fn get(name: &str) -> Option<u32> {
        let mut value = 0u32;
        let mut size = 4u32;
        let r = unsafe {
            RegGetValueW(
                HKEY_CURRENT_USER,
                KEY,
                &HSTRING::from(name),
                RRF_RT_REG_DWORD,
                None,
                Some(&mut value as *mut u32 as *mut core::ffi::c_void),
                Some(&mut size),
            )
        };
        (r == ERROR_SUCCESS).then_some(value)
    }

    pub fn load() -> Settings {
        let d = Settings::default();
        let flag = |name: &str, default: bool| get(name).map(|v| v != 0).unwrap_or(default);
        Settings {
            first_form: match get("FirstForm") {
                Some(1) => FirstForm::Kanji,
                Some(2) => FirstForm::Romaji,
                _ => FirstForm::Kana,
            },
            all_forms: flag("AllForms", d.all_forms),
            context: flag("Context", d.context),
            suggestions: flag("Suggestions", d.suggestions),
            learn: flag("Learn", d.learn),
            sentences: flag("Sentences", d.sentences),
            paused: flag("Paused", d.paused),
            history_version: get("HistoryVersion").unwrap_or(0),
            theme: get("Theme").unwrap_or(d.theme),
            background: flag("Background", d.background),
            background_version: get("BackgroundVersion").unwrap_or(0),
            background_fade: get("BackgroundFade").unwrap_or(d.background_fade).min(90),
        }
    }

    pub fn save(s: &Settings) -> windows::core::Result<()> {
        let mut key = HKEY::default();
        let r = unsafe {
            RegCreateKeyExW(
                HKEY_CURRENT_USER,
                KEY,
                0,
                PCWSTR::null(),
                REG_OPTION_NON_VOLATILE,
                KEY_WRITE,
                None,
                &mut key,
                None,
            )
        };
        if r != ERROR_SUCCESS {
            return Err(r.to_hresult().into());
        }
        let values = [
            ("FirstForm", s.first_form as u32),
            ("AllForms", s.all_forms as u32),
            ("Context", s.context as u32),
            ("Suggestions", s.suggestions as u32),
            ("Learn", s.learn as u32),
            ("Sentences", s.sentences as u32),
            ("Paused", s.paused as u32),
            ("HistoryVersion", s.history_version),
            ("Theme", s.theme),
            ("Background", s.background as u32),
            ("BackgroundVersion", s.background_version),
            ("BackgroundFade", s.background_fade),
        ];
        let mut result = Ok(());
        for (name, v) in values {
            let bytes = v.to_le_bytes();
            let r =
                unsafe { RegSetValueExW(key, &HSTRING::from(name), 0, REG_DWORD, Some(&bytes)) };
            if r != ERROR_SUCCESS {
                result = Err(r.to_hresult().into());
            }
        }
        unsafe {
            let _ = RegCloseKey(key);
        }
        result
    }

    /// True when Tipe was paused by quitting the tray icon, so that starting it again
    /// (or signing in) turns the bubbles back on.
    pub fn paused_by_quit() -> bool {
        get("PausedByQuit").is_some_and(|v| v != 0)
    }

    pub fn set_paused_by_quit(on: bool) {
        let mut key = HKEY::default();
        unsafe {
            if RegCreateKeyExW(
                HKEY_CURRENT_USER,
                KEY,
                0,
                PCWSTR::null(),
                REG_OPTION_NON_VOLATILE,
                KEY_WRITE,
                None,
                &mut key,
                None,
            ) == ERROR_SUCCESS
            {
                let bytes = (on as u32).to_le_bytes();
                let _ = RegSetValueExW(key, w!("PausedByQuit"), 0, REG_DWORD, Some(&bytes));
                let _ = RegCloseKey(key);
            }
        }
    }
}

#[cfg(windows)]
pub use registry::{load, paused_by_quit, save, set_paused_by_quit};

/// Settings read at most once a second, for code that asks on every key press.
#[cfg(windows)]
pub struct Cached {
    settings: std::cell::Cell<Settings>,
    read_at: std::cell::Cell<u64>,
}

#[cfg(windows)]
impl Default for Cached {
    fn default() -> Self {
        Cached {
            settings: std::cell::Cell::new(load()),
            read_at: std::cell::Cell::new(now()),
        }
    }
}

#[cfg(windows)]
fn now() -> u64 {
    unsafe { windows::Win32::System::SystemInformation::GetTickCount64() }
}

#[cfg(windows)]
impl Cached {
    pub fn get(&self) -> Settings {
        let t = now();
        if t.saturating_sub(self.read_at.get()) > 1000 {
            self.settings.set(load());
            self.read_at.set(t);
        }
        self.settings.get()
    }
}
