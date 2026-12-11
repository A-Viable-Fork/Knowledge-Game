// Role: computes one galaxy's fixed layout from its kernel (part arms, text runs at the five zoom
//   levels, claim stars, hit areas, arm dust) and places a galaxy centre in free space.
// Contract: `layout_galaxy(kernel, fonts)` is a pure function of the kernel and the font bytes;
//   `place(hint, footprint, placed)` returns a centre whose footprint overlaps no placed one.
// Invariant: galaxy-local positions never depend on any other kernel, and placing a new galaxy
//   reads the existing centres without writing them, so adding a kernel moves no existing node.
//   Coordinates here are page coordinates: x right, y down, in world units.

use crate::kernel::{Kernel, LayoutHint, Unit};
use crate::text::{Measure, Placed, Word, line_width, words, wrap};
use std::collections::{BTreeMap, BTreeSet};
use std::f32::consts::{PI, TAU};

/// World font size per level: 0 galaxy title, 1 part titles, 2 summary, 3 full text, 4 claims.
pub const SZ: [f32; 5] = [40.0, 10.0, 2.6, 0.7, 0.2];
/// Line measure in multiples of the level's font size (the mock's CPL).
pub const CPL: f32 = 34.0;
/// Line height in multiples of the font size.
pub const LH: f32 = 1.4;
pub const THESIS_SCALE: f32 = 0.32;
pub const HEADING_SCALE: f32 = 1.25;
pub const META_SCALE: f32 = 0.62;
/// Default galaxy radius when neither the hint nor the part count asks for more.
pub const MIN_RADIUS: f32 = 150.0;
pub const GAP: f32 = 40.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Face {
    Display,
    Text,
    TextSemi,
}

pub struct Fonts {
    pub display: Measure,
    pub text: Measure,
    pub text_semi: Measure,
}

