//! Updates: each push to main is published on GitHub as a release named `build-N`.
//! When online, the tray asks GitHub for the newest one and can download and run its
//! installer. Everything else in Tipe keeps working offline.

use std::os::windows::process::CommandExt;
use std::path::PathBuf;
use std::sync::Mutex;

const RELEASES: &str =
    "https://api.github.com/repos/SkengBredda/tipe-keyboard/releases?per_page=20";
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// This build's number, set by GitHub Actions (0 for a local build).
pub fn current() -> u32 {
    option_env!("TIPE_BUILD")
        .and_then(|b| b.parse().ok())
        .unwrap_or(0)
}

#[derive(Clone, Default)]
struct State {
    /// A newer build and its download link.
    newer: Option<(u32, String)>,
    status: String,
    busy: bool,
}

static STATE: Mutex<Option<State>> = Mutex::new(None);

fn with<R>(f: impl FnOnce(&mut State) -> R) -> R {
    let mut g = STATE.lock().unwrap_or_else(|e| e.into_inner());
    f(g.get_or_insert_with(State::default))
}

pub fn status() -> String {
    let s = with(|s| s.status.clone());
    if !s.is_empty() {
        return s;
    }
    match current() {
        0 => "Version: local test build".into(),
        n => format!("Version: build {n}"),
    }
}

pub fn available() -> Option<u32> {
    with(|s| s.newer.as_ref().map(|n| n.0))
}

pub fn busy() -> bool {
    with(|s| s.busy)
}

fn curl() -> PathBuf {
    std::env::var_os("SystemRoot")
        .map(|r| PathBuf::from(r).join("System32").join("curl.exe"))
        .filter(|p| p.exists())
        .unwrap_or_else(|| "curl.exe".into())
}

/// Asks GitHub for the newest build. Returns true when it is newer than this one.
/// Quiet when offline. Blocks, so call it from a background thread.
pub fn check() -> bool {
    if with(|s| std::mem::replace(&mut s.busy, true)) {
        return false;
    }
    let result = (|| -> Result<Option<(u32, String)>, String> {
        let out = std::process::Command::new(curl())
            .args(["-s", "-L", "--fail", "--max-time", "20"])
            .args([
                "-H",
                "Accept: application/vnd.github+json",
                "-H",
                "User-Agent: Tipe",
            ])
            .arg(RELEASES)
            .creation_flags(CREATE_NO_WINDOW)
            .output()
            .map_err(|e| e.to_string())?;
        if !out.status.success() {
            return Err("couldn't reach GitHub".into());
        }
        let v: serde_json::Value =
            serde_json::from_slice(&out.stdout).map_err(|e| e.to_string())?;
        // The highest build number wins: two builds can be published in the same second,
        // so GitHub's "latest" isn't always the newest.
        let (build, url) = v
            .as_array()
            .ok_or("unexpected reply")?
            .iter()
            .filter(|r| r["draft"] != true && r["prerelease"] != true)
            .filter_map(|r| {
                let n: u32 = r["tag_name"]
                    .as_str()?
                    .strip_prefix("build-")?
                    .parse()
                    .ok()?;
                let url = r["assets"]
                    .as_array()?
                    .iter()
                    .find(|x| x["name"] == "Tipe-windows.zip")?["browser_download_url"]
                    .as_str()?
                    .to_string();
                Some((n, url))
            })
            .max_by_key(|(n, _)| *n)
            .ok_or("no builds published")?;
        Ok((build > current()).then_some((build, url)))
    })();
    if let Err(e) = &result {
        crate::app::log(&format!("update check failed: {e}"));
    }
    with(|s| {
        s.busy = false;
        match result {
            Ok(Some((b, url))) => {
                s.status = format!(
                    "Update available: build {b} (you have {})",
                    describe(current())
                );
                s.newer = Some((b, url));
            }
            Ok(None) => {
                s.status = format!("Up to date ({})", describe(current()));
                s.newer = None;
            }
            Err(e) => s.status = format!("Couldn't check for updates: {e}"),
        }
        s.newer.is_some()
    })
}

fn describe(n: u32) -> String {
    if n == 0 {
        "local test build".into()
    } else {
        format!("build {n}")
    }
}

/// Downloads the newer build and starts its installer (Windows asks for admin rights).
/// The installer closes this tray app and starts the new one.
pub fn install() {
    let Some((build, url)) = with(|s| s.newer.clone()) else {
        return;
    };
    if with(|s| std::mem::replace(&mut s.busy, true)) {
        return;
    }
    with(|s| s.status = format!("Downloading build {build}..."));
    std::thread::spawn(move || {
        let result = (|| -> Result<(), String> {
            let dir = std::env::temp_dir().join("tipe-update");
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
            let zip = dir.join("Tipe-windows.zip");
            let ok = std::process::Command::new(curl())
                .args(["-s", "-L", "--fail", "--retry", "3", "-o"])
                .arg(&zip)
                .arg(&url)
                .creation_flags(CREATE_NO_WINDOW)
                .status()
                .map_err(|e| e.to_string())?
                .success();
            if !ok {
                return Err("the download failed".into());
            }
            let files = dir.join("files");
            let ok = std::process::Command::new("powershell")
                .args(["-NoProfile", "-Command"])
                .arg(format!(
                    "Expand-Archive -LiteralPath '{}' -DestinationPath '{}' -Force",
                    zip.display(),
                    files.display()
                ))
                .creation_flags(CREATE_NO_WINDOW)
                .status()
                .map_err(|e| e.to_string())?
                .success();
            let installer = files.join("Install.cmd");
            if !ok || !installer.exists() {
                return Err("the download was incomplete".into());
            }
            std::process::Command::new("cmd")
                .arg("/c")
                .arg(&installer)
                .arg("/update")
                .current_dir(&files)
                .spawn()
                .map_err(|e| e.to_string())?;
            Ok(())
        })();
        with(|s| {
            s.busy = false;
            s.status = match result {
                Ok(()) => format!("Installing build {build}: accept the Windows prompt."),
                Err(e) => format!("Update failed: {e}. Try again later."),
            };
        });
    });
}
