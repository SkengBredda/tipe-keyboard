//! A small reader for SentencePiece unigram models (`.spm` files) and the Viterbi
//! segmentation that turns text into pieces, so no C++ library is needed.

use std::collections::HashMap;
use std::path::Path;

use crate::Error;

pub struct Unigram {
    scores: HashMap<String, f32>,
    max_len: usize,
    unk_score: f32,
}

/// Reads a protobuf varint at `*pos`.
fn varint(buf: &[u8], pos: &mut usize) -> Option<u64> {
    let mut v = 0u64;
    for shift in (0..64).step_by(7) {
        let b = *buf.get(*pos)?;
        *pos += 1;
        v |= ((b & 0x7f) as u64) << shift;
        if b & 0x80 == 0 {
            return Some(v);
        }
    }
    None
}

/// Calls `f(field, wire_type, value bytes or varint)` for each field of a message.
fn fields<'a>(buf: &'a [u8], mut f: impl FnMut(u64, Field<'a>)) -> Option<()> {
    let mut pos = 0;
    while pos < buf.len() {
        let key = varint(buf, &mut pos)?;
        let (field, wire) = (key >> 3, key & 7);
        match wire {
            0 => f(field, Field::Varint(varint(buf, &mut pos)?)),
            1 => {
                let b = buf.get(pos..pos + 8)?;
                pos += 8;
                f(field, Field::Fixed64(b));
            }
            2 => {
                let len = varint(buf, &mut pos)? as usize;
                let b = buf.get(pos..pos + len)?;
                pos += len;
                f(field, Field::Bytes(b));
            }
            5 => {
                let b = buf.get(pos..pos + 4)?;
                pos += 4;
                f(field, Field::Fixed32(b));
            }
            _ => return None,
        }
    }
    Some(())
}

enum Field<'a> {
    Varint(u64),
    #[allow(dead_code)]
    Fixed64(&'a [u8]),
    Bytes(&'a [u8]),
    Fixed32(&'a [u8]),
}

impl Unigram {
    pub fn load(path: &Path) -> Result<Unigram, Error> {
        let buf = std::fs::read(path).map_err(|e| Error(format!("{}: {e}", path.display())))?;
        Self::from_bytes(&buf)
            .ok_or_else(|| Error(format!("{}: not a SentencePiece model", path.display())))
    }

    pub fn from_bytes(buf: &[u8]) -> Option<Unigram> {
        let mut scores = HashMap::new();
        let mut min = 0f32;
        fields(buf, |field, value| {
            // ModelProto.pieces = 1: { piece = 1, score = 2, type = 3 }
            if let (1, Field::Bytes(msg)) = (field, value) {
                let mut piece = None;
                let mut score = 0f32;
                let mut kind = 1u64;
                fields(msg, |f, v| match (f, v) {
                    (1, Field::Bytes(b)) => piece = std::str::from_utf8(b).ok().map(str::to_string),
                    (2, Field::Fixed32(b)) => score = f32::from_le_bytes([b[0], b[1], b[2], b[3]]),
                    (3, Field::Varint(k)) => kind = k,
                    _ => {}
                });
                // Types: 1 normal, 2 unknown, 3 control, 4 user defined, 6 byte.
                if let Some(p) = piece {
                    if kind == 1 || kind == 4 {
                        min = min.min(score);
                        scores.insert(p, if kind == 4 { 0.0 } else { score });
                    }
                }
            }
        })?;
        if scores.is_empty() {
            return None;
        }
        let max_len = scores.keys().map(|p| p.chars().count()).max().unwrap_or(1);
        Some(Unigram {
            scores,
            max_len,
            unk_score: min - 10.0,
        })
    }

    /// Splits text into the most likely pieces. Spaces become "▁" at the start of a piece.
    pub fn encode(&self, text: &str) -> Vec<String> {
        let normal: String = {
            let words: Vec<&str> = text.split_whitespace().collect();
            let mut s = String::new();
            for w in words {
                s.push('\u{2581}');
                s.push_str(w);
            }
            s
        };
        let chars: Vec<char> = normal.chars().collect();
        let n = chars.len();
        // best[i] = (score, start of the last piece) for the first i characters.
        let mut best: Vec<(f32, usize)> = vec![(f32::NEG_INFINITY, 0); n + 1];
        best[0] = (0.0, 0);
        for end in 1..=n {
            for start in end.saturating_sub(self.max_len)..end {
                if best[start].0 == f32::NEG_INFINITY {
                    continue;
                }
                let piece: String = chars[start..end].iter().collect();
                let s = match self.scores.get(&piece) {
                    Some(s) => *s,
                    None if end - start == 1 => self.unk_score,
                    None => continue,
                };
                let total = best[start].0 + s;
                if total > best[end].0 {
                    best[end] = (total, start);
                }
            }
        }
        let mut out = Vec::new();
        let mut end = n;
        while end > 0 {
            let start = best[end].1;
            out.push(chars[start..end].iter().collect());
            end = start;
        }
        out.reverse();
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn model(pieces: &[(&str, f32)]) -> Vec<u8> {
        let mut out = Vec::new();
        for (p, s) in pieces {
            let mut msg = vec![0x0a, p.len() as u8];
            msg.extend_from_slice(p.as_bytes());
            msg.push(0x15);
            msg.extend_from_slice(&s.to_le_bytes());
            msg.extend_from_slice(&[0x18, 1]);
            out.push(0x0a);
            out.push(msg.len() as u8);
            out.extend(msg);
        }
        out
    }

    #[test]
    fn picks_the_best_segmentation() {
        let m = Unigram::from_bytes(&model(&[
            ("\u{2581}hello", -2.0),
            ("\u{2581}he", -3.0),
            ("llo", -3.0),
            ("\u{2581}", -1.0),
            ("w", -4.0),
            ("orld", -4.0),
            ("\u{2581}world", -5.0),
        ]))
        .unwrap();
        assert_eq!(m.encode("hello  world"), ["\u{2581}hello", "\u{2581}world"]);
        // Unknown characters still come out as single pieces.
        assert_eq!(m.encode("hello!"), ["\u{2581}hello", "!"]);
    }
}
