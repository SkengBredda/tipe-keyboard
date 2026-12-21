//! What the popup shows for the text before the cursor: the same words, forms and
//! suggestions as the Windows bubble, without anything platform specific.

use std::io::Write;
use std::sync::{Mutex, MutexGuard, OnceLock};

use tipe_core::{context, sentence, Dictionary, Entry, Form, Suggester, WordTracker};
use tipe_settings::{FirstForm, Settings};

/// One line the user can click.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Line {
    /// Shown beside the text: "kana", "kanji", "romaji" or the suggested English word.
    pub label: String,
    /// What a click inserts.
    pub insert: String,
    /// How many characters before the cursor a click replaces (the English word).
    pub replace: usize,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Content {
    pub header: String,
    pub lines: Vec<Line>,
    pub footer: String,
    /// A sentence just ended (or text was selected): the translator may add a
    /// grammatical translation.
    pub sentence: Option<String>,
    /// How many characters before the cursor a click on a sentence line replaces: the
    /// typed sentence, so the English goes away. 0 for selected text, which the app
    /// replaces by itself.
    pub sentence_replace: usize,
}

pub fn dictionary() -> &'static Dictionary {
    static DICT: OnceLock<Dictionary> = OnceLock::new();
    DICT.get_or_init(Dictionary::bundled)
}

struct Learning {
    suggester: Suggester,
    history_version: u32,
}

fn learning(settings: &Settings) -> MutexGuard<'static, Learning> {
    static LEARNING: OnceLock<Mutex<Learning>> = OnceLock::new();
    let m = LEARNING.get_or_init(|| {
        let mut suggester = Suggester::bundled();
        load_history(&mut suggester);
        Mutex::new(Learning {
            suggester,
            history_version: settings.history_version,
        })
    });
    let mut guard = m.lock().unwrap_or_else(|e| e.into_inner());
    if guard.history_version != settings.history_version {
        guard.suggester.forget();
        load_history(&mut guard.suggester);
        guard.history_version = settings.history_version;
    }
    guard
}

fn load_history(s: &mut Suggester) {
    if let Some(text) = tipe_settings::history_path().and_then(|p| std::fs::read_to_string(p).ok())
    {
        s.load_history(&text);
    }
}

pub fn learn(settings: &Settings, prev: &str, word: &str) {
    if !settings.learn {
        return;
    }
    learning(settings).suggester.learn(prev, word);
    let Some(path) = tipe_settings::history_path() else {
        return;
    };
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    if let Ok(mut f) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
    {
        let _ = f.write_all(tipe_core::suggest::history_line(prev, word).as_bytes());
    }
}

pub fn forms_in_order(s: &Settings) -> Vec<Form> {
    let first = match s.first_form {
        FirstForm::Kana => Form::Kana,
        FirstForm::Kanji => Form::Kanji,
        FirstForm::Romaji => Form::Romaji,
    };
    let mut forms = vec![first];
    if s.all_forms {
        forms.extend(Form::ALL.iter().copied().filter(|f| *f != first));
    }
    forms
}

fn label(form: Form) -> &'static str {
    match form {
        Form::Kana => "kana",
        Form::Kanji => "kanji",
        Form::Romaji => "romaji",
    }
}

fn is_plain(meaning: &str, phrase: &str) -> bool {
    meaning.eq_ignore_ascii_case(phrase) || meaning.eq_ignore_ascii_case(&format!("to {phrase}"))
}

fn describe(e: &Entry, phrase: &str) -> String {
    let word = if e.kanji.is_empty() {
        e.kana.to_string()
    } else {
        format!("{} {}", e.kana, e.kanji)
    };
    if is_plain(e.meaning, phrase) {
        word
    } else {
        format!("{word} ({})", e.meaning)
    }
}

/// The word being typed: what the popup shows for it, and what it means for learning.
pub struct Word {
    pub phrase: String,
    pub before: Vec<String>,
    /// True while the word is still being typed (no space after it yet).
    pub typing: bool,
    /// Characters from the start of the phrase to the cursor.
    pub start_back: usize,
}

pub fn find_word(text: &str) -> Option<Word> {
    let dict = dictionary();
    let found = WordTracker::find(text, |p| dict.contains(p))?;
    // Byte index where the phrase starts (the tracker counts UTF-16 units back).
    let units_before = text.encode_utf16().count().saturating_sub(found.start_back);
    let mut byte = text.len();
    let mut units = 0;
    for (i, c) in text.char_indices() {
        if units >= units_before {
            byte = i;
            break;
        }
        units += c.len_utf16();
    }
    Some(Word {
        typing: found.start_back == found.len,
        start_back: text[byte..].chars().count(),
        before: context::sentence_words(text, byte),
        phrase: found.phrase,
    })
}

