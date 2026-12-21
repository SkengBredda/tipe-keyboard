//! The offline sentence translator (FuguMT), loaded in Tipe's own engine process on the
//! first finished sentence. The settings window downloads it.

use std::sync::mpsc::{channel, Sender};
use std::sync::{Arc, Mutex, OnceLock};

use crate::engine::Shared;
use crate::log;

type Job = (Arc<Shared>, u64, String);

pub fn installed() -> bool {
    tipe_translate::model_dir().is_some_and(|d| tipe_translate::is_installed(&d))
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
