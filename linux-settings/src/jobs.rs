//! Slow work done in the background: downloading the sentence translator, and checking
//! for and installing updates. The window shows each job's status line.

use std::path::PathBuf;
use std::process::Command;
use std::sync::Mutex;

use tipe_settings::model;

const RELEASES: &str =
    "https://api.github.com/repos/SkengBredda/tipe-keyboard/releases?per_page=20";
const ASSET: &str = "Tipe-linux.tar.gz";
/// Roughly how big the model is, to show download progress.
const MODEL_BYTES: u64 = 125_000_000;

#[derive(Clone, Default)]
pub struct Job {
    pub status: String,
    pub busy: bool,
}

static TRANSLATOR: Mutex<Job> = Mutex::new(Job {
    status: String::new(),
    busy: false,
});
static UPDATE: Mutex<Job> = Mutex::new(Job {
    status: String::new(),
    busy: false,
});
/// A newer build and its download link, once a check found one.
static NEWER: Mutex<Option<(u32, String)>> = Mutex::new(None);

fn set(job: &Mutex<Job>, status: impl Into<String>, busy: bool) {
    if let Ok(mut j) = job.lock() {
        j.status = status.into();
        j.busy = busy;
    }
}

fn get(job: &Mutex<Job>) -> Job {
    job.lock().map(|j| j.clone()).unwrap_or_default()
}

/// This build's number, set by GitHub Actions (0 for a local build).
pub fn current_build() -> u32 {
    option_env!("TIPE_BUILD")
        .and_then(|b| b.parse().ok())
        .unwrap_or(0)
}

fn describe(build: u32) -> String {
    match build {
        0 => "a local test build".into(),
        n => format!("build {n}"),
    }
}

// ---- Sentence translator ----

pub fn translator_installed() -> bool {
    model::model_dir().is_some_and(|d| model::is_installed(&d))
}

pub fn translator() -> Job {
    let mut j = get(&TRANSLATOR);
    if j.busy {
        // Show how far the download has got.
        if let Some(dir) = model::model_dir() {
            let done: u64 = std::fs::read_dir(&dir)
                .into_iter()
                .flatten()
                .flatten()
                .filter_map(|e| e.metadata().ok())
                .map(|m| m.len())
                .sum();
            let pct = (done * 100 / MODEL_BYTES).min(99);
            j.status = format!(
                "Downloading the sentence translator... {} MB of about 125 MB ({pct}%)",
                done / 1_000_000
            );
        }
    } else if j.status.is_empty() {
        j.status = if translator_installed() {
            "Installed. Finished sentences get a proper translation, offline.".into()
        } else {
            "Not downloaded yet (about 125 MB, once). Without it, sentences are shown word by word."
                .into()
        };
    }
    j
}

pub fn download_translator() {
    if get(&TRANSLATOR).busy || translator_installed() {
        return;
    }
    set(&TRANSLATOR, "", true);
    std::thread::spawn(|| match fetch_model() {
        Ok(()) => set(
            &TRANSLATOR,
            "Installed. Finished sentences get a proper translation, offline.",
            false,
        ),
        Err(e) => set(
            &TRANSLATOR,
            format!("Download failed: {e}. Check the internet and try again."),
            false,
        ),
    });
}

fn fetch_model() -> Result<(), String> {
    let dir = model::model_dir().ok_or("no folder for the model")?;
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    for name in model::MODEL_FILES {
        let dest = dir.join(name);
        if std::fs::metadata(&dest)
            .map(|m| m.len() > 0)
            .unwrap_or(false)
        {
            continue;
        }
        let part = dir.join(format!("{name}.part"));
        let ok = Command::new("curl")
            .args([
                "-L",
                "--fail",
                "--silent",
                "--show-error",
                "--retry",
                "3",
                "-o",
            ])
            .arg(&part)
            .arg(model::file_url(name))
            .status()
            .map_err(|e| format!("couldn't start curl ({e})"))?
            .success();
        if !ok {
            let _ = std::fs::remove_file(&part);
            return Err(format!("{name} didn't download"));
        }
        std::fs::rename(&part, &dest).map_err(|e| e.to_string())?;
    }
    Ok(())
}

