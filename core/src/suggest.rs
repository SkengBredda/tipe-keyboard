//! Word suggestions: finishes the English word being typed, and learns from what the
//! user types (which words they use, and which word tends to follow which).

use std::collections::HashMap;

/// A learned history line: `previous<TAB>word`. Empty previous means "start of sentence".
pub fn history_line(prev: &str, word: &str) -> String {
    format!("{prev}\t{word}\n")
}

pub struct Suggester {
    /// Common English words, alphabetical, with a frequency score (Zipf × 100).
    words: Vec<(&'static str, u16)>,
    /// How often the user typed each word.
    used: HashMap<String, u32>,
    /// How often the user typed `word` right after `prev`.
    pairs: HashMap<(String, String), u32>,
}

impl Suggester {
    /// Parses `data/en-freq.tsv`: `word<TAB>score`.
    pub fn from_tsv(text: &'static str) -> Self {
        let mut words: Vec<(&'static str, u16)> = text
            .lines()
            .filter_map(|l| {
                let (w, f) = l.split_once('\t')?;
                Some((w, f.parse().ok()?))
            })
            .collect();
        words.sort_unstable_by(|a, b| a.0.cmp(b.0));
        Suggester {
            words,
            used: HashMap::new(),
            pairs: HashMap::new(),
        }
    }

    pub fn bundled() -> Self {
        Self::from_tsv(include_str!("../../data/en-freq.tsv"))
    }

    /// Records that the user typed `word` after `prev` (empty when it starts a sentence).
    pub fn learn(&mut self, prev: &str, word: &str) {
        let word = word.to_lowercase();
        if word.len() < 2 || !word.chars().all(|c| c.is_ascii_alphabetic() || c == '\'') {
            return;
        }
        *self.used.entry(word.clone()).or_default() += 1;
        if !prev.is_empty() {
            *self.pairs.entry((prev.to_lowercase(), word)).or_default() += 1;
        }
    }

    /// Loads history lines written by [`history_line`].
    pub fn load_history(&mut self, text: &str) {
        for line in text.lines() {
            if let Some((prev, word)) = line.split_once('\t') {
                self.learn(prev, word);
            }
        }
    }

    pub fn forget(&mut self) {
        self.used.clear();
        self.pairs.clear();
    }

    pub fn learned_words(&self) -> usize {
        self.used.len()
    }

    /// Up to `n` words that start with `prefix` (at least 2 letters), best first.
    /// `prev` is the word before, used to prefer what the user usually types next.
    /// `known` filters to words Tipe can translate.
    pub fn complete(
        &self,
        prefix: &str,
        prev: &str,
        n: usize,
        known: impl Fn(&str) -> bool,
    ) -> Vec<String> {
        let prefix = prefix.to_lowercase();
        if prefix.len() < 2 {
            return Vec::new();
        }
        let prev = prev.to_lowercase();
        let start = self.words.partition_point(|(w, _)| *w < prefix.as_str());
        let mut scored: Vec<(f32, String)> = Vec::new();
        for (w, freq) in self.words[start..]
            .iter()
            .take_while(|(w, _)| w.starts_with(&prefix))
        {
            if w.len() > prefix.len() && known(w) {
                scored.push((self.score(w, *freq, &prev), w.to_string()));
            }
        }
        // Words the user typed that are not in the common list.
        for w in self.used.keys() {
            if w.starts_with(&prefix)
                && w.len() > prefix.len()
                && self
                    .words
                    .binary_search_by(|(x, _)| x.cmp(&w.as_str()))
                    .is_err()
                && known(w)
            {
                scored.push((self.score(w, 250, &prev), w.clone()));
            }
        }
        scored.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap_or(std::cmp::Ordering::Equal));
        // Leave out forms of a word already offered ("helped" after "help"), so
        // different words get the room.
        let mut out: Vec<String> = Vec::new();
        for (_, w) in scored {
            if out.len() == n {
                break;
            }
            if !crate::dict::base_forms(&w)[1..]
                .iter()
                .any(|b| out.contains(b))
            {
                out.push(w);
            }
        }
        out
    }

    /// Up to `n` words the user often types after `prev`, for when a word has just ended.
    pub fn next_words(&self, prev: &str, n: usize, known: impl Fn(&str) -> bool) -> Vec<String> {
        let prev = prev.to_lowercase();
        let mut next: Vec<(&u32, &String)> = self
            .pairs
            .iter()
            .filter(|((p, w), c)| *p == prev && **c >= 2 && known(w))
            .map(|((_, w), c)| (c, w))
            .collect();
        next.sort_by(|a, b| b.0.cmp(a.0).then(a.1.cmp(b.1)));
        next.into_iter().take(n).map(|(_, w)| w.clone()).collect()
    }

    fn score(&self, word: &str, freq: u16, prev: &str) -> f32 {
        let used = *self.used.get(word).unwrap_or(&0) as f32;
        let pair = *self
            .pairs
            .get(&(prev.to_string(), word.to_string()))
            .unwrap_or(&0) as f32;
        freq as f32 / 100.0 + 1.5 * (1.0 + used).ln() + 2.5 * (1.0 + pair).ln()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn completes_common_words() {
        let s = Suggester::bundled();
        let got = s.complete("din", "", 3, |_| true);
        assert_eq!(got[0], "dinner");
        assert!(s.complete("d", "", 3, |_| true).is_empty());
        let hel = s.complete("hel", "", 4, |_| true);
        assert!(hel.contains(&"hello".to_string()), "{hel:?}");
        assert!(!hel.contains(&"helped".to_string()), "{hel:?}");
    }

    #[test]
    fn learning_changes_the_order() {
        let mut s = Suggester::bundled();
        let before = s.complete("ka", "", 1, |_| true);
        for _ in 0..5 {
            s.learn("my", "karate");
        }
        assert_ne!(before[0], "karate");
        assert_eq!(s.complete("ka", "my", 1, |_| true)[0], "karate");
        assert_eq!(s.next_words("my", 3, |_| true), vec!["karate"]);
    }

    #[test]
    fn history_round_trip() {
        let mut s = Suggester::bundled();
        s.load_history(&(history_line("i", "love") + &history_line("i", "love")));
        assert_eq!(s.next_words("I", 1, |_| true), vec!["love"]);
        s.forget();
        assert!(s.next_words("i", 1, |_| true).is_empty());
    }
}
