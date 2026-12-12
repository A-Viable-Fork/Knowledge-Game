// Role: a theme's skin as data: colours for every text role and claim state, a shape per state,
//   the glow and ornament colours, panel colours, motion amplitudes for full and reduced motion,
//   and for a theme drawn as islands, the sea, the land, its coast and its province tints.
// Contract: `Theme` parses from JSON (unknown fields refused) and `Theme::validate` returns every
//   rule it breaks, each as one sentence. A theme that fails validation is never installed.
// Invariant: under reduced motion every ambient amplitude is zero (T5), and the six states have six
//   different shapes (T6), compared as shape ids and never as colours.

use crate::ornament;
use crate::shapes::Shape;
use atlas_core::state::ClaimState;
use serde::{Deserialize, Serialize};

/// A colour as the theme file gives it: "#rrggbb", or sRGB floats [r, g, b] in 0..1 where today's
/// look was written that way. Both are kept as written, so moving a colour into a theme is exact.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(try_from = "RawColour", into = "RawColour")]
pub enum Colour {
    U8([u8; 3]),
    F([f32; 3]),
}

#[derive(Serialize, Deserialize)]
#[serde(untagged)]
enum RawColour {
    Hex(String),
    F([f32; 3]),
}

impl TryFrom<RawColour> for Colour {
    type Error = String;
    fn try_from(r: RawColour) -> Result<Self, String> {
        match r {
            RawColour::Hex(s) => {
                let h = s.strip_prefix('#').filter(|h| h.len() == 6).ok_or_else(|| format!("colour {s} is not #rrggbb"))?;
                let v = u32::from_str_radix(h, 16).map_err(|_| format!("colour {s} is not #rrggbb"))?;
                Ok(Colour::U8([(v >> 16) as u8, (v >> 8) as u8, v as u8]))
            }
            RawColour::F(f) if f.iter().all(|x| x.is_finite() && (0.0..=1.0).contains(x)) => Ok(Colour::F(f)),
            RawColour::F(f) => Err(format!("colour {f:?} has a channel outside 0..1")),
        }
    }
}

impl From<Colour> for RawColour {
    fn from(c: Colour) -> Self {
        match c {
            Colour::U8([r, g, b]) => RawColour::Hex(format!("#{r:02x}{g:02x}{b:02x}")),
            Colour::F(f) => RawColour::F(f),
        }
    }
}

