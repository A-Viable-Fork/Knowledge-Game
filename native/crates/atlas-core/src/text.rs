// Role: measures words with a font's horizontal advances and breaks text into lines in world units,
//   so line breaks and word positions are decided once, outside the renderer.
// Contract: `Measure::new(bytes)` reads advances from a TrueType/OpenType font; `wrap(words, size,
//   max_width)` returns lines of positioned words. Unknown characters measure as the font's
//   .notdef advance.
// Invariant: measurement is a pure function of the font bytes and the input text, so the same text
//   wraps to the same positions on every run.

use std::collections::HashMap;

#[derive(Debug, Clone)]
pub struct Measure {
    /// advance per character in em units (advance / units_per_em)
    adv: HashMap<char, f32>,
    fallback: f32,
    space: f32,
}

impl Measure {
    pub fn new(font: &[u8]) -> Result<Self, String> {
        let face = ttf_parser::Face::parse(font, 0).map_err(|e| format!("font: {e}"))?;
        let upm = face.units_per_em() as f32;
        let fallback = face.glyph_hor_advance(ttf_parser::GlyphId(0)).unwrap_or(0) as f32 / upm;
        let mut adv = HashMap::new();
        // Cache printable Basic Latin and Latin-1; others are looked up through the same path on
        // demand in `char_em` (not cached, so the struct stays immutable and shareable).
        for c in (0x20u32..0x250).filter_map(char::from_u32) {
            if let Some(g) = face.glyph_index(c) {
                adv.insert(c, face.glyph_hor_advance(g).unwrap_or(0) as f32 / upm);
            }
        }
        let space = adv.get(&' ').copied().unwrap_or(0.25);
        Ok(Self { adv, fallback, space })
    }

    fn char_em(&self, c: char) -> f32 {
        match self.adv.get(&c) {
            Some(a) => *a,
            None => match c {
                '\u{2018}' | '\u{2019}' => 0.25,
                '\u{201c}' | '\u{201d}' => 0.4,
                _ => self.fallback,
            },
        }
    }

    pub fn width(&self, s: &str, size: f32) -> f32 {
        s.chars().map(|c| self.char_em(c)).sum::<f32>() * size
    }

    pub fn space(&self, size: f32) -> f32 {
        self.space * size
    }
}

/// A word with the tag of what it belongs to (a claim index, or none for plain prose).
#[derive(Debug, Clone, PartialEq)]
pub struct Word<T: Clone> {
    pub text: String,
    pub tag: T,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Placed<T: Clone> {
    pub text: String,
    pub tag: T,
    pub x: f32,
    pub w: f32,
}

pub fn words<T: Clone>(s: &str, tag: T) -> Vec<Word<T>> {
    s.split_whitespace().map(|w| Word { text: w.to_string(), tag: tag.clone() }).collect()
}

/// Greedy line breaking, matching the mock: a word moves to a new line when it would cross
/// `max_width` and the current line is not empty.
pub fn wrap<T: Clone>(m: &Measure, ws: &[Word<T>], size: f32, max_width: f32) -> Vec<Vec<Placed<T>>> {
    let sp = m.space(size);
    let mut lines = Vec::new();
    let mut line: Vec<Placed<T>> = Vec::new();
    let mut x = 0.0f32;
    for w in ws {
        let wd = m.width(&w.text, size);
        if x + wd > max_width && !line.is_empty() {
            lines.push(std::mem::take(&mut line));
            x = 0.0;
        }
        line.push(Placed { text: w.text.clone(), tag: w.tag.clone(), x, w: wd });
        x += wd + sp;
    }
    if !line.is_empty() {
        lines.push(line);
    }
    lines
}

pub fn line_width<T: Clone>(line: &[Placed<T>]) -> f32 {
    line.last().map(|p| p.x + p.w).unwrap_or(0.0)
}
