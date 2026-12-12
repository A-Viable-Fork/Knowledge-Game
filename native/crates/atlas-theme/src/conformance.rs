// Role: the contrast guard for Atlas themes. Text is measured against the sky composited with the
//   theme's ornament where that text sits (T3), star marks against the same sky, and panel text
//   against the panel fill.
// Contract: luminance and contrast use the formula of api/skin-conformance.js (WCAG 2 relative
//   luminance, sRGB linearised at 0.04045, ratio (L1 + 0.05) / (L2 + 0.05)), so the web app and
//   Atlas judge one theme the same way. Every check returns findings, each one sentence naming
//   what fails, its ratio and where; an empty list passes.
// Invariant: what is measured is what is drawn: the glow sprites, dust fades and mark sizes come
//   from `glow` and `marks`, which the app also draws from.
//
// What T3 models, in draw order: the sky, background stars (worst case at least one of each size
// under every em of text), the core and arm glows at their peak for the zoom, support strands,
// arm dust by the area it covers in each em, and the halos of claim stars at their support weight. The sky behind
// text is the average over a square one em wide, as the eye reads a letter against its
// surround. Text is judged only at zooms where it is fully faded in (its level, and the thesis's
// own fade), since a fading level is a transition, not reading.
// With the support layer on, its strands sit between the glows and the dust. A theme with a land
// section lays the ground under all of these: at a point on land, the land fill with its province's
// tint over it, and the sea elsewhere; without one the ground is the sky, as before. Not modelled: the
// surface support lines (one pixel wide, faded out before text is readable), star cores (layout
// keeps text beside them) and the coast line.
// Large text, at 3:1, is levels 0 and 1 (title, thesis, part titles); the rest needs 4.5:1. Text
// of a claim filtered out by a lens is drawn faint on purpose and is not checked.
// Not modelled either: the camera's tonemapper. With render.tonemapping none, which a light sky
// must use, the screen shows the model's linear blend: a star-chart frame's sky is #f4ecd8 to the
// pixel. Through tony_mc_mapface (galaxy) a lavapipe frame of INV9 at zoom 0.49 shows the glow-lit
// sky 10 to 30% darker than the model reads it (luminance 0.232 against 0.296 at the centre). That
// errs toward failing light text, but the tonemapper also darkens the text itself, which has not
// been measured, so for a tonemapped theme T3 is an estimate, not a bound.

use crate::glow::{self, DUST_PX, GlowKind};
use crate::islands::{self, Islands};
use crate::marks;
use crate::support::{self, Strand};
use crate::tokens::{Colour, Land, StarInput, Theme};
use atlas_core::layout::{GalaxyLayout, Role, Run};
use atlas_core::world::Atlas;
use atlas_core::zoom::{self, K_MAX, K_MIN};

pub const TEXT: f32 = 4.5;
pub const LARGE_TEXT: f32 = 3.0;
pub const MARK: f32 = 3.0;

/// Background stars: how many of each layer, their sizes in pixels, over the field they wrap in.
const SKY_STARS_PER_LAYER: f32 = 380.0;
const SKY_STAR_PX: [f32; 3] = [1.0, 1.4, 2.0];
const SKY_FIELD_PX2: f32 = 3200.0 * 2400.0;

pub fn linearize(c: f32) -> f32 {
    if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
}

/// Linear RGB of a theme colour.
pub fn lin(c: Colour) -> [f32; 3] {
    c.srgb().map(linearize)
}

pub fn luminance(l: [f32; 3]) -> f32 {
    0.2126 * l[0] + 0.7152 * l[1] + 0.0722 * l[2]
}

/// Contrast ratio of two linear colours.
pub fn contrast(a: [f32; 3], b: [f32; 3]) -> f32 {
    let (la, lb) = (luminance(a), luminance(b));
    (la.max(lb) + 0.05) / (la.min(lb) + 0.05)
}