impl Colour {
    /// sRGB channels in 0..1.
    pub fn srgb(self) -> [f32; 3] {
        match self {
            Colour::U8(c) => c.map(|x| x as f32 / 255.0),
            Colour::F(f) => f,
        }
    }
    /// sRGB channels as bytes (floats rounded).
    pub fn u8(self) -> [u8; 3] {
        match self {
            Colour::U8(c) => c,
            Colour::F(f) => f.map(|x| (x * 255.0).round() as u8),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum StateName {
    Read,
    Secondary,
    Conjecture,
    Killed,
    Question,
    Held,
}

impl StateName {
    pub const ALL: [StateName; 6] = [StateName::Read, StateName::Secondary, StateName::Conjecture, StateName::Killed, StateName::Question, StateName::Held];

    pub fn name(self) -> &'static str {
        match self {
            StateName::Read => "read",
            StateName::Secondary => "secondary",
            StateName::Conjecture => "conjecture",
            StateName::Killed => "killed",
            StateName::Question => "question",
            StateName::Held => "held",
        }
    }

    pub fn of(s: ClaimState) -> StateName {
        match s {
            ClaimState::Read => StateName::Read,
            ClaimState::Secondary => StateName::Secondary,
            ClaimState::Conjecture => StateName::Conjecture,
            ClaimState::Killed => StateName::Killed,
            ClaimState::None => StateName::Question,
        }
    }
}

/// What a theme is told about one claim star: its state and whether it is held. Nothing else.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StarInput {
    pub state: ClaimState,
    pub held: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StateStyle {
    pub color: Colour,
    pub shape: Shape,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct States {
    pub read: StateStyle,
    pub secondary: StateStyle,
    pub conjecture: StateStyle,
    pub killed: StateStyle,
    pub question: StateStyle,
    pub held: StateStyle,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Sky {
    pub background: Colour,
    pub star_field: Colour,
    /// alpha of a background star, [dimmest, brightest]
    pub star_alpha: [f32; 2],
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TextColours {
    pub title: Colour,
    pub thesis: Colour,
    pub heading: Colour,
    pub summary: Colour,
    pub prose: Colour,
    pub meta: Colour,
    pub ink: Colour,
    pub muted: Colour,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Glow {
    pub core: Colour,
    pub core_alpha: f32,
    pub arm: Colour,
    pub arm_alpha: f32,
    pub dust: Colour,
    /// alpha of an arm dust point before the zoom fade, [dimmest, brightest]
    pub dust_alpha: [f32; 2],
}

/// How opaque each kind of text is drawn, on top of its level's zoom fade.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TextAlpha {
    pub prose: f32,
    pub meta: f32,
    /// a claim filtered out by a lens or the mode: still drawn, deliberately faint
    pub inactive: f32,
}

/// How a claim star's layers are drawn: the halo's opacity, how far each layer's colour is pushed
/// past its state colour (the screen clamps at white), and the opacity of an inactive star.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Marks {
    pub halo_alpha: f32,
    pub halo_boost: f32,
    pub core_boost: f32,
    pub held_boost: f32,
    pub focus_boost: f32,
    pub inactive_alpha: f32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Edges {
    pub line: Colour,
    pub weak: Colour,
    pub focused: Colour,
    /// the underground support layer's strands, drawn beneath the stars when it is switched on
    pub strand: Colour,
    pub strand_alpha: f32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Panel {
    /// premultiplied RGBA, as egui takes it
    pub fill: [u8; 4],
    pub rule: Colour,
    pub selection: Colour,
    /// premultiplied RGBA
    pub chip: [u8; 4],
    pub accent: Colour,
    pub on_accent: Colour,
}

/// Ambient motion amplitudes: twinkle and pulse are the depth of a star's brightness wave, parallax
/// and zoom_parallax how far the background field follows the camera, drift its sideways speed.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Ambient {
    pub twinkle: f32,
    pub pulse: f32,
    pub parallax: f32,
    pub zoom_parallax: f32,
    pub drift: f32,
    /// depth of the slow brightness wave along the support layer's strands
    pub flow: f32,
}

impl Ambient {
    fn fields(&self) -> [(&'static str, f32); 6] {
        [("twinkle", self.twinkle), ("pulse", self.pulse), ("parallax", self.parallax), ("zoom_parallax", self.zoom_parallax), ("drift", self.drift), ("flow", self.flow)]
    }
}

/// How the starfield camera turns light into pixels. tony_mc_mapface compresses bright values
/// so boosted stars glow without clipping; none writes colours as given. The contrast check (T3)
/// does not model the tonemapper, and the tonemapper darkens a light sky by about a third, so a
/// light sky must use none. bloom is the glow's strength around values above 1; 0 turns it off.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Tonemap {
    TonyMcMapface,
    None,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Render {
    pub tonemapping: Tonemap,
    pub bloom: f32,
}

/// The ground of an islands theme: the sea, the land fill, the coast line and the province tints,
/// each tint laid over the fill at `tint_alpha`. Which tint a province takes is
/// `islands::province_colours`; the geometry is `islands::islands`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Land {
    pub sea: Colour,
    pub fill: Colour,
    pub coast: Colour,
    /// width of the coast line in screen pixels
    pub coast_width: f32,
    /// at least four, so neighbouring provinces can always be told apart
    pub provinces: Vec<Colour>,
    pub tint_alpha: f32,
}

/// The fewest province tints a land section may have.
pub const MIN_PROVINCE_TINTS: usize = 4;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Motion {
    pub full: Ambient,
    pub reduced: Ambient,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Theme {
    pub name: String,
    pub ornament: String,
    pub sky: Sky,
    pub text: TextColours,
    pub text_alpha: TextAlpha,
    pub states: States,
    pub focus: Colour,
    pub glow: Glow,
    pub marks: Marks,
    pub edges: Edges,
    pub panel: Panel,
    pub motion: Motion,
    pub render: Render,
    /// present only in a theme drawn as islands; absent, the galaxy is drawn on the open sky
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub land: Option<Land>,
}

impl Theme {
    pub fn style(&self, s: StateName) -> &StateStyle {
        match s {
            StateName::Read => &self.states.read,
            StateName::Secondary => &self.states.secondary,
            StateName::Conjecture => &self.states.conjecture,
            StateName::Killed => &self.states.killed,
            StateName::Question => &self.states.question,
            StateName::Held => &self.states.held,
        }
    }

    pub fn style_mut(&mut self, s: StateName) -> &mut StateStyle {
        match s {
            StateName::Read => &mut self.states.read,
            StateName::Secondary => &mut self.states.secondary,
            StateName::Conjecture => &mut self.states.conjecture,
            StateName::Killed => &mut self.states.killed,
            StateName::Question => &mut self.states.question,
            StateName::Held => &mut self.states.held,
        }
    }

    /// The style of a star's core. Held is drawn as its own layer, from `states.held`.
    pub fn star(&self, i: StarInput) -> &StateStyle {
        self.style(StateName::of(i.state))
    }

    /// Alpha of an arm dust point of brightness `bright` in 0..1, before the zoom fade.
    pub fn dust_alpha(&self, bright: f32) -> f32 {
        let [lo, hi] = self.glow.dust_alpha;
        lo + (hi - lo) * bright
    }

    /// Alpha of a background star of brightness `bright` in 0..1.
    pub fn sky_star_alpha(&self, bright: f32) -> f32 {
        let [lo, hi] = self.sky.star_alpha;
        lo + (hi - lo) * bright
    }

    pub fn ambient(&self, reduced_motion: bool) -> Ambient {
        if reduced_motion { self.motion.reduced } else { self.motion.full }
    }

    /// Every rule this theme breaks, one sentence each. Empty means it may be installed.
    pub fn validate(&self) -> Result<(), Vec<String>> {
        let mut e = Vec::new();
        if self.name.trim().is_empty() {
            e.push("the theme has no name".to_string());
        }
        if ornament::by_name(&self.ornament).is_none() {
            e.push(format!("ornament {} is not one the starfield knows", self.ornament));
        }
        let unit = [
            ("glow.core_alpha", self.glow.core_alpha),
            ("glow.arm_alpha", self.glow.arm_alpha),
            ("glow.dust_alpha[0]", self.glow.dust_alpha[0]),
            ("glow.dust_alpha[1]", self.glow.dust_alpha[1]),
            ("sky.star_alpha[0]", self.sky.star_alpha[0]),
            ("sky.star_alpha[1]", self.sky.star_alpha[1]),
            ("text_alpha.prose", self.text_alpha.prose),
            ("text_alpha.meta", self.text_alpha.meta),
            ("text_alpha.inactive", self.text_alpha.inactive),
            ("marks.halo_alpha", self.marks.halo_alpha),
            ("marks.inactive_alpha", self.marks.inactive_alpha),
            ("render.bloom", self.render.bloom),
            ("edges.strand_alpha", self.edges.strand_alpha),
        ];
        for (k, v) in unit {
            if !(v.is_finite() && (0.0..=1.0).contains(&v)) {
                e.push(format!("{k} is {v}, outside 0..1"));
            }
        }
        let boosts = [
            ("marks.halo_boost", self.marks.halo_boost),
            ("marks.core_boost", self.marks.core_boost),
            ("marks.held_boost", self.marks.held_boost),
            ("marks.focus_boost", self.marks.focus_boost),
        ];
        for (k, v) in boosts {
            if !(v.is_finite() && (1.0..=4.0).contains(&v)) {
                e.push(format!("{k} is {v}, outside 1..4"));
            }
        }
        for (k, v) in self.motion.full.fields() {
            if !(v.is_finite() && (0.0..=1.0).contains(&v)) && !(k == "drift" && v.is_finite() && (0.0..=4.0).contains(&v)) {
                e.push(format!("motion.full.{k} is {v}, outside its range"));
            }
        }
        if self.render.tonemapping != Tonemap::None && crate::conformance::is_light(self) {
            e.push("render.tonemapping must be none on a light sky: the tonemapper darkens it, and the contrast check does not model that".to_string());
        }
        // T5: reduced motion means no ambient motion at all
        for (k, v) in self.motion.reduced.fields() {
            if v != 0.0 {
                e.push(format!("motion.reduced.{k} is {v}; under reduced motion every ambient amplitude must be 0"));
            }
        }
        if let Err(pairs) = distinct_shapes(self) {
            e.extend(pairs);
        }
        if let Some(land) = &self.land {
            e.extend(land_rules(land));
            e.extend(crate::conformance::tint_state_clashes(self));
        }
        if e.is_empty() { Ok(()) } else { Err(e) }
    }
}

/// What a land section breaks on its own: too few province tints, a tint alpha outside 0..1, a coast
/// with no width. A tint too close to a state's colour is `conformance::tint_state_clashes`.
fn land_rules(l: &Land) -> Vec<String> {
    let mut e = Vec::new();
    if l.provinces.len() < MIN_PROVINCE_TINTS {
        e.push(format!("land.provinces has {} tints; a land section needs at least {MIN_PROVINCE_TINTS}", l.provinces.len()));
    }
    if !(l.tint_alpha.is_finite() && (0.0..=1.0).contains(&l.tint_alpha)) {
        e.push(format!("land.tint_alpha is {}, outside 0..1", l.tint_alpha));
    }
    if !(l.coast_width.is_finite() && l.coast_width > 0.0) {
        e.push(format!("land.coast_width is {}; a coast must be wider than 0", l.coast_width));
    }
    e
}

/// T6: every pair of states that share a shape, named.
pub fn distinct_shapes(t: &Theme) -> Result<(), Vec<String>> {
    let mut e = Vec::new();
    for (i, a) in StateName::ALL.iter().enumerate() {
        for b in &StateName::ALL[i + 1..] {
            let s = t.style(*a).shape;
            if s == t.style(*b).shape {
                e.push(format!("{} and {} would both be drawn as {}", a.name(), b.name(), s.name()));
            }
        }
    }
    if e.is_empty() { Ok(()) } else { Err(e) }
}
