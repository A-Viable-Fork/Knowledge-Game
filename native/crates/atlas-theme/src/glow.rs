// Role: the soft light a theme lays under a galaxy (one core glow and seven arm glows per part) and
//   the zoom fades of that light and of arm dust, as pure functions of a finished layout.
// Contract: positions are galaxy-local, in the same units as the layout; the app draws exactly
//   these sprites, and the contrast check composites exactly these, so the two cannot drift.
// Invariant: reads the layout only; nothing here moves a star or a run.

use atlas_core::layout::GalaxyLayout;
use atlas_core::zoom::smoothstep;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GlowKind {
    Core,
    Arm,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GlowSprite {
    pub x: f32,
    pub y: f32,
    pub diameter: f32,
    pub kind: GlowKind,
}

/// The core glow, then each part's arm from the centre toward its title, bent a little like a spiral.
pub fn glow_sprites(l: &GalaxyLayout) -> Vec<GlowSprite> {
    let r = l.radius;
    let mut v = vec![GlowSprite { x: 0.0, y: 0.0, diameter: r * 3.2, kind: GlowKind::Core }];
    for p in &l.parts {
        let (tx, ty) = (p.x + 45.0, p.y + 10.0);
        for s in 1..=7 {
            let t = s as f32 / 8.0;
            let bend = 0.35 * (1.0 - t) * t;
            v.push(GlowSprite { x: tx * t - ty * bend, y: ty * t + tx * bend, diameter: r * (0.75 - 0.4 * t), kind: GlowKind::Arm });
        }
    }
    v
}

/// Alpha of the glow texture at (dx, dy) in -1..1 from its centre.
pub fn falloff(dx: f32, dy: f32) -> f32 {
    (1.0 - (dx * dx + dy * dy).sqrt()).max(0.0).powf(2.2)
}

/// Glows fade as you zoom into the text, so they never wash out reading.
pub fn glow_fade(k: f32) -> f32 {
    1.0 - smoothstep(4.0, 30.0, k)
}

/// Arm dust shows only from far away.
pub fn dust_fade(k: f32) -> f32 {
    1.0 - smoothstep(3.0, 8.0, k)
}

/// Screen size in pixels of one arm dust point.
pub const DUST_PX: f32 = 1.6;
