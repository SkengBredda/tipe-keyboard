//! The offline sentence translator, served to the input method over a named pipe so the
//! model is loaded once, here, and never inside the apps you type in.
//!
//! Protocol: one message in (the English sentence, UTF-8), one message out (UTF-8: the
//! Japanese, then its kana and its romaji on the next lines when they could be worked
//! out; empty when the translator isn't installed or failed).

use std::os::windows::process::CommandExt;
use std::sync::Mutex;

use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{CloseHandle, HANDLE, INVALID_HANDLE_VALUE};
use windows::Win32::Storage::FileSystem::{
    FlushFileBuffers, ReadFile, WriteFile, PIPE_ACCESS_DUPLEX,
};
use windows::Win32::System::Pipes::{
    ConnectNamedPipe, CreateNamedPipeW, DisconnectNamedPipe, PIPE_READMODE_MESSAGE,
    PIPE_REJECT_REMOTE_CLIENTS, PIPE_TYPE_MESSAGE, PIPE_UNLIMITED_INSTANCES, PIPE_WAIT,
};

pub const PIPE: PCWSTR = w!("\\\\.\\pipe\\TipeTranslate");

/// What the settings window shows about the translator.
static STATUS: Mutex<String> = Mutex::new(String::new());
static DOWNLOADING: Mutex<bool> = Mutex::new(false);

pub fn installed() -> bool {
    tipe_translate::model_dir().is_some_and(|d| tipe_translate::is_installed(&d))
}

pub fn status() -> String {
    let s = STATUS.lock().map(|s| s.clone()).unwrap_or_default();
    if !s.is_empty() {
        return s;
    }
    if installed() {
        "Sentence translator: installed (works offline)".into()
    } else {
        "Sentence translator: not downloaded yet (about 125 MB)".into()
    }
}

fn set_status(s: impl Into<String>) {
    if let Ok(mut st) = STATUS.lock() {
        *st = s.into();
    }
}

/// Downloads the model files with Windows' own curl.exe, in the background.
pub fn start_download() {
    {
        let Ok(mut d) = DOWNLOADING.lock() else {
            return;
        };
        if *d {
            return;
        }
        *d = true;
    }
    std::thread::spawn(|| {
        let result = download();
        match &result {
            Ok(()) => set_status("Sentence translator: installed (works offline)"),
            Err(e) => set_status(format!(
                "Download failed: {e}. Check the internet and try again."
            )),
        }
        if let Ok(mut d) = DOWNLOADING.lock() {
            *d = false;
        }
    });
}

fn download() -> Result<(), String> {
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let dir = tipe_translate::model_dir().ok_or("no folder for the model")?;
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let curl = std::env::var_os("SystemRoot")
        .map(|r| {
            std::path::PathBuf::from(r)
                .join("System32")
                .join("curl.exe")
        })
        .filter(|p| p.exists())
        .unwrap_or_else(|| "curl.exe".into());
    let total = tipe_translate::MODEL_FILES.len();
    for (i, name) in tipe_translate::MODEL_FILES.iter().enumerate() {
        let dest = dir.join(name);
        if std::fs::metadata(&dest)
            .map(|m| m.len() > 0)
            .unwrap_or(false)
        {
            continue;
        }
        set_status(format!(
            "Downloading the sentence translator ({}/{total}: {name})...",
            i + 1
        ));
        let part = dir.join(format!("{name}.part"));
        let status = std::process::Command::new(&curl)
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
            .creation_flags(CREATE_NO_WINDOW)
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

/// Serves translations until the tray app quits. The model loads on the first request.
pub fn start_server() {
    std::thread::spawn(|| {
        let mut translator: Option<tipe_translate::Translator> = None;
        loop {
            let pipe = unsafe {
                CreateNamedPipeW(
                    PIPE,
                    PIPE_ACCESS_DUPLEX,
                    PIPE_TYPE_MESSAGE
                        | PIPE_READMODE_MESSAGE
                        | PIPE_WAIT
                        | PIPE_REJECT_REMOTE_CLIENTS,
                    PIPE_UNLIMITED_INSTANCES,
                    64 * 1024,
                    64 * 1024,
                    0,
                    None,
                )
            };
            if pipe == INVALID_HANDLE_VALUE || pipe.is_invalid() {
                std::thread::sleep(std::time::Duration::from_secs(5));
                continue;
            }
            serve_one(pipe, &mut translator);
            unsafe {
                let _ = DisconnectNamedPipe(pipe);
                let _ = CloseHandle(pipe);
            }
        }
    });
}

fn serve_one(pipe: HANDLE, translator: &mut Option<tipe_translate::Translator>) {
    unsafe {
        // Fails with ERROR_PIPE_CONNECTED when the client was quicker; that's fine.
        let _ = ConnectNamedPipe(pipe, None);
        let mut buf = vec![0u8; 16 * 1024];
        let mut read = 0u32;
        if ReadFile(pipe, Some(&mut buf), Some(&mut read), None).is_err() {
            return;
        }
        let english = String::from_utf8_lossy(&buf[..read as usize]).to_string();
        let japanese = translate(translator, &english);
        let mut written = 0u32;
        let _ = WriteFile(pipe, Some(japanese.as_bytes()), Some(&mut written), None);
        let _ = FlushFileBuffers(pipe);
    }
}

fn translate(translator: &mut Option<tipe_translate::Translator>, english: &str) -> String {
    if translator.is_none() {
        let Some(dir) = tipe_translate::model_dir().filter(|d| tipe_translate::is_installed(d))
        else {
            return String::new();
        };
        match tipe_translate::Translator::load(&dir) {
            Ok(t) => *translator = Some(t),
            Err(e) => {
                set_status(format!("Sentence translator couldn't load: {e}"));
                return String::new();
            }
        }
    }
    let japanese = translator
        .as_mut()
        .and_then(|t| t.translate(english).ok())
        .unwrap_or_default();
    if japanese.is_empty() {
        return japanese;
    }
    match tipe_translate::reading::read(&japanese) {
        Some((kana, romaji)) => format!("{japanese}\n{kana}\n{romaji}"),
        None => japanese,
    }
}
