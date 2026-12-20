//! Picks the right Japanese for an English word from the words typed before it.
//!
//! Two signals, both cheap and offline:
//! 1. The word just before suggests how the word is used: "to run" and "I run" are verbs,
//!    "a run" is a noun, "very light" is an adjective.
//! 2. Earlier words in the sentence that also appear in a match's meanings (or share a
//!    topic with them) point to that match: "run a company" prefers 営む (run a business).

use crate::dict::{base_forms, Entry, Role};

/// The English words of the current sentence that come before `phrase_start` (a byte index
/// into `text`), lowercased, nearest last.
pub fn sentence_words(text: &str, phrase_start: usize) -> Vec<String> {
    let before = &text[..phrase_start.min(text.len())];
    let start = before
        .rfind(['.', '!', '?', '\n', '。', '！', '？'])
        .map(|i| i + 1)
        .unwrap_or(0);
    before[start..]
        .split(|c: char| !(c.is_ascii_alphabetic() || c == '\''))
        .filter(|w| !w.is_empty())
        .map(|w| w.to_lowercase())
        .collect()
}

const VERB_CUES: &[&str] = &[
    "to",
    "will",
    "would",
    "can",
    "could",
    "should",
    "must",
    "might",
    "may",
    "i",
    "you",
    "we",
    "they",
    "he",
    "she",
    "don't",
    "didn't",
    "doesn't",
    "won't",
    "can't",
    "cannot",
    "let's",
    "lets",
    "please",
    "gonna",
    "wanna",
    "always",
    "never",
    "often",
    "usually",
    "sometimes",
    "just",
    "also",
    "really",
    "and",
    "did",
    "do",
    "does",
    "not",
];
const NOUN_CUES: &[&str] = &[
    "a", "an", "the", "my", "your", "his", "her", "our", "their", "its", "this", "that", "these",
    "those", "some", "any", "many", "few", "of", "in", "on", "at", "with", "for", "from", "every",
    "each", "no", "big", "small", "good", "bad", "new", "old", "great", "little", "nice", "first",
    "last", "next", "same", "other", "another", "two", "three",
];
const ADJ_CUES: &[&str] = &[
    "very",
    "so",
    "too",
    "quite",
    "is",
    "are",
    "was",
    "were",
    "be",
    "been",
    "am",
    "more",
    "most",
    "less",
    "looks",
    "look",
    "seems",
    "seem",
    "feel",
    "feels",
    "felt",
    "it's",
    "i'm",
    "you're",
    "really",
    "pretty",
    "extremely",
];

/// Small topic groups, so "company" can point to a meaning that says "business".
const TOPICS: &[&[&str]] = &[
    &[
        "business",
        "company",
        "firm",
        "shop",
        "store",
        "office",
        "restaurant",
        "factory",
        "organization",
        "organisation",
        "enterprise",
        "corporation",
        "manage",
        "management",
        "operate",
        "boss",
        "work",
        "job",
    ],
    &[
        "money",
        "bank",
        "pay",
        "paid",
        "cash",
        "account",
        "loan",
        "price",
        "cost",
        "buy",
        "sell",
        "financial",
        "finance",
        "banking",
        "deposit",
        "savings",
    ],
    &[
        "river",
        "lake",
        "sea",
        "water",
        "shore",
        "coast",
        "embankment",
        "beach",
        "fish",
        "fishing",
        "boat",
    ],
    &[
        "food",
        "eat",
        "meal",
        "dinner",
        "lunch",
        "breakfast",
        "cook",
        "cooking",
        "restaurant",
        "taste",
        "delicious",
        "drink",
        "kitchen",
    ],
    &[
        "car", "drive", "driving", "road", "train", "bus", "station", "vehicle", "travel", "trip",
        "journey", "airport", "flight", "ticket", "route",
    ],
    &[
        "computer", "program", "software", "code", "app", "file", "internet", "website", "online",
        "machine", "phone", "game", "data",
    ],
    &[
        "school",
        "study",
        "class",
        "teacher",
        "student",
        "lesson",
        "exam",
        "test",
        "learn",
        "university",
        "homework",
        "book",
        "read",
    ],
    &[
        "sport", "football", "soccer", "match", "team", "game", "play", "player", "ball", "race",
        "score", "goal", "win",
    ],
    &[
        "doctor", "hospital", "sick", "ill", "medicine", "pain", "health", "medical", "nurse",
        "dentist", "tooth", "teeth",
    ],
    &[
        "weather", "rain", "sun", "sunny", "snow", "wind", "cold", "hot", "cloud", "sky", "storm",
    ],
    &[
        "music", "song", "sing", "band", "guitar", "piano", "concert", "listen", "play", "album",
    ],
    &[
        "lamp",
        "bright",
        "dark",
        "lamp",
        "sun",
        "illumination",
        "glow",
        "switch",
        "electric",
        "electricity",
    ],
    &["weight", "heavy", "carry", "bag", "lift", "easy"],
];

