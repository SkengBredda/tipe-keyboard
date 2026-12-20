//! Kana to Hepburn romaji, for example "たべる" to "taberu" and "コンピューター" to "konpyuutaa".

/// Converts hiragana and katakana to romaji. Other characters are kept as they are.
pub fn to_romaji(kana: &str) -> String {
    let chars: Vec<char> = kana.chars().map(to_hiragana).collect();
    let mut out = String::new();
    let mut i = 0;
    let mut double_next = false;
    while i < chars.len() {
        let c = chars[i];
        if c == 'っ' {
            double_next = true;
            i += 1;
            continue;
        }
        if c == 'ー' {
            if let Some(v) = out.chars().last().filter(|v| "aeiou".contains(*v)) {
                out.push(v);
            }
            i += 1;
            continue;
        }
        if c == 'ん' {
            out.push('n');
            if let Some(&next) = chars.get(i + 1) {
                let r = syllable(next, None).unwrap_or_default();
                if r.starts_with(['a', 'e', 'i', 'o', 'u', 'y']) {
                    out.push('\'');
                }
            }
            i += 1;
            continue;
        }
        // Two-kana syllables such as きゃ (kya) or ティ (ti).
        let (piece, used) = match chars.get(i + 1).and_then(|&n| syllable(c, Some(n))) {
            Some(p) => (p, 2),
            None => match syllable(c, None) {
                Some(p) => (p, 1),
                None => (c.to_string(), 1),
            },
        };
        if double_next {
            if piece.starts_with("ch") {
                out.push('t');
            } else if let Some(first) = piece
                .chars()
                .next()
                .filter(|f| f.is_ascii_alphabetic() && !"aeiou".contains(*f))
            {
                out.push(first);
            }
            double_next = false;
        }
        out.push_str(&piece);
        i += used;
    }
    if double_next {
        out.push('\'');
    }
    out
}

fn to_hiragana(c: char) -> char {
    match c {
        'ァ'..='ヶ' => char::from_u32(c as u32 - 0x60).unwrap_or(c),
        _ => c,
    }
}

/// Romaji for one kana, or for a kana followed by a small kana when `next` is given.
fn syllable(c: char, next: Option<char>) -> Option<String> {
    if let Some(n) = next {
        let small = match n {
            'ゃ' => "a",
            'ゅ' => "u",
            'ょ' => "o",
            'ぁ' => "a",
            'ぃ' => "i",
            'ぅ' => "u",
            'ぇ' => "e",
            'ぉ' => "o",
            _ => return None,
        };
        let yoon = matches!(n, 'ゃ' | 'ゅ' | 'ょ');
        let base = match (c, yoon) {
            ('し', true) => "sh".to_string(),
            ('ち', true) => "ch".to_string(),
            ('じ' | 'ぢ', true) => "j".to_string(),
            (_, true) => {
                let r = syllable(c, None)?;
                if !r.ends_with('i') || r.len() < 2 {
                    return None;
                }
                format!("{}y", &r[..r.len() - 1])
            }
            ('ふ', false) => "f".to_string(),
            ('ゔ', false) => "v".to_string(),
            ('う', false) if matches!(n, 'ぃ' | 'ぇ' | 'ぉ') => "w".to_string(),
            ('て', false) if n == 'ぃ' => "t".to_string(),
            ('で', false) if n == 'ぃ' => "d".to_string(),
            ('と', false) if n == 'ぅ' => "t".to_string(),
            ('ど', false) if n == 'ぅ' => "d".to_string(),
            ('し', false) if n == 'ぇ' => "sh".to_string(),
            ('じ', false) if n == 'ぇ' => "j".to_string(),
            ('ち', false) if n == 'ぇ' => "ch".to_string(),
            _ => return None,
        };
        return Some(format!("{base}{small}"));
    }
    let r = match c {
        'あ' => "a",
        'い' => "i",
        'う' => "u",
        'え' => "e",
        'お' => "o",
        'か' => "ka",
        'き' => "ki",
        'く' => "ku",
        'け' => "ke",
        'こ' => "ko",
        'が' => "ga",
        'ぎ' => "gi",
        'ぐ' => "gu",
        'げ' => "ge",
        'ご' => "go",
        'さ' => "sa",
        'し' => "shi",
        'す' => "su",
        'せ' => "se",
        'そ' => "so",
        'ざ' => "za",
        'じ' => "ji",
        'ず' => "zu",
        'ぜ' => "ze",
        'ぞ' => "zo",
        'た' => "ta",
        'ち' => "chi",
        'つ' => "tsu",
        'て' => "te",
        'と' => "to",
        'だ' => "da",
        'ぢ' => "ji",
        'づ' => "zu",
        'で' => "de",
        'ど' => "do",
        'な' => "na",
        'に' => "ni",
        'ぬ' => "nu",
        'ね' => "ne",
        'の' => "no",
        'は' => "ha",
        'ひ' => "hi",
        'ふ' => "fu",
        'へ' => "he",
        'ほ' => "ho",
        'ば' => "ba",
        'び' => "bi",
        'ぶ' => "bu",
        'べ' => "be",
        'ぼ' => "bo",
        'ぱ' => "pa",
        'ぴ' => "pi",
        'ぷ' => "pu",
        'ぺ' => "pe",
        'ぽ' => "po",
        'ま' => "ma",
        'み' => "mi",
        'む' => "mu",
        'め' => "me",
        'も' => "mo",
        'や' => "ya",
        'ゆ' => "yu",
        'よ' => "yo",
        'ら' => "ra",
        'り' => "ri",
        'る' => "ru",
        'れ' => "re",
        'ろ' => "ro",
        'わ' => "wa",
        'ゐ' => "i",
        'ゑ' => "e",
        'を' => "o",
        'ゔ' => "vu",
        'ぁ' => "a",
        'ぃ' => "i",
        'ぅ' => "u",
        'ぇ' => "e",
        'ぉ' => "o",
        'ゃ' => "ya",
        'ゅ' => "yu",
        'ょ' => "yo",
        'ゎ' => "wa",
        _ => return None,
    };
    Some(r.to_string())
}

#[cfg(test)]
mod tests {
    use super::to_romaji;

    #[test]
    fn basics() {
        assert_eq!(to_romaji("たべる"), "taberu");
        assert_eq!(to_romaji("こんにちは"), "konnichiha");
        assert_eq!(to_romaji("しゃしん"), "shashin");
        assert_eq!(to_romaji("きょう"), "kyou");
        assert_eq!(to_romaji("がっこう"), "gakkou");
        assert_eq!(to_romaji("まっちゃ"), "matcha");
        assert_eq!(to_romaji("ほんや"), "hon'ya");
        assert_eq!(to_romaji("じゃあね"), "jaane");
    }

    #[test]
    fn katakana() {
        assert_eq!(to_romaji("コンピューター"), "konpyuutaa");
        assert_eq!(to_romaji("ゲーム"), "geemu");
        assert_eq!(to_romaji("パーティー"), "paatii");
        assert_eq!(to_romaji("ファイル"), "fairu");
    }
}