/// Contrast ratio of two sRGB hex colours, as the web app's contrastRatio computes it.
pub fn contrast_hex(a: &str, b: &str) -> Option<f32> {
    let p = |h: &str| -> Option<[f32; 3]> {
        let v = u32::from_str_radix(h.strip_prefix('#')?, 16).ok()?;
        Some([(v >> 16) as u8, (v >> 8) as u8, v as u8].map(|x| linearize(x as f32 / 255.0)))
    };
    Some(contrast(p(a)?, p(b)?))
}

/// `src` drawn at `alpha` over `dst`, in linear light as the screen blends; `src` is clamped first.
pub fn over(dst: [f32; 3], src: [f32; 3], alpha: f32) -> [f32; 3] {
    let a = alpha.clamp(0.0, 1.0);
    [0, 1, 2].map(|i| src[i].clamp(0.0, 1.0) * a + dst[i] * (1.0 - a))
}

#[derive(Debug, Clone, PartialEq)]
pub struct Finding {
    /// stable name of what was measured: theme, galaxy and run or mark, without the numbers
    pub key: String,
    pub ratio: f32,
    pub need: f32,
    pub what: String,
}

/// A galaxy as the checks see it: its layout, what the theme is told about each claim and the
/// claim's support weight (both indexed by claim), and its ornament points.
pub struct Galaxy<'a> {
    /// the document id: findings name it, and an islands theme seeds the galaxy's islands from it
    pub name: &'a str,
    pub layout: &'a GalaxyLayout,
    pub inputs: &'a [StarInput],
    /// support weight per claim, as the star is sized by it
    pub weights: &'a [f32],
    pub ornament: Vec<[f32; 3]>,
    /// support-layer strands that touch this galaxy, in its own coordinates; empty with the layer off
    pub strands: Vec<StrandUnder>,
}

/// A support strand as the contrast check sees it: its curve in galaxy-local coordinates and its
/// width in screen pixels.
#[derive(Debug, Clone, PartialEq)]
pub struct StrandUnder {
    pub points: Vec<(f32, f32)>,
    pub px: f32,
    /// support weights of the two end stars, which set how far the strand stops short of each
    pub ends: (f32, f32),
}

/// The strands of `layer` with an end in galaxy `gi`, moved into that galaxy's coordinates. A
/// bridge that only passes over a third galaxy is not counted there.
pub fn local_strands(a: &Atlas, gi: usize, layer: &[Strand]) -> Vec<StrandUnder> {
    let (cx, cy) = a.galaxies[gi].center;
    layer
        .iter()
        .filter(|s| s.from.galaxy == gi || s.to.galaxy == gi)
        .map(|s| StrandUnder {
            points: s.points.iter().map(|&(x, y)| (x - cx, y - cy)).collect(),
            px: support::strand_px(s.carried),
            ends: (a.support_weight(s.from) as f32, a.support_weight(s.to) as f32),
        })
        .collect()
}

/// Ornament points bucketed on a grid, so a window can count what lies under it.
struct Grid {
    cell: f32,
    cells: std::collections::HashMap<(i32, i32), Vec<[f32; 3]>>,
}

impl Grid {
    fn new(points: &[[f32; 3]], cell: f32) -> Grid {
        let mut cells: std::collections::HashMap<(i32, i32), Vec<[f32; 3]>> = Default::default();
        for p in points {
            cells.entry(((p[0] / cell).floor() as i32, (p[1] / cell).floor() as i32)).or_default().push(*p);
        }
        Grid { cell, cells }
    }
    fn within(&self, x0: f32, y0: f32, x1: f32, y1: f32, mut f: impl FnMut([f32; 3])) {
        let c = self.cell;
        for i in (x0 / c).floor() as i32..=(x1 / c).floor() as i32 {
            for j in (y0 / c).floor() as i32..=(y1 / c).floor() as i32 {
                for p in self.cells.get(&(i, j)).into_iter().flatten() {
                    if p[0] >= x0 && p[0] <= x1 && p[1] >= y0 && p[1] <= y1 {
                        f(*p);
                    }
                }
            }
        }
    }
}

