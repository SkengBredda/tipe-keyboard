//! Finds the English word the user has just typed, from the text before the cursor.

/// The English word or two-word phrase at the end of the text before the cursor.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Found {
    /// What to look up, for example "thank you".
    pub phrase: String,
    /// Where the phrase starts, counted back from the cursor in UTF-16 units
    /// (the unit Windows text APIs use).
    pub start_back: usize,
    /// Length of the phrase in UTF-16 units.
    pub len: usize,
}

/// Follows the English word being typed.
pub struct WordTracker;

fn is_word_char(c: char) -> bool {
    c.is_ascii_alphabetic() || c == '\'' || c == '\u{2019}' || c == '-'
}

fn utf16_len(s: &str) -> usize {
    s.chars().map(char::len_utf16).sum()
}

impl WordTracker {
    /// Returns the last word before the cursor. One trailing space is allowed, so the
    /// bubble still shows a word just after it is finished. `known` says whether a phrase
    /// is in the dictionary, used to prefer two-word phrases such as "thank you".
    pub fn find(text_before_caret: &str, known: impl Fn(&str) -> bool) -> Option<Found> {
        let mut rest = text_before_caret;
        let mut trailing = 0;
        if let Some(stripped) = rest.strip_suffix(' ') {
            rest = stripped;
            trailing = 1;
        }
        let words = trailing_words(rest, 2);
        let last = words.last()?.clone();
        if words.len() == 2 {
            let (first, gap) = &words[0];
            let phrase = format!("{} {}", first.trim_matches(trim), last.0.trim_matches(trim));
            if known(&phrase.to_lowercase()) {
                let len = utf16_len(first) + gap + utf16_len(&last.0);
                return Some(Found {
                    phrase,
                    start_back: len + trailing,
                    len,
                });
            }
        }
        let word = last.0.trim_end_matches(trim);
        let lead = utf16_len(&last.0) - utf16_len(last.0.trim_start_matches(trim));
        let word_trimmed = word.trim_start_matches(trim);
        if word_trimmed.is_empty() {
            return None;
        }
        let tail = utf16_len(&last.0) - utf16_len(word);
        let len = utf16_len(word_trimmed);
        Some(Found {
            phrase: word_trimmed.to_string(),
            start_back: len + tail + trailing,
            len,
        })
        .filter(|_| lead <= utf16_len(&last.0))
    }
}

fn trim(c: char) -> bool {
    c == '\'' || c == '\u{2019}' || c == '-'
}

/// Up to `n` words at the end of `s`, each with the number of spaces after it (one at most).
/// Stops at anything that is not a word character or a single space between words.
fn trailing_words(s: &str, n: usize) -> Vec<(String, usize)> {
    let chars: Vec<char> = s.chars().collect();
    let mut end = chars.len();
    let mut out: Vec<(String, usize)> = Vec::new();
    let mut gap = 0;
    while out.len() < n && end > 0 {
        let mut start = end;
        while start > 0 && is_word_char(chars[start - 1]) {
            start -= 1;
        }
        if start == end {
            break;
        }
        // A word glued to a digit or other letters (e.g. "abc123def") is not English text.
        if start > 0 && chars[start - 1].is_alphanumeric() {
            break;
        }
        out.insert(0, (chars[start..end].iter().collect(), gap));
        if start > 0 && chars[start - 1] == ' ' {
            end = start - 1;
            gap = 1;
        } else {
            break;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn find(s: &str) -> Option<Found> {
        WordTracker::find(s, |p| p == "thank you")
    }

    #[test]
    fn last_word() {
        let f = find("I like cats").unwrap();
        assert_eq!(f.phrase, "cats");
        assert_eq!((f.start_back, f.len), (4, 4));
    }

    #[test]
    fn after_a_space() {
        let f = find("I like cats ").unwrap();
        assert_eq!(f.phrase, "cats");
        assert_eq!((f.start_back, f.len), (5, 4));
    }

    #[test]
    fn two_word_phrase() {
        let f = find("well thank you").unwrap();
        assert_eq!(f.phrase, "thank you");
        assert_eq!((f.start_back, f.len), (9, 9));
    }

    #[test]
    fn nothing_to_find() {
        assert_eq!(find(""), None);
        assert_eq!(find("hello, "), None);
        assert_eq!(find("price 42"), None);
        assert_eq!(find("two  "), None);
    }

    #[test]
    fn japanese_before_word() {
        let f = find("猫 dog").unwrap();
        assert_eq!(f.phrase, "dog");
        assert_eq!((f.start_back, f.len), (3, 3));
    }

    #[test]
    fn apostrophes() {
        let f = find("it's").unwrap();
        assert_eq!(f.phrase, "it's");
        let f = find("'cat'").unwrap();
        assert_eq!(f.phrase, "cat");
        assert_eq!((f.start_back, f.len), (4, 3));
    }
}