impl Fonts {
    pub fn get(&self, f: Face) -> &Measure {
        match f {
            Face::Display => &self.display,
            Face::Text => &self.text,
            Face::TextSemi => &self.text_semi,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Role {
    Title,
    Thesis,
    PartTitle,
    Heading,
    Summary,
    Prose,
    /// Text of claim (index into kernel.claims)
    Claim(usize),
    /// The id and glyph label beside a claim at level 4
    Meta(usize),
}

/// One run of uniformly styled text on one line: the unit the renderer draws.
#[derive(Debug, Clone, PartialEq)]
pub struct Run {
    pub level: u8,
    pub part: Option<usize>,
    /// left edge, galaxy-local
    pub x: f32,
    /// top of the line box, galaxy-local
    pub y: f32,
    pub w: f32,
    pub size: f32,
    pub face: Face,
    pub text: String,
    pub role: Role,
}

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Rect {
    pub fn contains(&self, x: f32, y: f32) -> bool {
        x >= self.x && x <= self.x + self.w && y >= self.y && y <= self.y + self.h
    }
    fn union(self, o: Rect) -> Rect {
        if self.w == 0.0 && self.h == 0.0 {
            return o;
        }
        let x0 = self.x.min(o.x);
        let y0 = self.y.min(o.y);
        let x1 = (self.x + self.w).max(o.x + o.w);
        let y1 = (self.y + self.h).max(o.y + o.h);
        Rect { x: x0, y: y0, w: x1 - x0, h: y1 - y0 }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct PartLayout {
    pub angle: f32,
    /// anchor: the top-left of the part title
    pub x: f32,
    pub y: f32,
    /// top of the level 2 to 4 text blocks
    pub top: f32,
    /// extent of what is drawn for this part at each level (index = level; level 0 unused)
    pub extent: [Rect; 5],
}

#[derive(Debug, Clone, PartialEq)]
pub struct Star {
    pub claim: usize,
    pub part: usize,
    pub depth: u8,
    pub x: f32,
    pub y: f32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct GalaxyLayout {
    pub radius: f32,
    pub footprint: f32,
    pub title_extent: Rect,
    pub parts: Vec<PartLayout>,
    pub runs: Vec<Run>,
    pub stars: Vec<Star>,
    /// star index for each claim, if the claim is drawn
    pub star_of: Vec<Option<usize>>,
    /// parent claim at level 4 nesting (consists_of), per claim
    pub nest_parent: Vec<Option<usize>>,
    /// clickable claim text at level 3 and level 4 (galaxy-local rects)
    pub hits: Vec<(u8, Rect, usize)>,
    /// arm dust: galaxy-local x, y, brightness in 0..1
    pub dust: Vec<[f32; 3]>,
}

/// Deterministic generator (Park-Miller, as the mock uses) seeded from the document id.
pub struct Lcg(u64);
impl Lcg {
    pub fn from_str(s: &str) -> Self {
        let mut h: u64 = 0xcbf29ce484222325;
        for b in s.bytes() {
            h ^= b as u64;
            h = h.wrapping_mul(0x100000001b3);
        }
        Lcg(h % 2147483646 + 1)
    }
    pub fn next(&mut self) -> f32 {
        self.0 = self.0 * 16807 % 2147483647;
        self.0 as f32 / 2147483647.0
    }
}

pub fn radius_for(n_parts: usize, hint: Option<LayoutHint>) -> f32 {
    let need = if n_parts >= 2 { 80.0 / (PI / n_parts as f32).sin() } else { MIN_RADIUS };
    let base = need.max(MIN_RADIUS);
    match hint.and_then(|h| h.radius) {
        Some(r) if r.is_finite() && r > 0.0 => r.max(if n_parts >= 2 { need } else { 0.0 }),
        _ => base,
    }
}

fn push_lines(
    runs: &mut Vec<Run>,
    lines: &[Vec<Placed<Option<usize>>>],
    level: u8,
    part: Option<usize>,
    x0: f32,
    y0: f32,
    size: f32,
    face: Face,
    plain: Role,
    center: bool,
) -> Rect {
    let mut ext = Rect::default();
    for (i, line) in lines.iter().enumerate() {
        let y = y0 + i as f32 * size * LH;
        let off = if center { -line_width(line) / 2.0 } else { 0.0 };
        // group consecutive words with the same tag into one run
        let mut j = 0;
        while j < line.len() {
            let tag = line[j].tag;
            let mut k = j;
            while k + 1 < line.len() && line[k + 1].tag == tag {
                k += 1;
            }
            let text = line[j..=k].iter().map(|p| p.text.as_str()).collect::<Vec<_>>().join(" ");
            let x = x0 + off + line[j].x;
            let w = line[k].x + line[k].w - line[j].x;
            let role = match tag {
                Some(c) => Role::Claim(c),
                None => plain,
            };
            runs.push(Run { level, part, x, y, w, size, face, text, role });
            ext = ext.union(Rect { x, y, w, h: size * LH });
            j = k + 1;
        }
    }
    ext
}

pub fn layout_galaxy(k: &Kernel, fonts: &Fonts) -> GalaxyLayout {
    let n = k.parts.len().max(1);
    let radius = radius_for(k.parts.len(), k.document.layout_hint);
    let ids: BTreeMap<&str, usize> = k.claims.iter().enumerate().map(|(i, c)| (c.id.as_str(), i)).collect();
    let mut runs = Vec::new();

    // Level 0: title and thesis, centred on the galaxy.
    let tsize = SZ[0];
    let tl = wrap(&fonts.display, &words(&k.document.title, None::<usize>), tsize, tsize * 11.0);
    let th = tl.len() as f32 * tsize * LH;
    let mut title_extent = push_lines(&mut runs, &tl, 0, None, 0.0, -th / 2.0 - 6.0, tsize, Face::Display, Role::Title, true);
    let ssize = tsize * THESIS_SCALE;
    let sl = wrap(&fonts.text, &words(&k.document.thesis, None::<usize>), ssize, tsize * 11.0);
    let thesis_ext = push_lines(&mut runs, &sl, 0, None, 0.0, th / 2.0 - 2.0, ssize, Face::Text, Role::Thesis, true);
    title_extent = title_extent.union(thesis_ext);

    // Units and nesting: which claims are drawn where.
    let mut unit_of: BTreeSet<usize> = BTreeSet::new();
    let mut first_place: BTreeMap<usize, usize> = BTreeMap::new();
    for (pi, p) in k.parts.iter().enumerate() {
        for u in &p.units {
            if let Unit::Claim(c) = u {
                if let Some(&ci) = ids.get(c.as_str()) {
                    unit_of.insert(ci);
                    first_place.entry(ci).or_insert(pi);
                }
            }
        }
    }
    let mut nest_parent: Vec<Option<usize>> = vec![None; k.claims.len()];
    let mut children: Vec<Vec<usize>> = vec![Vec::new(); k.claims.len()];
    for (ci, c) in k.claims.iter().enumerate() {
        for s in &c.consists_of {
            if let Some(&si) = ids.get(s.as_str()) {
                if nest_parent[si].is_none() && !unit_of.contains(&si) && si != ci {
                    nest_parent[si] = Some(ci);
                    children[ci].push(si);
                }
            }
        }
    }
    let orphans: Vec<usize> = (0..k.claims.len()).filter(|ci| !unit_of.contains(ci) && nest_parent[*ci].is_none()).collect();

    let mut parts = Vec::new();
    let mut stars = Vec::new();
    let mut star_of = vec![None; k.claims.len()];
    let mut hits = Vec::new();
    let mut drawn: BTreeSet<usize> = BTreeSet::new();

    for (pi, p) in k.parts.iter().enumerate() {
        let a = -PI / 2.0 + pi as f32 / n as f32 * TAU;
        let x = a.cos() * radius - 45.0;
        let y = a.sin() * radius - 10.0;
        let top = y + SZ[1] * 1.6;
        let mut extent = [Rect::default(); 5];

        // Level 1: part title.
        let l1 = wrap(&fonts.display, &words(&p.title, None::<usize>), SZ[1], SZ[1] * 14.0);
        extent[1] = push_lines(&mut runs, &l1, 1, Some(pi), x, y, SZ[1], Face::Display, Role::PartTitle, false);

        // Levels 2 to 4: a heading above each block.
        for l in 2..5usize {
            let hs = SZ[l] * HEADING_SCALE;
            let hl = wrap(&fonts.display, &words(&p.title, None::<usize>), hs, SZ[l] * CPL);
            extent[l] = push_lines(&mut runs, &hl, l as u8, Some(pi), x, top - hs * 2.0, hs, Face::Display, Role::Heading, false);
        }

        // Level 2: the summary.
        let l2 = wrap(&fonts.text, &words(&p.summary.text, None::<usize>), SZ[2], SZ[2] * CPL);
        let e2 = push_lines(&mut runs, &l2, 2, Some(pi), x, top, SZ[2], Face::Text, Role::Summary, false);
        extent[2] = extent[2].union(e2);

        // Level 3: the full text, claims tagged so they colour and click.
        let mut ws: Vec<Word<Option<usize>>> = Vec::new();
        for u in &p.units {
            match u {
                Unit::Claim(c) => {
                    if let Some(&ci) = ids.get(c.as_str()) {
                        if first_place.get(&ci) == Some(&pi) && !drawn.contains(&ci) {
                            ws.extend(words(&k.claims[ci].text, Some(ci)));
                        }
                    }
                }
                Unit::Prose(t) => ws.extend(words(t, None)),
            }
        }
        let l3 = wrap(&fonts.text, &ws, SZ[3], SZ[3] * CPL);
        let before = runs.len();
        let e3 = push_lines(&mut runs, &l3, 3, Some(pi), x, top, SZ[3], Face::Text, Role::Prose, false);
        extent[3] = extent[3].union(e3);
        for r in &runs[before..] {
            if let Role::Claim(ci) = r.role {
                hits.push((3u8, Rect { x: r.x, y: r.y, w: r.w, h: r.size * LH }, ci));
            }
        }

        // Level 4: one block per unit, subclaims nested under their claim.
        let mut seq: Vec<(Option<usize>, Option<&str>, u8)> = Vec::new();
        fn push_tree(ci: usize, depth: u8, children: &[Vec<usize>], seq: &mut Vec<(Option<usize>, Option<&str>, u8)>) {
            seq.push((Some(ci), None, depth));
            for &s in &children[ci] {
                push_tree(s, depth + 1, children, seq);
            }
        }
        for u in &p.units {
            match u {
                Unit::Claim(c) => {
                    if let Some(&ci) = ids.get(c.as_str()) {
                        if first_place.get(&ci) == Some(&pi) && !drawn.contains(&ci) {
                            push_tree(ci, 0, &children, &mut seq);
                        }
                    }
                }
                Unit::Prose(t) => seq.push((None, Some(t.as_str()), 0)),
            }
        }
        if pi + 1 == k.parts.len() {
            for &ci in &orphans {
                push_tree(ci, 0, &children, &mut seq);
            }
        }
        let s4 = SZ[4];
        let mut by = top;
        for (claim, prose, depth) in seq {
            let ind = s4 * 2.5 * depth as f32;
            let (text, face) = match claim {
                Some(ci) => (k.claims[ci].text.as_str(), Face::TextSemi),
                None => (prose.unwrap_or(""), Face::Text),
            };
            let lines = wrap(fonts.get(face), &words(text, claim), s4, s4 * CPL * 0.85 - ind);
            let h = lines.len() as f32 * s4 * LH;
            let e4 = push_lines(&mut runs, &lines, 4, Some(pi), x + ind, by, s4, face, Role::Prose, false);
            extent[4] = extent[4].union(e4);
            if let Some(ci) = claim {
                drawn.insert(ci);
                star_of[ci] = Some(stars.len());
                stars.push(Star { claim: ci, part: pi, depth, x: x + ind - s4 * 1.3, y: by + s4 * 0.75 });
                hits.push((4u8, Rect { x: x + ind - s4 * 2.0, y: by, w: s4 * CPL * 0.85 - ind + s4 * 2.0, h }, ci));
                let ms = s4 * META_SCALE;
                let c = &k.claims[ci];
                let meta = format!("{} \u{b7} {}", c.id, c.glyph.name());
                let mw = fonts.text.width(&meta, ms);
                runs.push(Run { level: 4, part: Some(pi), x: x + s4 * CPL * 0.88, y: by + s4 * 0.2, w: mw, size: ms, face: Face::Text, text: meta, role: Role::Meta(ci) });
                extent[4] = extent[4].union(Rect { x: x + s4 * CPL * 0.88, y: by, w: mw, h: ms * LH });
            }
            by += h + s4 * 1.1;
        }
        for u in &p.units {
            if let Unit::Claim(c) = u {
                if let Some(&ci) = ids.get(c.as_str()) {
                    drawn.insert(ci);
                }
            }
        }
        parts.push(PartLayout { angle: a, x, y, top, extent });
    }

    // Footprint: the glow circle, and at least the title's half width.
    let mut footprint = (radius * 1.6).max(title_extent.w / 2.0);
    for p in &parts {
        for e in &p.extent[1..] {
            for (cx, cy) in [(e.x, e.y), (e.x + e.w, e.y + e.h)] {
                footprint = footprint.max((cx * cx + cy * cy).sqrt() * 0.9);
            }
        }
    }

    let mut rng = Lcg::from_str(&k.document.id);
    let mut dust = Vec::with_capacity(300);
    for i in 0..300 {
        let arm = i % n;
        let u = rng.next();
        let a = -PI / 2.0 + arm as f32 / n as f32 * TAU + u * 1.6;
        let r = 20.0 + u * radius * 1.35 + rng.next() * 22.0;
        let b = rng.next();
        dust.push([a.cos() * r, a.sin() * r, b]);
    }

    GalaxyLayout { radius, footprint, title_extent, parts, runs, stars, star_of, nest_parent, hits, dust }
}

/// Choose a galaxy centre: the hint if its footprint is free, else the first free point on a
/// golden-angle spiral around the hint (or the origin). Reads `placed` (x, y, footprint) only.
pub fn place(hint: Option<LayoutHint>, footprint: f32, placed: &[(f32, f32, f32)]) -> (f32, f32) {
    let start = hint.map(|h| (h.x, h.y)).unwrap_or((0.0, 0.0));
    let free = |x: f32, y: f32| {
        placed.iter().all(|&(px, py, pf)| {
            let d = ((x - px).powi(2) + (y - py).powi(2)).sqrt();
            d >= footprint + pf + GAP
        })
    };
    if free(start.0, start.1) {
        return start;
    }
    for t in 1..200_000u32 {
        let r = 120.0 * (t as f32).sqrt();
        let th = t as f32 * 2.399_963;
        let (x, y) = (start.0 + r * th.cos(), start.1 + r * th.sin());
        if free(x, y) {
            return (x, y);
        }
    }
    (start.0, start.1 + 1.0e6)
}
