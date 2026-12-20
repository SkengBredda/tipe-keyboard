use std::collections::HashMap;

/// One Japanese match for an English word.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    /// Reading in kana, for example "たべる".
    pub kana: String,
    /// Usual written form with kanji, for example "食べる". Empty when the word is written in kana.
    pub kanji: String,
    /// Short English meaning of this match, for example "to eat".
    pub meaning: String,
}

/// English to Japanese word list, best match first for each English word.
pub struct Dictionary {
    map: HashMap<String, Vec<Entry>>,
}

impl Dictionary {
    /// Parses the `data/en-ja.tsv` format: `english<TAB>kana<TAB>kanji<TAB>meaning`.
    pub fn from_tsv(text: &str) -> Self {
        let mut map: HashMap<String, Vec<Entry>> = HashMap::new();
        for line in text.lines() {
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let mut parts = line.split('\t');
            let (Some(key), Some(kana), Some(kanji), Some(meaning)) =
                (parts.next(), parts.next(), parts.next(), parts.next())
            else {
                continue;
            };
            map.entry(key.to_string()).or_default().push(Entry {
                kana: kana.to_string(),
                kanji: kanji.to_string(),
                meaning: meaning.to_string(),
            });
        }
        Dictionary { map }
    }

    /// The word list bundled with Tipe.
    pub fn bundled() -> Self {
        Self::from_tsv(include_str!("../../data/en-ja.tsv"))
    }

    pub fn len(&self) -> usize {
        self.map.len()
    }

    pub fn is_empty(&self) -> bool {
        self.map.is_empty()
    }

    /// Looks up an English word or short phrase. For an inflected word ("cats", "running")
    /// the matches for its base form come first, then matches for the exact word.
    pub fn lookup(&self, word: &str) -> Vec<Entry> {
        let w = word.trim().to_lowercase().replace('\u{2019}', "'");
        if w.is_empty() {
            return Vec::new();
        }
        let exact = self.map.get(&w);
        // Plurals and short words ("yes", "bus") are usually in the list as they are;
        // verb forms ("running", "studied") read better as their base verb.
        let verb_form = w.len() > 4 && (w.ends_with("ing") || w.ends_with("ed"));
        let base = if exact.is_some() && !verb_form {
            None
        } else {
            base_forms(&w)[1..].iter().find_map(|f| self.map.get(f))
        };
        let mut out: Vec<Entry> = Vec::new();
        for e in base
            .into_iter()
            .flatten()
            .chain(exact.into_iter().flatten())
        {
            if !out.iter().any(|o| o.kana == e.kana && o.kanji == e.kanji) {
                out.push(e.clone());
            }
        }
        out.truncate(4);
        out
    }

    /// Whether a word or phrase is in the dictionary as it is.
    pub fn contains(&self, phrase: &str) -> bool {
        self.map.contains_key(phrase)
    }
}

/// The word itself, then likely dictionary forms of an inflected English word.
fn base_forms(w: &str) -> Vec<String> {
    let mut out = vec![w.to_string()];
    let mut push = |s: String| {
        if s.len() >= 2 && !out.contains(&s) {
            out.push(s);
        }
    };
    if let Some(stem) = w.strip_suffix("ies") {
        push(format!("{stem}y"));
    }
    if let Some(stem) = w.strip_suffix("es") {
        push(stem.to_string());
    }
    if let Some(stem) = w.strip_suffix("'s") {
        push(stem.to_string());
    }
    if let Some(stem) = w.strip_suffix('s') {
        if !w.ends_with("ss") {
            push(stem.to_string());
        }
    }
    for suffix in ["ing", "ed"] {
        if let Some(stem) = w.strip_suffix(suffix) {
            push(stem.to_string());
            push(format!("{stem}e"));
            let b = stem.as_bytes();
            if b.len() >= 2 && b[b.len() - 1] == b[b.len() - 2] {
                push(stem[..stem.len() - 1].to_string());
            }
            if suffix == "ed" {
                if let Some(s) = stem.strip_suffix('i') {
                    push(format!("{s}y"));
                }
            }
        }
    }
    for suffix in ["er", "est"] {
        if let Some(stem) = w.strip_suffix(suffix) {
            push(stem.to_string());
            push(format!("{stem}e"));
            if let Some(s) = stem.strip_suffix('i') {
                push(format!("{s}y"));
            }
            let b = stem.as_bytes();
            if b.len() >= 2 && b[b.len() - 1] == b[b.len() - 2] {
                push(stem[..stem.len() - 1].to_string());
            }
        }
    }
    if let Some(stem) = w.strip_suffix("ly") {
        push(stem.to_string());
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bundled_has_common_words() {
        let d = Dictionary::bundled();
        assert!(d.len() > 10_000);
        assert_eq!(d.lookup("dog")[0].kana, "いぬ");
        assert_eq!(d.lookup("dog")[0].kanji, "犬");
        assert_eq!(d.lookup("Hello")[0].kana, "こんにちは");
        assert_eq!(d.lookup("eat")[0].kanji, "食べる");
    }

    #[test]
    fn inflected_words_find_their_base() {
        let d = Dictionary::bundled();
        assert_eq!(d.lookup("dogs")[0].kana, "いぬ");
        assert_eq!(d.lookup("running")[0].kanji, "走る");
        assert_eq!(d.lookup("eating")[0].kanji, "食べる");
        assert_eq!(d.lookup("studied")[0].kanji, "勉強");
        assert_eq!(d.lookup("bigger")[0].kanji, "大きい");
    }

    #[test]
    fn unknown_word_is_empty() {
        let d = Dictionary::bundled();
        assert!(d.lookup("qwzxv").is_empty());
        assert_eq!(d.lookup("yes")[0].kana, "はい");
        assert!(d.lookup("").is_empty());
    }
}
