//! Tipe's shared core, used by every platform front end.
//!
//! - [`Dictionary`]: offline English to Japanese word lookup built from JMdict.
//! - [`romaji`]: kana to Hepburn romaji.
//! - [`WordTracker`]: follows the English word being typed from key presses.

mod dict;
pub mod romaji;
mod tracker;

pub use dict::{Dictionary, Entry};
pub use tracker::{Found, WordTracker};

/// The writing form Tipe shows first and inserts on a click.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Form {
    Kana,
    Kanji,
    Romaji,
}

impl Form {
    pub const ALL: [Form; 3] = [Form::Kana, Form::Kanji, Form::Romaji];
}

impl Entry {
    /// The text for one writing form. Kanji falls back to kana when the word has no kanji.
    pub fn text(&self, form: Form) -> String {
        match form {
            Form::Kana => self.kana.clone(),
            Form::Kanji => {
                if self.kanji.is_empty() {
                    self.kana.clone()
                } else {
                    self.kanji.clone()
                }
            }
            Form::Romaji => romaji::to_romaji(&self.kana),
        }
    }
}