// ---- Updates ----

pub fn update() -> Job {
    let mut j = get(&UPDATE);
    if j.status.is_empty() {
        j.status = format!("You have {}.", describe(current_build()));
    }
    j
}

pub fn newer() -> Option<u32> {
    NEWER.lock().ok().and_then(|n| n.as_ref().map(|n| n.0))
}

pub fn check_for_update() {
    if get(&UPDATE).busy {
        return;
    }
    set(&UPDATE, "Checking for updates...", true);
    std::thread::spawn(|| match newest_release() {
        Ok((build, url)) if build > current_build() => {
            if let Ok(mut n) = NEWER.lock() {
                *n = Some((build, url));
            }
            set(
                &UPDATE,
                format!(
                    "Build {build} is available (you have {}).",
                    describe(current_build())
                ),
                false,
            );
        }
        Ok(_) => set(
            &UPDATE,
            format!(
                "You have the newest version ({}).",
                describe(current_build())
            ),
            false,
        ),
        Err(e) => set(&UPDATE, format!("Couldn't check: {e}."), false),
    });
}

fn newest_release() -> Result<(u32, String), String> {
    let out = Command::new("curl")
        .args(["-s", "-L", "--fail", "--max-time", "20"])
        .args([
            "-H",
            "Accept: application/vnd.github+json",
            "-H",
            "User-Agent: Tipe",
        ])
        .arg(RELEASES)
        .output()
        .map_err(|e| e.to_string())?;
    if !out.status.success() {
        return Err("GitHub couldn't be reached".into());
    }
    let v: serde_json::Value = serde_json::from_slice(&out.stdout).map_err(|e| e.to_string())?;
    v.as_array()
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
                .find(|x| x["name"] == ASSET)?["browser_download_url"]
                .as_str()?
                .to_string();
            Some((n, url))
        })
        .max_by_key(|(n, _)| *n)
        .ok_or_else(|| "no Linux builds published yet".into())
}

/// Downloads the newer build and runs its installer, which opens a password window.
pub fn install_update() {
    let Some((build, url)) = NEWER.lock().ok().and_then(|n| n.clone()) else {
        return;
    };
    if get(&UPDATE).busy {
        return;
    }
    set(&UPDATE, format!("Downloading build {build}..."), true);
    std::thread::spawn(move || match fetch_and_install(build, &url) {
        Ok(()) => {
            if let Ok(mut n) = NEWER.lock() {
                *n = None;
            }
            set(
                &UPDATE,
                format!("Build {build} is installed. Close and reopen this window to see it."),
                false,
            );
        }
        Err(e) => set(&UPDATE, format!("Update failed: {e}."), false),
    });
}

fn fetch_and_install(build: u32, url: &str) -> Result<(), String> {
    let dir: PathBuf = std::env::temp_dir().join(format!("tipe-update-{build}"));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let archive = dir.join(ASSET);
    let ok = Command::new("curl")
        .args([
            "-L",
            "--fail",
            "--silent",
            "--show-error",
            "--max-time",
            "300",
            "-o",
        ])
        .arg(&archive)
        .arg(url)
        .status()
        .map_err(|e| e.to_string())?
        .success();
    if !ok {
        return Err("the download didn't finish".into());
    }
    let ok = Command::new("tar")
        .arg("-xzf")
        .arg(&archive)
        .arg("-C")
        .arg(&dir)
        .status()
        .map_err(|e| e.to_string())?
        .success();
    if !ok {
        return Err("the download couldn't be unpacked".into());
    }
    set(
        &UPDATE,
        format!("Installing build {build}: type your password in the window that opens..."),
        true,
    );
    // Not run from a terminal, so the installer asks for the password in a window.
    let ok = Command::new("sh")
        .arg(dir.join("Tipe-linux").join("install.sh"))
        .stdin(std::process::Stdio::null())
        .status()
        .map_err(|e| e.to_string())?
        .success();
    if !ok {
        return Err("the installer stopped (was the password window closed?)".into());
    }
    Ok(())
}
