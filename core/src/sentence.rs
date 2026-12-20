//! Word-by-word Japanese for a finished English sentence: a learning aid that shows
//! the Japanese for each meaningful word, in the order it was typed.

use crate::context;
use crate::dict::{Dictionary, Entry};

/// Little words that have no Japanese of their own (or only grammar), left out.
const SKIP: &[&str] = &[
    "a", "an", "the", "to", "of", "is", "am", "are", "was", "were", "be", "been", "being", "do",
    "does", "did", "'s", "will", "would", "shall", "that", "which", "than", "so",
    // Prepositions and joining words become particles in Japanese, which a word-by-word
    // list can't place correctly, so they are left out rather than shown wrongly.
    "on", "in", "at", "by", "for", "with", "from", "as", "and", "or", "but", "into", "onto",
    "about",
];

/// One word of the sentence and the Japanese picked for it.
#[derive(Clone, Debug)]
pub struct Piece {
    pub english: String,
    pub entry: Entry,
}

/// If `text` (the text before the cursor) ends with a finished sentence (". ", "!", "?",
/// with at most one space after), returns that sentence with its end mark, which the
/// translator needs ("You like coffee?" is a question).
pub fn ended_sentence(text: &str) -> Option<&str> {
    let t = text.strip_suffix(' ').unwrap_or(text);
    let body = t.strip_suffix(['.', '!', '?'])?;
    let mark = &t[body.len()..];
    let start = body
        .rfind(['.', '!', '?', '\n', '。', '！', '？'])
        .map(|i| i + body[i..].chars().next().map_or(1, char::len_utf8))
        .unwrap_or(0);
    let s = body[start..].trim_start();
    if s.trim().is_empty() || s.ends_with(' ') {
        return None;
    }
    let from = t.len() - s.len() - mark.len();
    Some(&t[from..])
}

/// The Japanese for each meaningful word of `sentence`. Two-word phrases in the
/// dictionary ("thank you") are kept together; `use_context` lets earlier words pick
/// each word's meaning.
pub fn gloss(dict: &Dictionary, sentence: &str, use_context: bool) -> Vec<Piece> {
    let words: Vec<String> = sentence
        .split(|c: char| !(c.is_ascii_alphabetic() || c == '\'' || c == '\u{2019}'))
        .filter(|w| !w.is_empty())
        .map(|w| w.to_lowercase().replace('\u{2019}', "'"))
        .collect();
    let mut out = Vec::new();
    let mut i = 0;
    while i < words.len() {
        if i + 1 < words.len() && !SKIP.contains(&words[i + 1].as_str()) {
            let pair = format!("{} {}", words[i], words[i + 1]);
            if dict.contains(&pair) {
                if let Some(e) = pick(dict, &pair, &words[..i], use_context) {
                    out.push(Piece {
                        english: pair,
                        entry: e,
                    });
                }
                i += 2;
                continue;
            }
        }
        let w = &words[i];
        if !SKIP.contains(&w.as_str()) {
            if let Some(e) = pick(dict, w, &words[..i], use_context) {
                out.push(Piece {
                    english: w.clone(),
                    entry: e,
                });
            }
        }
        i += 1;
    }
    out
}

fn pick(dict: &Dictionary, word: &str, before: &[String], use_context: bool) -> Option<Entry> {
    let entries = dict.lookup(word);
    let ranked = if use_context {
        context::rank(&entries, before)
    } else {
        entries
    };
    ranked.into_iter().next()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_the_sentence_that_just_ended() {
        assert_eq!(ended_sentence("Hi. I like dogs. "), Some("I like dogs."));
        assert_eq!(
            ended_sentence("Where is the bank?"),
            Some("Where is the bank?")
        );
        assert_eq!(ended_sentence("I like dogs"), None);
        assert_eq!(ended_sentence("Hello."), Some("Hello."));
        assert_eq!(ended_sentence("Hi.  "), None);
        assert_eq!(ended_sentence("Hi. ."), None);
    }

    #[test]
    fn glosses_each_meaningful_word() {
        let d = Dictionary::bundled();
        let g = gloss(&d, "I want to eat the cake", true);
        let en: Vec<&str> = g.iter().map(|p| p.english.as_str()).collect();
        assert_eq!(en, ["i", "want", "eat", "cake"]);
        assert_eq!(g[0].entry.kanji, "私");
        assert_eq!(g[2].entry.kanji, "食べる");
        assert_eq!(g[3].entry.kana, "ケーキ");
        let g = gloss(&d, "My mother took me to the station and the library", true);
        let jp: Vec<&str> = g.iter().map(|p| p.entry.kana).collect();
        assert!(jp.contains(&"えき") && jp.contains(&"としょかん"), "{jp:?}");
        assert!(
            g.iter()
                .any(|p| p.english == "took" && p.entry.kana == "とる"),
            "{g:?}"
        );
    }

    #[test]
    fn context_picks_the_sense() {
        let d = Dictionary::bundled();
        let g = gloss(&d, "we sat on the river bank", true);
        assert_eq!(g.last().unwrap().entry.kanji, "岸");
        let g = gloss(&d, "thank you very much", true);
        assert_eq!(g[0].english, "thank you");
    }
}
