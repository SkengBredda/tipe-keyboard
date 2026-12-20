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
    let mut prev_number = false;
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
        // The copulas です and だ read better as their own word ("hitorigurashi desu"),
        // but the past ending だ (飲んだ) belongs to its verb. IPADIC's conjugation type
        // tells them apart.
        let conj = details.get(4).map(String::as_str).unwrap_or("");
        let copula = pos == "助動詞" && matches!(conj, "特殊・ダ" | "特殊・デス");
        let number = pos == "名詞" && sub == "数";
        let joins = (pos == "助動詞" && !copula)
            || (number && prev_number)
            || (pos == "助詞" && sub == "接続助詞")
            || sub == "接尾"
            || pos == "記号"
            || surface.chars().all(|c| c.is_ascii_punctuation());
        match groups.last_mut() {
            Some(last) if joins => last.push_str(&spoken),
            _ => groups.push(spoken),
        }
        prev_number = number;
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

#[cfg(test)]
mod tests {
    use super::read;

    #[test]
    fn readings() {
        let cases = [
            ("ケーキが食べたい。", "keeki ga tabetai."),
            (
                "母は昨日私を駅と図書館に連れて行った",
                "haha wa kinou watashi o eki to toshokan ni tsurete itta",
            ),
            ("銀行はどこにありますか?", "ginkou wa doko ni arimasu ka?"),
            ("こんにちは。", "konnichiwa."),
            ("一人暮らしです。", "hitorigurashi desu."),
            ("二人で行く。", "futari de iku."),
            ("十二人が来た。", "juuninin ga kita."),
            ("水を飲んだ。", "mizu o nonda."),
            ("本を読んだ。", "hon o yonda."),
            ("海で泳いだ。", "umi de oyoida."),
            ("私は学生でした。", "watashi wa gakusei deshita."),
            ("静かだ。", "shizuka da."),
        ];
        let mut bad = Vec::new();
        for (ja, want) in cases {
            let got = read(ja).unwrap().1;
            if got != want {
                bad.push(format!("{ja}: got {got:?}, want {want:?}"));
            }
        }
        assert!(bad.is_empty(), "{}", bad.join("\n"));
        assert_eq!(read("二人の友達").unwrap().0, "ふたりのともだち");
        assert_eq!(read("十二人").unwrap().0, "じゅうににん");
    }
}