/// The ground an islands theme lays under every other layer: its land section, the galaxy's
/// islands, and the palette index of each province.
struct Ground<'a> {
    land: &'a Land,
    islands: Islands,
    tints: Vec<usize>,
}

/// The ground of galaxy `g` in theme `t`, when the theme has a land section.
fn ground<'a>(t: &'a Theme, g: &Galaxy) -> Option<Ground<'a>> {
    let land = t.land.as_ref()?;
    let islands = islands::islands(g.layout, g.name);
    let tints = islands::province_colours(&islands, land.provinces.len());
    Some(Ground { land, islands, tints })
}

impl Ground<'_> {
    /// The ground's linear colour at (x, y) and what it is: the land fill under its province's tint
    /// on land, the sea elsewhere.
    fn at(&self, x: f32, y: f32) -> ([f32; 3], &'static str) {
        if !self.islands.land_contains(x, y) {
            return (lin(self.land.sea), "the sea");
        }
        let fill = lin(self.land.fill);
        let tints = &self.land.provinces;
        for (pi, p) in self.islands.provinces.iter().enumerate() {
            if self.islands.province_contains(p.part, x, y) {
                if let Some(&tint) = tints.get(self.tints[pi] % tints.len().max(1)) {
                    return (over(fill, lin(tint), self.land.tint_alpha), "the land");
                }
            }
        }
        (fill, "the land")
    }
}

/// The modelled sky at a galaxy-local point, averaged over an em-sized square: what text there is
/// measured against. Public so a render can be checked against the model.
pub fn sky(t: &Theme, g: &Galaxy, x: f32, y: f32, k: f32, em: f32) -> [f32; 3] {
    sky_at(t, g, &Grid::new(&g.ornament, 4.0), ground(t, g).as_ref(), x, y, k, em, None, None).0
}

/// How opaque a run's level and role make it at zoom `k`, as the app fades it.
pub fn shown(run: &Run, k: f32) -> f32 {
    let a = zoom::alpha(run.level as usize, k);
    if run.role == Role::Thesis { a * zoom::thesis_fade(k) } else { a }
}

/// Zooms at which a run is fully faded in, log-spaced, capped where the ornament has long gone.
fn reading_zooms(run: &Run, n: usize) -> Vec<f32> {
    let steps = 2000;
    let ks: Vec<f32> = (0..=steps).map(|i| (K_MIN.ln() + (K_MAX.ln() - K_MIN.ln()) * i as f32 / steps as f32).exp()).collect();
    let full: Vec<f32> = ks.into_iter().filter(|&k| shown(run, k) >= 0.99).collect();
    let (Some(&lo), Some(&hi)) = (full.first(), full.last()) else { return Vec::new() };
    let hi = hi.min(lo * 4.0).max(lo);
    (0..n).map(|i| (lo.ln() + (hi.ln() - lo.ln()) * i as f32 / (n - 1).max(1) as f32).exp()).collect()
}

/// The sky with everything a theme lays under text, at galaxy-local point (x, y), zoom `k`, for
/// text whose em is `em` world units. `skip_halo` leaves one star's halo out (a mark's own).
/// The sky under an em-sized square centred on (x, y), averaged over a 3 by 3 grid of points in it,
/// and the layer that brightens or darkens its centre most.
#[allow(clippy::too_many_arguments)]
fn sky_at(t: &Theme, g: &Galaxy, dust: &Grid, ground: Option<&Ground>, x: f32, y: f32, k: f32, em: f32, focus: Option<usize>, skip_halo: Option<usize>) -> ([f32; 3], &'static str) {
    let mut sum = [0.0f32; 3];
    let mut layer = "the sky";
    for (i, dx) in [-1.0f32, 0.0, 1.0].iter().enumerate() {
        for (j, dy) in [-1.0f32, 0.0, 1.0].iter().enumerate() {
            let (c, l) = sky_point(t, g, dust, ground, x + dx * em / 3.0, y + dy * em / 3.0, k, em, focus, skip_halo);
            if i == 1 && j == 1 {
                layer = l;
            }
            for n in 0..3 {
                sum[n] += c[n] / 9.0;
            }
        }
    }
    (sum, layer)
}

