use std::collections::HashMap;

/// How an English word is used in one sense of a match.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role {
    Verb,
    Noun,
    Adjective,
    Adverb,
    Expression,
}

impl Role {
    fn from_code(code: &str) -> Role {
        match code {
            "v" => Role::Verb,
            "a" => Role::Adjective,
            "r" => Role::Adverb,
            "x" => Role::Expression,
            _ => Role::Noun,
        }
    }
}

/// One Japanese match for an English word. Borrows from the bundled word list, so the
/// list costs no extra memory per entry.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    /// Reading in kana, for example "たべる".
    pub kana: &'static str,
    /// Usual written form with kanji, for example "食べる". Empty when the word is written in kana.
    pub kanji: &'static str,
    /// Short English meaning of this match, for example "to eat".
    pub meaning: &'static str,
    /// How the English word is used in this match.
    pub role: Role,
    /// Other English words from this entry's meanings, space separated, used for context.
    pub context: &'static str,
}

/// English to Japanese word list, best match first for each English word.
pub struct Dictionary {
    map: HashMap<&'static str, Vec<Entry>>,
}

impl Dictionary {
    /// Parses the `data/en-ja.tsv` format:
    /// `english<TAB>kana<TAB>kanji<TAB>meaning[<TAB>role<TAB>context]`.
    pub fn from_tsv(text: &'static str) -> Self {
        let mut map: HashMap<&'static str, Vec<Entry>> = HashMap::new();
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
            let role = Role::from_code(parts.next().unwrap_or(""));
            let context = parts.next().unwrap_or("");
            map.entry(key).or_default().push(Entry {
                kana,
                kanji,
                meaning,
                role,
                context,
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
        let exact = self.map.get(w.as_str());
        // Plurals and short words ("yes", "bus") are usually in the list as they are;
        // verb forms ("running", "studied") read better as their base verb.
        // ...unless the word is its own adjective or noun ("dogged" is 頑強, not 犬).
        let verb_form = w.len() > 4
            && (w.ends_with("ing") || w.ends_with("ed"))
            && !exact.is_some_and(|e| matches!(e.first().map(|e| e.role), Some(Role::Adjective)));
        let base = if exact.is_some() && !verb_form {
            None
        } else {
            base_forms(&w)[1..]
                .iter()
                .find_map(|f| self.map.get(f.as_str()))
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
        out.truncate(6);
        out
    }

    /// Whether a word or phrase is in the dictionary as it is.
    pub fn contains(&self, phrase: &str) -> bool {
        self.map.contains_key(phrase)
    }
}

/// Irregular English verb forms and their base verb.
const IRREGULAR: &[(&str, &str)] = &[
    ("ate", "eat"),
    ("eaten", "eat"),
    ("went", "go"),
    ("gone", "go"),
    ("saw", "see"),
    ("seen", "see"),
    ("took", "take"),
    ("taken", "take"),
    ("sat", "sit"),
    ("stood", "stand"),
    ("came", "come"),
    ("gave", "give"),
    ("given", "give"),
    ("got", "get"),
    ("gotten", "get"),
    ("made", "make"),
    ("said", "say"),
    ("told", "tell"),
    ("thought", "think"),
    ("bought", "buy"),
    ("brought", "bring"),
    ("caught", "catch"),
    ("taught", "teach"),
    ("fought", "fight"),
    ("sought", "seek"),
    ("found", "find"),
    ("felt", "feel"),
    ("left", "leave"),
    ("kept", "keep"),
    ("slept", "sleep"),
    ("met", "meet"),
    ("ran", "run"),
    ("won", "win"),
    ("wrote", "write"),
    ("written", "write"),
    ("spoke", "speak"),
    ("spoken", "speak"),
    ("drank", "drink"),
    ("drunk", "drink"),
    ("drove", "drive"),
    ("driven", "drive"),
    ("rode", "ride"),
    ("ridden", "ride"),
    ("flew", "fly"),
    ("flown", "fly"),
    ("knew", "know"),
    ("known", "know"),
    ("grew", "grow"),
    ("grown", "grow"),
    ("threw", "throw"),
    ("thrown", "throw"),
    ("drew", "draw"),
    ("drawn", "draw"),
    ("began", "begin"),
    ("begun", "begin"),
    ("sang", "sing"),
    ("sung", "sing"),
    ("swam", "swim"),
    ("swum", "swim"),
    ("chose", "choose"),
    ("chosen", "choose"),
    ("forgot", "forget"),
    ("forgotten", "forget"),
    ("broke", "break"),
    ("broken", "break"),
    ("woke", "wake"),
    ("woken", "wake"),
    ("wore", "wear"),
    ("worn", "wear"),
    ("fell", "fall"),
    ("fallen", "fall"),
    ("held", "hold"),
    ("heard", "hear"),
    ("paid", "pay"),
    ("sold", "sell"),
    ("sent", "send"),
    ("spent", "spend"),
    ("built", "build"),
    ("lost", "lose"),
    ("lent", "lend"),
    ("meant", "mean"),
    ("led", "lead"),
    ("fed", "feed"),
    ("hid", "hide"),
    ("hidden", "hide"),
    ("bit", "bite"),
    ("shot", "shoot"),
    ("understood", "understand"),
    ("became", "become"),
    ("did", "do"),
    ("done", "do"),
    ("had", "have"),
    ("has", "have"),
    ("was", "be"),
    ("were", "be"),
    ("children", "child"),
    ("men", "man"),
    ("women", "woman"),
    ("people", "person"),
    ("feet", "foot"),
    ("teeth", "tooth"),
    ("mice", "mouse"),
    ("better", "good"),
    ("best", "good"),
    ("worse", "bad"),
    ("worst", "bad"),
];

/// The word itself, then likely dictionary forms of an inflected English word.
pub(crate) fn base_forms(w: &str) -> Vec<String> {
    let mut out = vec![w.to_string()];
    if let Some((_, base)) = IRREGULAR.iter().find(|(form, _)| *form == w) {
        out.push(base.to_string());
    }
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
    fn words_that_look_inflected_keep_their_own_meaning() {
        let d = Dictionary::bundled();
        assert_eq!(d.lookup("dogged")[0].kanji, "頑強");
        assert_eq!(d.lookup("banker")[0].kanji, "銀行家");
        assert_eq!(d.lookup("running")[0].kanji, "走る");
    }

    #[test]
    fn bundled_has_common_words() {
        let d = Dictionary::bundled();
        assert!(d.len() > 10_000);
        assert_eq!(d.lookup("dog")[0].kana, "いぬ");
        assert_eq!(d.lookup("dog")[0].kanji, "犬");
        assert_eq!(d.lookup("Hello")[0].kana, "こんにちは");
        assert_eq!(d.lookup("eat")[0].kanji, "食べる");
        assert_eq!(d.lookup("eat")[0].role, Role::Verb);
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
        assert!(d.lookup("").is_empty());
        assert_eq!(d.lookup("yes")[0].kana, "はい");
    }
}
