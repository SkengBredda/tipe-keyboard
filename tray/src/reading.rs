//! How to read a translated sentence: its kana and romaji, from a Japanese
//! morphological analyser (Lindera with the IPADIC dictionary, built in).

use std::borrow::Cow;
use std::sync::OnceLock;

use lindera::dictionary::load_dictionary;
use lindera::mode::Mode;
use lindera::segmenter::Segmenter;

fn segmenter() -> Option<&'static Segmenter> {
    static S: OnceLock<Option<Segmenter>> = OnceLock::new();
    S.get_or_init(|| {
        let dict = load_dictionary("embedded://ipadic").ok()?;
        Some(Segmenter::new(Mode::Normal, dict, None))
    })
    .as_ref()
}

fn hiragana(katakana: &str) -> String {
    katakana
        .chars()
        .map(|c| match c {
            '\u{30A1}'..='\u{30F6}' => char::from_u32(c as u32 - 0x60).unwrap_or(c),
            _ => c,
        })
        .collect()
}

fn is_kana_or_symbol(s: &str) -> bool {
    s.chars()
        .all(|c| !matches!(c, '\u{4E00}'..='\u{9FFF}' | '\u{3400}'..='\u{4DBF}' | '々'))
}

fn is_katakana_word(s: &str) -> bool {
    s.chars().all(|c| matches!(c, '\u{30A0}'..='\u{30FF}'))
}

/// The sentence in kana (loanwords stay in katakana), and in romaji with a space between
/// words. Particles read as spoken: は "wa", へ "e".
pub fn read(japanese: &str) -> Option<(String, String)> {
    let seg = segmenter()?;
    let mut tokens = seg.segment(Cow::Borrowed(japanese)).ok()?;
    let mut kana = String::new();
    // Kana of each word, with endings (auxiliaries, て, suffixes) joined to the word before.
    let mut groups: Vec<String> = Vec::new();
    let mut words: Vec<(String, Vec<String>)> = Vec::new();
    for t in tokens.iter_mut() {
        let surface = t.surface.as_ref().to_string();
        let details: Vec<String> = t.details().iter().map(|d| d.to_string()).collect();
        // IPADIC splits 二人 into 二 + 人; keep them together for the reading ふたり.
        // Not after another digit: 十二人 is じゅうににん.
        let after_number =
            words.len() >= 2 && words[words.len() - 2].1.get(1).is_some_and(|d| d == "数");
        if let Some(last) = words.last_mut() {
            if surface == "人" && !after_number && (last.0 == "一" || last.0 == "二") {
                last.0.push('人');
                continue;
            }
        }
        words.push((surface, details));
    }
    for (surface, details) in words {
        let pos = details.first().map(String::as_str).unwrap_or("");
        let sub = details.get(1).map(String::as_str).unwrap_or("");
        // IPADIC: part of speech ..., base form, reading (katakana), pronunciation.
        // Words IPADIC reads in a less usual way.
        let special = match surface.as_str() {
            "一人" => Some("ひとり"),
            "二人" => Some("ふたり"),
            "大人" => Some("おとな"),
            "今日" => Some("きょう"),
            "明日" => Some("あした"),
            "昨日" => Some("きのう"),
            "一日" if pos == "名詞" && sub == "副詞可能" => Some("いちにち"),
            _ => None,
        };
        let reading = if let Some(r) = special {
            r.to_string()
        } else if is_katakana_word(&surface) || is_kana_or_symbol(&surface) {
            surface.clone()
        } else {
            details
                .get(7)
                .filter(|r| !r.is_empty() && r.as_str() != "*")
                .map(|r| hiragana(r))
                .unwrap_or_else(|| surface.clone())
        };
        kana.push_str(&reading);
        let spoken = match (pos, surface.as_str()) {
            ("助詞", "は") => "わ".to_string(),
            ("助詞", "へ") => "え".to_string(),
            // Greetings that end in the old particle は.
            (_, "こんにちは") => "こんにちわ".to_string(),
            (_, "こんばんは") => "こんばんわ".to_string(),
            _ => reading,
        };
        // です and だ read better as their own word ("hitorigurashi desu").
        let copula = matches!(
            surface.as_str(),
            "です" | "でした" | "でしょ" | "だ" | "だっ"
        );
        let joins = (pos == "助動詞" && !copula)
            || (pos == "助詞" && sub == "接続助詞")
            || sub == "接尾"
            || pos == "記号"
            || surface.chars().all(|c| c.is_ascii_punctuation());
        match groups.last_mut() {
            Some(last) if joins => last.push_str(&spoken),
            _ => groups.push(spoken),
        }
    }
    let romaji: Vec<String> = groups
        .iter()
        .map(|g| {
            tipe_core::romaji::to_romaji(g)
                .replace('。', ".")
                .replace('、', ",")
                .replace('？', "?")
                .replace('！', "!")
        })
        .filter(|r| !r.trim().is_empty())
        .collect();
    Some((kana, romaji.join(" ")))
}
