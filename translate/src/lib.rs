//! Offline English to Japanese sentence translation with a small Marian model
//! (FuguMT, `staka/fugumt-en-ja`, CC BY-SA 4.0), run on the CPU with candle.
//!
//! The model folder holds the files from the model's Hugging Face page:
//! `config.json`, `pytorch_model.bin` (or `model.safetensors`), `source.spm`,
//! `target.spm` and `vocab.json`.

pub mod reading;
mod spm;

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use candle_core::{DType, Device, Tensor};
use candle_nn::VarBuilder;
use candle_transformers::models::marian::{Config, MTModel};

pub use spm::Unigram;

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

#[derive(Debug)]
pub struct Error(pub String);

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for Error {}

impl From<candle_core::Error> for Error {
    fn from(e: candle_core::Error) -> Self {
        Error(e.to_string())
    }
}

fn err(msg: impl Into<String>) -> Error {
    Error(msg.into())
}

pub struct Translator {
    model: MTModel,
    config: Config,
    source: Unigram,
    vocab: HashMap<String, u32>,
    pieces: Vec<String>,
    unk: u32,
    device: Device,
    cache: HashMap<String, String>,
}

/// Reads the model's config.json, filling in fields older Marian configs leave out.
fn load_config(dir: &Path) -> Result<Config, Error> {
    let text = std::fs::read_to_string(dir.join("config.json"))
        .map_err(|e| err(format!("config.json: {e}")))?;
    let mut v: serde_json::Value =
        serde_json::from_str(&text).map_err(|e| err(format!("config.json: {e}")))?;
    let obj = v
        .as_object_mut()
        .ok_or_else(|| err("config.json is not an object"))?;
    let eos = obj.get("eos_token_id").cloned().unwrap_or(0.into());
    obj.entry("forced_eos_token_id").or_insert(eos);
    if obj.get("forced_eos_token_id").is_some_and(|x| x.is_null()) {
        let eos = obj["eos_token_id"].clone();
        obj.insert("forced_eos_token_id".into(), eos);
    }
    obj.entry("use_cache").or_insert(true.into());
    obj.entry("is_encoder_decoder").or_insert(true.into());
    obj.entry("share_encoder_decoder_embeddings")
        .or_insert(true.into());
    obj.entry("activation_function").or_insert("swish".into());
    serde_json::from_value(v).map_err(|e| err(format!("config.json: {e}")))
}

impl Translator {
    pub fn load(dir: &Path) -> Result<Translator, Error> {
        let device = Device::Cpu;
        let config = load_config(dir)?;
        let safetensors = dir.join("model.safetensors");
        let vb = if safetensors.exists() {
            // SAFETY: the file is only read, and nothing else writes it while Tipe runs.
            unsafe { VarBuilder::from_mmaped_safetensors(&[safetensors], DType::F32, &device)? }
        } else {
            VarBuilder::from_pth(dir.join("pytorch_model.bin"), DType::F32, &device)?
        };
        let model = MTModel::new(&config, vb)?;
        let source = Unigram::load(&dir.join("source.spm"))?;
        let vocab_text = std::fs::read_to_string(dir.join("vocab.json"))
            .map_err(|e| err(format!("vocab.json: {e}")))?;
        let vocab: HashMap<String, u32> =
            serde_json::from_str(&vocab_text).map_err(|e| err(format!("vocab.json: {e}")))?;
        let size = vocab.values().copied().max().unwrap_or(0) as usize + 1;
        let mut pieces = vec![String::new(); size];
        for (p, id) in &vocab {
            pieces[*id as usize] = p.clone();
        }
        let unk = vocab.get("<unk>").copied().unwrap_or(1);
        Ok(Translator {
            model,
            config,
            source,
            vocab,
            pieces,
            unk,
            device,
            cache: HashMap::new(),
        })
    }

    /// Translates one English sentence into Japanese.
    pub fn translate(&mut self, english: &str) -> Result<String, Error> {
        let english = english.trim();
        if english.is_empty() {
            return Ok(String::new());
        }
        if let Some(hit) = self.cache.get(english) {
            return Ok(hit.clone());
        }
        let mut ids: Vec<u32> = self
            .source
            .encode(english)
            .iter()
            .map(|p| self.vocab.get(p.as_str()).copied().unwrap_or(self.unk))
            .collect();
        ids.truncate(250);
        ids.push(self.config.eos_token_id);
        let input = Tensor::new(ids.as_slice(), &self.device)?.unsqueeze(0)?;
        let encoded = self.model.encoder().forward(&input, 0)?;
        let mut out = vec![self.config.decoder_start_token_id];
        let max = (ids.len() * 3).clamp(16, 256);
        for i in 0..max {
            let context = if i == 0 { out.len() } else { 1 };
            let start = out.len() - context;
            let step = Tensor::new(&out[start..], &self.device)?.unsqueeze(0)?;
            let logits = self.model.decode(&step, &encoded, start)?;
            let logits = logits.squeeze(0)?;
            let last = logits.get(logits.dim(0)? - 1)?;
            // Never pick padding.
            let mut scores: Vec<f32> = last.to_vec1()?;
            if let Some(s) = scores.get_mut(self.config.pad_token_id as usize) {
                *s = f32::NEG_INFINITY;
            }
            let next = scores
                .iter()
                .enumerate()
                .max_by(|a, b| a.1.total_cmp(b.1))
                .map(|(i, _)| i as u32)
                .unwrap_or(self.config.eos_token_id);
            if next == self.config.eos_token_id || next == self.config.forced_eos_token_id {
                break;
            }
            out.push(next);
        }
        self.model.reset_kv_cache();
        let text = self.detokenize(&out[1..]);
        if self.cache.len() > 500 {
            self.cache.clear();
        }
        self.cache.insert(english.to_string(), text.clone());
        Ok(text)
    }

    fn detokenize(&self, ids: &[u32]) -> String {
        let mut s = String::new();
        for id in ids {
            let p = self
                .pieces
                .get(*id as usize)
                .map(String::as_str)
                .unwrap_or("");
            if p.starts_with('<') && p.ends_with('>') {
                continue;
            }
            s.push_str(p);
        }
        s.replace('\u{2581}', " ").trim().to_string()
    }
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