#[allow(clippy::too_many_arguments)]
fn sky_point(t: &Theme, g: &Galaxy, dust: &Grid, ground: Option<&Ground>, x: f32, y: f32, k: f32, em: f32, focus: Option<usize>, skip_halo: Option<usize>) -> ([f32; 3], &'static str) {
    let (mut c, base) = match ground {
        Some(gr) => gr.at(x, y),
        None => (lin(t.sky.background), "the sky"),
    };
    let mut top = (0.0f32, base);
    let mut note = |name: &'static str, before: [f32; 3], after: [f32; 3]| {
        let d = (luminance(after) - luminance(before)).abs();
        if d > top.0 {
            top = (d, name);
        }
    };
    let before = c;
    // background stars: at least one of each size under the em, more where the em is large
    let win_px2 = (em * k).powi(2);
    for s in SKY_STAR_PX {
        let disc = std::f32::consts::PI * (s / 2.0).powi(2);
        let count = (SKY_STARS_PER_LAYER / SKY_FIELD_PX2 * win_px2).max(1.0);
        c = over(c, lin(t.sky.star_field), t.sky.star_alpha[1] * (count * disc / win_px2).min(1.0));
    }
    note("background stars", before, c);
    let before = c;
    // glows at their peak alpha for this zoom
    let gf = glow::glow_fade(k);
    for s in glow::glow_sprites(g.layout) {
        let half = s.diameter / 2.0;
        let a = glow::falloff((x - s.x) / half, (y - s.y) / half);
        if a <= 0.0 {
            continue;
        }
        let (col, base) = match s.kind {
            GlowKind::Core => (t.glow.core, t.glow.core_alpha),
            GlowKind::Arm => (t.glow.arm, t.glow.arm_alpha),
        };
        c = over(c, lin(col), a * base * gf);
    }
    note("the galaxy glow", before, c);
    let before = c;
    // support strands at the top of their flow and their zoom fade: a line w wide crossing a
    // cell em/3 wide covers about w/cell of it
    let cell = em / 3.0;
    let sf = support::strand_fade(k);
    for s in &g.strands {
        let w = s.px / k;
        let line = support::trim(&s.points, support::gap(k, s.ends.0), support::gap(k, s.ends.1));
        if line.len() >= 2 && support::distance(&line, x, y) < (cell + w) / 2.0 {
            c = over(c, lin(t.edges.strand), t.edges.strand_alpha * sf * (w / cell).min(1.0));
        }
    }
    note("support strands", before, c);
    let before = c;
    // arm dust: each point covers a 1.6 px disc; count the share of the em it covers
    let df = glow::dust_fade(k);
    if df > 0.0 {
        let h = em / 2.0;
        let dot = std::f32::consts::PI * (DUST_PX / 2.0 / k).powi(2);
        let mut clear = 1.0f32;
        dust.within(x - h, y - h, x + h, y + h, |p| clear *= 1.0 - (df * t.dust_alpha(p[2]) * dot / (em * em)).min(1.0));
        c = over(c, lin(t.glow.dust), 1.0 - clear);
    }
    note("arm dust", before, c);
    let before = c;
    // halos of claim stars, at each claim's support weight
    for (si, s) in g.layout.stars.iter().enumerate() {
        if Some(si) == skip_halo {
            continue;
        }
        let r = marks::star_r(k, g.weights[s.claim], focus == Some(s.claim));
        let m = marks::halo(t, g.inputs[s.claim], r, 1.0, true);
        let half = m.px / 2.0 / k;
        let a = glow::falloff((x - s.x) / half, (y - s.y) / half);
        if a > 0.0 {
            c = over(c, m.rgb, a * m.alpha);
        }
    }
    note("star halos", before, c);
    (c, top.1)
}

