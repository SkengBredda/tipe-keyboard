//! The offline sentence translator's files: what they are, where they come from and
//! where Tipe keeps them. Kept here, apart from the translator, so the settings apps can
//! download it without building the translator itself.

use std::path::{Path, PathBuf};

/// The files the model needs, and where they are downloaded from.
pub const MODEL_REPO: &str = "staka/fugumt-en-ja";
pub const MODEL_FILES: &[&str] = &[
    "config.json",
    "pytorch_model.bin",
    "source.spm",
    "target.spm",
    "vocab.json",
];

pub fn file_url(name: &str) -> String {
    format!("https://huggingface.co/{MODEL_REPO}/resolve/main/{name}")
}

/// Whether every model file is in `dir`.
pub fn is_installed(dir: &Path) -> bool {
    MODEL_FILES.iter().all(|f| {
        let p = dir.join(f);
        let alt = f == &"pytorch_model.bin" && dir.join("model.safetensors").exists();
        alt || std::fs::metadata(p).map(|m| m.len() > 0).unwrap_or(false)
    })
}

/// Where Tipe keeps the model on Linux: `~/.local/share/tipe/fugumt-en-ja`.
#[cfg(not(windows))]
pub fn model_dir() -> Option<PathBuf> {
    let base = match std::env::var_os("XDG_DATA_HOME") {
        Some(v) if !v.is_empty() => PathBuf::from(v),
        _ => PathBuf::from(std::env::var_os("HOME")?).join(".local/share"),
    };
    Some(base.join("tipe").join("fugumt-en-ja"))
}

/// Where Tipe keeps the model: `%LOCALAPPDATA%\Tipe\fugumt-en-ja`.
#[cfg(windows)]
pub fn model_dir() -> Option<PathBuf> {
    let base = std::env::var_os("LOCALAPPDATA").or_else(|| std::env::var_os("APPDATA"))?;
    Some(PathBuf::from(base).join("Tipe").join("fugumt-en-ja"))
}