fn expected_role(prev: Option<&str>) -> Option<Role> {
    let p = prev?;
    if ADJ_CUES.contains(&p) {
        return Some(Role::Adjective);
    }
    if NOUN_CUES.contains(&p) {
        return Some(Role::Noun);
    }
    if VERB_CUES.contains(&p) {
        return Some(Role::Verb);
    }
    None
}

fn stems(word: &str) -> Vec<String> {
    base_forms(word)
}

/// Reorders `entries` (best first) using the words before the phrase, nearest last.
/// Returns the entries unchanged when the context says nothing useful.
pub fn rank(entries: &[Entry], before: &[String]) -> Vec<Entry> {
    if entries.len() < 2 {
        return entries.to_vec();
    }
    let prev = before.last().map(String::as_str);
    let role = expected_role(prev);
    let content: Vec<&str> = before
        .iter()
        .rev()
        .take(8)
        .map(String::as_str)
        .filter(|w| {
            w.len() > 2 && !VERB_CUES.contains(w) && !NOUN_CUES.contains(w) && !ADJ_CUES.contains(w)
        })
        .collect();
    let mut scored: Vec<(f32, usize, &Entry)> = entries
        .iter()
        .enumerate()
        .map(|(i, e)| {
            // The word list's own order is a strong prior: each step down costs a little.
            let mut score = -(i as f32) * 0.6;
            if let Some(r) = role {
                if e.role == r || (r == Role::Adjective && e.role == Role::Adverb) {
                    score += 2.0;
                } else if e.role != Role::Expression {
                    score -= 0.8;
                }
            }
            let gloss: Vec<&str> = e
                .context
                .split(' ')
                .chain(e.meaning.split(|c: char| !c.is_ascii_alphabetic()))
                .filter(|w| w.len() > 2)
                .collect();
            for w in &content {
                let forms = stems(w);
                if gloss.iter().any(|g| forms.iter().any(|f| f == g)) {
                    score += 1.6;
                    continue;
                }
                let shared = TOPICS.iter().any(|t| {
                    forms.iter().any(|f| t.contains(&f.as_str()))
                        && gloss.iter().any(|g| t.contains(g))
                });
                if shared {
                    score += 1.1;
                }
            }
            (score, i, e)
        })
        .collect();
    scored.sort_by(|a, b| {
        b.0.partial_cmp(&a.0)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then(a.1.cmp(&b.1))
    });
    scored.into_iter().map(|(_, _, e)| e.clone()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Dictionary;

    fn best(d: &Dictionary, sentence: &str, word: &str) -> &'static str {
        let before = sentence_words(sentence, sentence.len());
        let ranked = rank(&d.lookup(word), &before);
        let e = &ranked[0];
        if e.kanji.is_empty() {
            e.kana
        } else {
            e.kanji
        }
    }

    #[test]
    fn previous_word_sets_the_role() {
        let d = Dictionary::bundled();
        assert_eq!(best(&d, "I like to ", "play"), "遊ぶ");
        assert_eq!(best(&d, "we watched a ", "play"), "芝居");
        assert_eq!(best(&d, "this bag is very ", "light"), "軽い");
    }

    #[test]
    fn earlier_words_pick_the_topic() {
        let d = Dictionary::bundled();
        assert_eq!(best(&d, "I sat by the river ", "bank"), "岸");
        assert_eq!(best(&d, "I need money from the ", "bank"), "銀行");
        assert_eq!(
            best(&d, "my dad wants to run a company. He will ", "run"),
            "走る"
        );
        assert_eq!(
            best(&d, "she wants to start a business and ", "run"),
            "営む"
        );
    }

    #[test]
    fn sentence_stops_at_full_stop() {
        let s = "Hello there. I want to";
        assert_eq!(sentence_words(s, s.len()), vec!["i", "want", "to"]);
    }

    #[test]
    fn no_context_keeps_order() {
        let d = Dictionary::bundled();
        assert_eq!(best(&d, "", "dog"), "犬");
        assert_eq!(best(&d, "", "bank"), "銀行");
    }
}