fn role_name(r: Role) -> &'static str {
    match r {
        Role::Title => "title",
        Role::Thesis => "thesis",
        Role::PartTitle => "part title",
        Role::Heading => "heading",
        Role::Summary => "summary",
        Role::Prose => "prose",
        Role::Claim(_) => "claim",
        Role::Meta(_) => "claim id",
    }
}

fn excerpt(s: &str) -> String {
    let t: String = s.chars().take(32).collect();
    if t.len() < s.len() { format!("{t}...") } else { t }
}

/// The colour and opacity a run is drawn in, with `focus` naming the focused claim.
fn run_paint(t: &Theme, g: &Galaxy, run: &Run, focus: bool) -> (Colour, f32) {
    match run.role {
        Role::Title => (t.text.title, 1.0),
        Role::Thesis => (t.text.thesis, 1.0),
        Role::PartTitle | Role::Heading => (t.text.heading, 1.0),
        Role::Summary => (t.text.summary, 1.0),
        Role::Prose => (t.text.prose, t.text_alpha.prose),
        Role::Meta(_) => (t.text.meta, t.text_alpha.meta),
        Role::Claim(ci) => (if focus { t.focus } else { t.star(g.inputs[ci]).color }, 1.0),
    }
}

/// The lowest contrast one run reaches while readable, and the zoom where it does.
pub fn run_contrast(t: &Theme, g: &Galaxy, run: &Run, focus: bool) -> Option<(f32, f32, &'static str)> {
    run_contrast_with(t, g, &Grid::new(&g.ornament, 4.0), ground(t, g).as_ref(), run, focus)
}