/// What to show for a word.
pub fn for_word(word: &Word, settings: &Settings) -> Content {
    let dict = dictionary();
    let mut entries = dict.lookup(&word.phrase);
    if settings.context {
        entries = context::rank(&entries, &word.before);
    }
    let mut c = Content {
        header: word.phrase.clone(),
        ..Default::default()
    };
    if let Some(first) = entries.first() {
        if !is_plain(first.meaning, &word.phrase) {
            c.header = format!("{}  ·  {}", word.phrase, first.meaning);
        }
        for form in forms_in_order(settings) {
            let text = first.text(form);
            if c.lines.iter().any(|l| l.insert == text) {
                continue;
            }
            c.lines.push(Line {
                label: label(form).into(),
                insert: text,
                replace: word.start_back,
            });
        }
        let others: Vec<String> = entries
            .iter()
            .skip(1)
            .take(3)
            .map(|e| describe(e, &word.phrase))
            .collect();
        if !others.is_empty() {
            c.footer = format!("Also: {}", others.join(";  "));
        }
    }
    if settings.suggestions {
        let known = |w: &str| dict.contains(w);
        let prev = word.before.last().cloned().unwrap_or_default();
        let words = {
            let l = learning(settings);
            if word.typing && !word.phrase.contains(' ') {
                l.suggester.complete(&word.phrase, &prev, 4, known)
            } else if !word.typing {
                let last = word.phrase.rsplit(' ').next().unwrap_or("");
                l.suggester.next_words(last, 2, known)
            } else {
                Vec::new()
            }
        };
        let first_form = forms_in_order(settings)[0];
        for w in words {
            let mut ranked = dict.lookup(&w);
            if settings.context {
                ranked = context::rank(&ranked, &word.before);
            }
            if let Some(e) = ranked.first() {
                c.lines.push(Line {
                    label: w.clone(),
                    insert: e.text(first_form),
                    replace: if word.typing { word.start_back } else { 0 },
                });
            }
        }
    }
    c
}

/// Word-by-word Japanese for a sentence that just ended.
pub fn for_sentence(text: &str, settings: &Settings) -> Option<Content> {
    if !settings.sentences {
        return None;
    }
    let sentence = sentence::ended_sentence(text)?.to_string();
    let replace = sentence.chars().count();
    glossed(&sentence, settings, "Sentence, word by word", replace)
}

/// Word-by-word Japanese for selected text, before its translation arrives. When no
/// word has its own entry ("Is that so?"), the popup says it is translating, if the
/// translator is installed.
pub fn for_selection(text: &str, settings: &Settings, translator: bool) -> Option<Content> {
    let text = text.trim();
    if text.chars().count() > 300 || !text.chars().any(|c| c.is_ascii_alphabetic()) {
        return None;
    }
    glossed(text, settings, "Selected text, word by word", 0).or_else(|| {
        translator.then(|| Content {
            header: "Translating the selected text...".into(),
            sentence: Some(text.to_string()),
            ..Default::default()
        })
    })
}

fn glossed(sentence: &str, settings: &Settings, header: &str, replace: usize) -> Option<Content> {
    let pieces = sentence::gloss(dictionary(), sentence, settings.context);
    if pieces.is_empty() {
        return None;
    }
    let forms = forms_in_order(settings);
    let lines = forms
        .iter()
        .map(|form| {
            let words: Vec<String> = pieces.iter().map(|p| p.entry.text(*form)).collect();
            let sep = if *form == Form::Romaji { " " } else { "・" };
            Line {
                label: label(*form).into(),
                insert: words.join(sep),
                replace,
            }
        })
        .collect();
    let pairs: Vec<String> = pieces
        .iter()
        .map(|p| format!("{} = {}", p.english, p.entry.text(forms[0])))
        .collect();
    Some(Content {
        header: header.into(),
        lines,
        footer: pairs.join(";  "),
        sentence: Some(sentence.to_string()),
        sentence_replace: replace,
    })
}

