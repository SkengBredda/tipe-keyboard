//! Tipe's settings. They live in `HKEY_CURRENT_USER\Software\Tipe` so the tray app can
//! change them and every app's copy of the input method sees the change within a second.

use std::path::PathBuf;

pub mod model;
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

/// Tipe's folder for per-user files: `%APPDATA%\Tipe` on Windows,
/// `~/.local/share/tipe` on Linux.
#[cfg(windows)]
pub fn data_dir() -> Option<PathBuf> {
    let base = std::env::var_os("APPDATA")?;
    Some(PathBuf::from(base).join("Tipe"))
}

#[cfg(not(windows))]
pub fn data_dir() -> Option<PathBuf> {
    xdg("XDG_DATA_HOME", ".local/share").map(|d| d.join("tipe"))
}

/// An XDG base folder: the variable if set, else the usual folder in the home directory.
#[cfg(not(windows))]
fn xdg(var: &str, fallback: &str) -> Option<PathBuf> {
    match std::env::var_os(var) {
        Some(v) if !v.is_empty() => Some(PathBuf::from(v)),
        _ => Some(PathBuf::from(std::env::var_os("HOME")?).join(fallback)),
    }
}

/// Where the settings file is on Linux: `~/.config/tipe/settings.conf`.
#[cfg(not(windows))]
pub fn settings_path() -> Option<PathBuf> {
    xdg("XDG_CONFIG_HOME", ".config").map(|d| d.join("tipe").join("settings.conf"))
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
    use super::Settings;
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
        Settings::from_values(get)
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
        let values = s.to_values();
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

impl Settings {
    /// The settings as (name, value) pairs, the same names on every platform.
    pub fn to_values(&self) -> [(&'static str, u32); 12] {
        [
            ("FirstForm", self.first_form as u32),
            ("AllForms", self.all_forms as u32),
            ("Context", self.context as u32),
            ("Suggestions", self.suggestions as u32),
            ("Learn", self.learn as u32),
            ("Sentences", self.sentences as u32),
            ("Paused", self.paused as u32),
            ("HistoryVersion", self.history_version),
            ("Theme", self.theme),
            ("Background", self.background as u32),
            ("BackgroundVersion", self.background_version),
            ("BackgroundFade", self.background_fade),
        ]
    }

    /// Builds settings from a lookup of named values; missing ones keep their defaults.
    pub fn from_values(get: impl Fn(&str) -> Option<u32>) -> Settings {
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
}

/// Linux: settings in a small text file of `Name=value` lines.
#[cfg(not(windows))]
mod file {
    use super::{settings_path, Settings};
    use std::collections::HashMap;

    fn parse(text: &str) -> HashMap<String, u32> {
        text.lines()
            .filter_map(|l| {
                let (k, v) = l.split_once('=')?;
                Some((k.trim().to_string(), v.trim().parse().ok()?))
            })
            .collect()
    }

    pub fn load() -> Settings {
        let text = settings_path()
            .and_then(|p| std::fs::read_to_string(p).ok())
            .unwrap_or_default();
        let values = parse(&text);
        Settings::from_values(|name| values.get(name).copied())
    }

    pub fn save(s: &Settings) -> std::io::Result<()> {
        let path = settings_path().ok_or(std::io::ErrorKind::NotFound)?;
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let mut text = String::from("# Tipe settings. Change them from the Tipe menu.\n");
        for (name, v) in s.to_values() {
            text.push_str(&format!("{name}={v}\n"));
        }
        // Write a new file and swap it in, so a reader never sees half a file.
        let tmp = path.with_extension("conf.new");
        std::fs::write(&tmp, text)?;
        std::fs::rename(tmp, path)
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn values_round_trip() {
            let mut s = Settings::default();
            s.paused = true;
            s.first_form = super::super::FirstForm::Romaji;
            s.background_fade = 30;
            let text: String = s
                .to_values()
                .iter()
                .map(|(k, v)| format!("{k}={v}\n"))
                .collect();
            let values = parse(&text);
            assert_eq!(Settings::from_values(|n| values.get(n).copied()), s);
        }
    }
}

#[cfg(not(windows))]
pub use file::{load, save};

/// Linux: true when Tipe was paused by "Quit Tipe", so the next sign-in (when IBus
/// starts Tipe again) turns it back on.
#[cfg(not(windows))]
pub fn paused_by_quit() -> bool {
    settings_path().is_some_and(|p| p.with_file_name("paused-by-quit").exists())
}

#[cfg(not(windows))]
pub fn set_paused_by_quit(on: bool) {
    let Some(marker) = settings_path().map(|p| p.with_file_name("paused-by-quit")) else {
        return;
    };
    if on {
        if let Some(dir) = marker.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let _ = std::fs::write(marker, "");
    } else {
        let _ = std::fs::remove_file(marker);
    }
}

/// Linux: settings read at most once a second, for code that asks on every key press.
#[cfg(not(windows))]
pub struct Cached {
    settings: std::cell::Cell<Settings>,
    read_at: std::cell::Cell<std::time::Instant>,
}

#[cfg(not(windows))]
impl Default for Cached {
    fn default() -> Self {
        Cached {
            settings: std::cell::Cell::new(load()),
            read_at: std::cell::Cell::new(std::time::Instant::now()),
        }
    }
}

#[cfg(not(windows))]
impl Cached {
    pub fn get(&self) -> Settings {
        if self.read_at.get().elapsed().as_millis() > 1000 {
            self.settings.set(load());
            self.read_at.set(std::time::Instant::now());
        }
        self.settings.get()
    }

    /// Forgets the cached copy, after this process changed the settings itself.
    pub fn refresh(&self) {
        self.settings.set(load());
        self.read_at.set(std::time::Instant::now());
    }
}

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
