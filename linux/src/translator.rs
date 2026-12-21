//! The offline sentence translator (FuguMT), loaded in Tipe's own engine process on the
//! first finished sentence, and its one-time download.

use std::sync::mpsc::{channel, Sender};
use std::sync::{Arc, Mutex, OnceLock};

use crate::engine::Shared;
use crate::log;

type Job = (Arc<Shared>, u64, String);

static STATUS: Mutex<String> = Mutex::new(String::new());
static DOWNLOADING: Mutex<bool> = Mutex::new(false);

pub fn installed() -> bool {
    tipe_translate::model_dir().is_some_and(|d| tipe_translate::is_installed(&d))
}

pub fn downloading() -> bool {
    DOWNLOADING.lock().map(|d| *d).unwrap_or(false)
}

pub fn status() -> String {
    let s = STATUS.lock().map(|s| s.clone()).unwrap_or_default();
    if !s.is_empty() {
        s
    } else if installed() {
        "Sentence translator: installed (works offline)".into()
    } else {
        "Sentence translator: not downloaded".into()
    }
}

fn set_status(s: impl Into<String>) {
    if let Ok(mut st) = STATUS.lock() {
        *st = s.into();
    }
}

/// Asks for a translation of `sentence`; the engine gets it with request id `id`.
pub fn request(engine: Arc<Shared>, id: u64, sentence: String) {
    if !installed() {
        return;
    }
    static WORKER: OnceLock<Mutex<Sender<Job>>> = OnceLock::new();
    let sender = WORKER.get_or_init(|| {
        let (tx, rx) = channel::<Job>();
        std::thread::spawn(move || {
            let mut model: Option<tipe_translate::Translator> = None;
            while let Ok(mut job) = rx.recv() {
                // Only the newest sentence matters.
                while let Ok(newer) = rx.try_recv() {
                    job = newer;
                }
                let (engine, id, sentence) = job;
                if model.is_none() {
                    let Some(dir) = tipe_translate::model_dir() else {
                        continue;
                    };
                    let start = std::time::Instant::now();
                    match tipe_translate::Translator::load(&dir) {
                        Ok(m) => {
                            log(&format!("translator loaded in {:?}", start.elapsed()));
                            model = Some(m);
                        }
                        Err(e) => {
                            log(&format!("translator failed to load: {}", e.0));
                            continue;
                        }
                    }
                }
                let Some(m) = model.as_mut() else { continue };
                match m.translate(&sentence) {
                    Ok(ja) if !ja.is_empty() => {
                        let mut reply = ja.clone();
                        if let Some((kana, romaji)) = tipe_translate::reading::read(&ja) {
                            reply = format!("{ja}\n{kana}\n{romaji}");
                        }
                        engine.translation_arrived(id, &reply);
                    }
                    Ok(_) => {}
                    Err(e) => log(&format!("translation failed: {}", e.0)),
                }
            }
        });
        Mutex::new(tx)
    });
    if let Ok(s) = sender.lock() {
        let _ = s.send((engine, id, sentence));
    }
}

/// Downloads the model files with curl, in the background, then updates the menu.
pub fn start_download(engine: Arc<Shared>) {
    {
        let Ok(mut d) = DOWNLOADING.lock() else {
            return;
        };
        if *d || installed() {
            return;
        }
        *d = true;
    }
    set_status("Downloading the sentence translator...");
    std::thread::spawn(move || {
        match download() {
            Ok(()) => set_status("Sentence translator: installed (works offline)"),
            Err(e) => {
                log(&format!("translator download failed: {e}"));
                set_status("");
            }
        }
        if let Ok(mut d) = DOWNLOADING.lock() {
            *d = false;
        }
        zbus::block_on(engine.refresh_menu());
    });
}

fn download() -> Result<(), String> {
    let dir = tipe_translate::model_dir().ok_or("no folder for the model")?;
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    for name in tipe_translate::MODEL_FILES {
        let dest = dir.join(name);
        if std::fs::metadata(&dest)
            .map(|m| m.len() > 0)
            .unwrap_or(false)
        {
            continue;
        }
        let part = dir.join(format!("{name}.part"));
        let status = std::process::Command::new("curl")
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
            .arg(tipe_translate::file_url(name))
            .status()
            .map_err(|e| format!("couldn't start curl ({e})"))?;
        if !status.success() {
            let _ = std::fs::remove_file(&part);
            return Err(format!("{name} didn't download"));
        }
        std::fs::rename(&part, &dest).map_err(|e| e.to_string())?;
    }
    Ok(())
}