/// The translator's reply ("Japanese\nkana\nromaji") as the popup's new content. The
/// word-by-word key stays when the sentence has more than one word.
pub fn for_translation(reply: &str, before: &Content) -> Option<Content> {
    let mut lines: Vec<Line> = Vec::new();
    for (label, part) in ["sentence", "reading", "romaji"]
        .into_iter()
        .zip(reply.lines())
    {
        let part = part.trim();
        if part.is_empty() || lines.iter().any(|l| l.insert == part) {
            continue;
        }
        lines.push(Line {
            label: label.into(),
            insert: part.into(),
            replace: before.sentence_replace,
        });
    }
    if lines.is_empty() {
        return None;
    }
    Some(Content {
        header: "Translation".into(),
        lines,
        footer: Some(before.footer.clone())
            .filter(|f| f.contains(";  "))
            .unwrap_or_default(),
        sentence: None,
        sentence_replace: before.sentence_replace,
    })
}

/// What to show for the text before the cursor, if anything. Also learns finished words:
/// `pending` holds the word being typed and the one before it.
pub fn update(text: &str, settings: &Settings, pending: &mut Option<(String, String)>) -> Content {
    match find_word(text) {
        Some(word) => {
            let last = word.phrase.rsplit(' ').next().unwrap_or("").to_lowercase();
            let parts: Vec<&str> = word.phrase.split(' ').collect();
            let prev = if parts.len() > 1 {
                parts[parts.len() - 2].to_lowercase()
            } else {
                word.before.last().cloned().unwrap_or_default()
            };
            if word.typing {
                *pending = Some((prev, last));
            } else if let Some((p, w)) = pending.take() {
                if w == last {
                    learn(settings, &p, &w);
                }
            }
            for_word(&word, settings)
        }
        None => {
            // A word finished by a full stop rather than a space is learned too.
            if let (Some((p, w)), Some(s)) = (pending.take(), sentence::ended_sentence(text)) {
                let last = s
                    .trim_end_matches(['.', '!', '?'])
                    .rsplit(' ')
                    .next()
                    .unwrap_or("")
                    .to_lowercase();
                if w == last {
                    learn(settings, &p, &w);
                }
            }
            for_sentence(text, settings).unwrap_or_default()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn quiet() -> Settings {
        Settings {
            learn: false,
            ..Settings::default()
        }
    }

    #[test]
    fn a_typed_word_shows_its_forms() {
        let w = find_word("I want to go").unwrap();
        assert_eq!(w.phrase, "go");
        assert!(w.typing);
        assert_eq!(w.start_back, 2);
        let c = for_word(&w, &quiet());
        assert_eq!(c.lines[0].label, "kana");
        assert_eq!(c.lines[0].insert, "いく");
        assert_eq!(c.lines[0].replace, 2);
    }

    #[test]
    fn a_finished_word_replaces_its_space_too() {
        let w = find_word("cat ").unwrap();
        assert!(!w.typing);
        assert_eq!(w.start_back, 4);
    }

    #[test]
    fn an_ended_sentence_is_glossed() {
        let mut pending = None;
        let c = update("I eat cake.", &quiet(), &mut pending);
        assert_eq!(c.sentence.as_deref(), Some("I eat cake."));
        assert!(c.lines[0].insert.contains("ケーキ"), "{:?}", c.lines);
        // A click swaps the whole English sentence for the Japanese.
        assert_eq!(c.lines[0].replace, "I eat cake.".len());
        let t = for_translation("ケーキを食べる。", &c).unwrap();
        assert_eq!(t.lines[0].replace, "I eat cake.".len());
    }

    #[test]
    fn selected_text_is_glossed_for_translation() {
        let c = for_selection(" I like cats ", &quiet(), false).unwrap();
        assert_eq!(c.sentence.as_deref(), Some("I like cats"));
        assert_eq!(c.lines[0].replace, 0);
        assert!(for_selection("ねこ", &quiet(), true).is_none());
        // Only small words: nothing word by word, so it waits for the translator.
        assert!(for_selection("Is that so.", &quiet(), false).is_none());
        let c = for_selection("Is that so.", &quiet(), true).unwrap();
        assert!(c.lines.is_empty());
        assert_eq!(c.sentence.as_deref(), Some("Is that so."));
    }

    #[test]
    fn translations_drop_repeats() {
        let before = Content {
            footer: "I = わたし;  eat = たべる".into(),
            ..Default::default()
        };
        let c = for_translation(
            "ケーキを食べる。\nけーきをたべる。\nkeeki wo taberu.",
            &before,
        )
        .unwrap();
        assert_eq!(c.lines.len(), 3);
        let c = for_translation("はい\nはい\nhai", &before).unwrap();
        assert_eq!(c.lines.len(), 2);
        assert_eq!(c.footer, before.footer);
    }
}
