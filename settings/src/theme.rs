//! Colour themes for the bubble.

/// A bubble's colours, as Windows COLORREF values (0x00BBGGRR).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Palette {
    pub background: u32,
    pub hover: u32,
    pub border: u32,
    pub text: u32,
    pub muted: u32,
    pub label: u32,
    pub suggest: u32,
}

const fn rgb(r: u32, g: u32, b: u32) -> u32 {
    r | (g << 8) | (b << 16)
}

/// The built-in themes, by name. The first is the default.
pub const THEMES: [(&str, Palette); 5] = [
    (
        "Night",
        Palette {
            background: rgb(32, 33, 44),
            hover: rgb(55, 58, 80),
            border: rgb(70, 74, 96),
            text: rgb(255, 255, 255),
            muted: rgb(170, 170, 190),
            label: rgb(120, 200, 255),
            suggest: rgb(160, 224, 136),
        },
    ),
    (
        "Light",
        Palette {
            background: rgb(250, 250, 250),
            hover: rgb(222, 234, 248),
            border: rgb(205, 205, 212),
            text: rgb(25, 25, 30),
            muted: rgb(105, 105, 118),
            label: rgb(0, 95, 184),
            suggest: rgb(16, 124, 16),
        },
    ),
    (
        "Sakura",
        Palette {
            background: rgb(255, 238, 244),
            hover: rgb(250, 212, 226),
            border: rgb(232, 176, 198),
            text: rgb(60, 28, 44),
            muted: rgb(146, 96, 118),
            label: rgb(196, 52, 106),
            suggest: rgb(52, 108, 36),
        },
    ),
    (
        "Matcha",
        Palette {
            background: rgb(38, 50, 36),
            hover: rgb(60, 78, 56),
            border: rgb(84, 104, 78),
            text: rgb(245, 250, 240),
            muted: rgb(178, 194, 168),
            label: rgb(198, 230, 136),
            suggest: rgb(240, 200, 120),
        },
    ),
    (
        "Ocean",
        Palette {
            background: rgb(16, 36, 56),
            hover: rgb(30, 60, 92),
            border: rgb(46, 82, 116),
            text: rgb(240, 248, 255),
            muted: rgb(160, 186, 210),
            label: rgb(110, 200, 255),
            suggest: rgb(130, 230, 180),
        },
    ),
];

#[cfg(test)]
mod tests {
    use super::*;

    /// Text must stay readable on every theme (WCAG contrast of at least 4.5).
    #[test]
    fn text_has_contrast() {
        fn lum(c: u32) -> f64 {
            let ch = |v: u32| {
                let v = v as f64 / 255.0;
                if v <= 0.03928 {
                    v / 12.92
                } else {
                    ((v + 0.055) / 1.055).powf(2.4)
                }
            };
            0.2126 * ch(c & 255) + 0.7152 * ch((c >> 8) & 255) + 0.0722 * ch((c >> 16) & 255)
        }
        fn contrast(a: u32, b: u32) -> f64 {
            let (x, y) = (lum(a), lum(b));
            (x.max(y) + 0.05) / (x.min(y) + 0.05)
        }
        for (name, p) in THEMES {
            for (what, c) in [
                ("text", p.text),
                ("label", p.label),
                ("suggest", p.suggest),
                ("muted", p.muted),
            ] {
                let r = contrast(c, p.background);
                assert!(r >= 4.5, "{name} {what} contrast {r:.2}");
                let r = contrast(c, p.hover);
                assert!(r >= 3.0, "{name} {what} on hover {r:.2}");
            }
        }
    }
}