fn run_contrast_with(t: &Theme, g: &Galaxy, dust: &Grid, ground: Option<&Ground>, run: &Run, focus: bool) -> Option<(f32, f32, &'static str)> {
    let (paint, alpha) = run_paint(t, g, run, focus);
    let focus_claim = match run.role {
        Role::Claim(ci) | Role::Meta(ci) if focus => Some(ci),
        _ => None,
    };
    let em = run.size;
    let mut worst: Option<(f32, f32, &'static str)> = None;
    for k in reading_zooms(run, 5) {
        let n = ((run.w / em).ceil() as usize).max(1);
        for i in 0..=n {
            let x = run.x + run.w * i as f32 / n as f32;
            for fy in [0.45, 0.95] {
                let y = run.y + em * fy;
                let (bg, layer) = sky_at(t, g, dust, ground, x, y, k, em, focus_claim, None);
                let ink = over(bg, lin(paint), alpha);
                let r = contrast(ink, bg);
                if worst.is_none_or(|w| r < w.0) {
                    worst = Some((r, k, layer));
                }
            }
        }
    }
    worst
}

/// T3 for text: every run, at every zoom where its level is fully shown, against the sky and
/// ornament under it. Claim text is checked in its state colour and again as the focused claim.
pub fn check_text(t: &Theme, g: &Galaxy) -> Vec<Finding> {
    let dust = Grid::new(&g.ornament, 4.0);
    let ground = ground(t, g);
    let mut out = Vec::new();
    for (ri, run) in g.layout.runs.iter().enumerate() {
        let need = if run.level <= 1 { LARGE_TEXT } else { TEXT };
        let variants: &[bool] = if matches!(run.role, Role::Claim(_)) { &[false, true] } else { &[false] };
        for &focus in variants {
            if let Some((r, k, layer)) = run_contrast_with(t, g, &dust, ground.as_ref(), run, focus)
                && r < need
            {
                out.push(Finding {
                    key: format!("{}/{}/run {ri} {}{}", t.name, g.name, role_name(run.role), if focus { " focused" } else { "" }),
                    ratio: r,
                    need,
                    what: format!(
                        "{}{} \"{}\" in {} reaches {r:.2}:1 at zoom {k:.2} in theme {}, below {need}:1, mostly from {layer}",
                        role_name(run.role),
                        if focus { " (focused)" } else { "" },
                        excerpt(&run.text),
                        g.name,
                        t.name
                    ),
                });
            }
        }
    }
    out
}

/// Star marks at least 3:1 against the sky and ornament around them, at the dimmest point of their
/// twinkle, from the zoom where a part's text is readable inward. The star's own halo is left out.
pub fn check_marks(t: &Theme, g: &Galaxy) -> Vec<Finding> {
    let dust = Grid::new(&g.ornament, 4.0);
    let ground = ground(t, g);
    let mut out = Vec::new();
    // from the zoom where a part's own text (level 2) is readable, when its stars are what you look
    // at; from further out a galaxy's stars merge into one light, by design
    let k0 = zoom::k_for(2, zoom::READABLE);
    let ks: Vec<f32> = (0..8).map(|i| (k0.ln() + (60f32.ln() - k0.ln()) * i as f32 / 7.0).exp()).collect();
    let tw_min = marks::wave(t.motion.full.twinkle, -std::f32::consts::FRAC_PI_2);
    for (si, s) in g.layout.stars.iter().enumerate() {
        let i = g.inputs[s.claim];
        let mut worst = (f32::INFINITY, 0.0, "", "");
        for &k in &ks {
            // the surround is judged over a square of reading size, 14 px, around the star
            let (bg, layer) = sky_at(t, g, &dust, ground.as_ref(), s.x, s.y, k, zoom::READABLE / k, None, Some(si));
            let r = marks::star_r(k, g.weights[s.claim], false);
            let core = marks::core(t, i, r, tw_min, true);
            let c = contrast(over(bg, core.rgb, core.alpha), bg);
            if c < worst.0 {
                worst = (c, k, "core", layer);
            }
            if i.held {
                let h = marks::held(t, r, 1.0);
                let c = contrast(over(bg, h.rgb, h.alpha), bg);
                if c < worst.0 {
                    worst = (c, k, "held ring", layer);
                }
            }
        }
        if worst.0 < MARK {
            out.push(Finding {
                key: format!("{}/{}/{} of claim {}", t.name, g.name, worst.2, s.claim),
                ratio: worst.0,
                need: MARK,
                what: format!("the {} of claim {} in {} reaches {:.2}:1 at zoom {:.2} in theme {}, below {MARK}:1, mostly from {}", worst.2, s.claim, g.name, worst.0, worst.1, t.name, worst.3),
            });
        }
    }
    out
}

/// sRGB in 0..1, as egui blends: premultiplied, in gamma space.
fn srgb(c: Colour) -> [f32; 3] {
    c.srgb()
}

fn pre_over(dst: [f32; 3], fill: [u8; 4]) -> [f32; 3] {
    let a = fill[3] as f32 / 255.0;
    [0, 1, 2].map(|i| fill[i] as f32 / 255.0 + dst[i] * (1.0 - a))
}

fn contrast_srgb(a: [f32; 3], b: [f32; 3]) -> f32 {
    contrast(a.map(linearize), b.map(linearize))
}

/// Panels share the skin: every text colour the panels use, on the surface it is drawn on, at
/// 4.5:1; state colours used as marks in the card at 3:1.
pub fn check_panels(t: &Theme) -> Vec<Finding> {
    let sky = srgb(t.sky.background);
    let panel = pre_over(sky, t.panel.fill);
    let chip = pre_over(panel, t.panel.chip);
    let mut pairs: Vec<(String, [f32; 3], [f32; 3], f32)> = vec![
        ("ink on the panel".into(), srgb(t.text.ink), panel, TEXT),
        ("muted text on the panel".into(), srgb(t.text.muted), panel, TEXT),
        ("summary text on the panel".into(), srgb(t.text.summary), panel, TEXT),
        ("the weak-link colour on the panel".into(), srgb(t.edges.weak), panel, TEXT),
        ("the accent as text on the panel".into(), srgb(t.panel.accent), panel, TEXT),
        ("on-accent text on the accent".into(), srgb(t.panel.on_accent), srgb(t.panel.accent), TEXT),
        ("ink on a chip".into(), srgb(t.text.ink), chip, TEXT),
        ("ink on a selection".into(), srgb(t.text.ink), srgb(t.panel.selection), TEXT),
    ];
    for s in crate::tokens::StateName::ALL {
        pairs.push((format!("the {} mark on the panel", s.name()), srgb(t.style(s).color), panel, MARK));
    }
    pairs
        .into_iter()
        .filter_map(|(what, a, b, need)| {
            let r = contrast_srgb(a, b);
            (r < need).then(|| Finding { key: format!("{}/panel/{what}", t.name), ratio: r, need, what: format!("{what} is {r:.2}:1 in theme {}, below {need}:1", t.name) })
        })
        .collect()
}

/// How far apart in CIE L*a*b* (Delta E 1976) every province tint, laid over the land fill, must
/// stay from every state's colour, so a province never reads as a claim state.
pub const TINT_STATE_DELTA_E: f32 = 15.0;

/// CIE L*a*b* of a linear sRGB colour, D65 white.
pub fn lab(l: [f32; 3]) -> [f32; 3] {
    let x = (0.4124564 * l[0] + 0.3575761 * l[1] + 0.1804375 * l[2]) / 0.95047;
    let y = 0.2126729 * l[0] + 0.7151522 * l[1] + 0.0721750 * l[2];
    let z = (0.0193339 * l[0] + 0.1191920 * l[1] + 0.9503041 * l[2]) / 1.08883;
    let d = 6.0f32 / 29.0;
    let f = |t: f32| if t > d * d * d { t.cbrt() } else { t / (3.0 * d * d) + 4.0 / 29.0 };
    [116.0 * f(y) - 16.0, 500.0 * (f(x) - f(y)), 200.0 * (f(y) - f(z))]
}

/// Delta E 1976 between two linear sRGB colours: their distance in CIE L*a*b*.
pub fn delta_e(a: [f32; 3], b: [f32; 3]) -> f32 {
    let (p, q) = (lab(a), lab(b));
    ((p[0] - q[0]).powi(2) + (p[1] - q[1]).powi(2) + (p[2] - q[2]).powi(2)).sqrt()
}

/// Every province tint that, over the land fill, sits within `TINT_STATE_DELTA_E` of a state's
/// colour, one sentence per pair; empty for a theme with no land section.
pub fn tint_state_clashes(t: &Theme) -> Vec<String> {
    let Some(land) = &t.land else { return Vec::new() };
    let mut e = Vec::new();
    for (i, tint) in land.provinces.iter().enumerate() {
        let shown = over(lin(land.fill), lin(*tint), land.tint_alpha);
        for s in crate::tokens::StateName::ALL {
            let d = delta_e(shown, lin(t.style(s).color));
            if d < TINT_STATE_DELTA_E {
                e.push(format!("land.provinces[{i}] over the land fill is {d:.1} from the {} colour, under {TINT_STATE_DELTA_E} (Delta E 1976): a province would read as a {} claim", s.name(), s.name()));
            }
        }
    }
    e
}

/// Whether a theme's sky is light, so the panels take egui's light defaults.
pub fn is_light(t: &Theme) -> bool {
    luminance(lin(t.sky.background)) > 0.18
}
