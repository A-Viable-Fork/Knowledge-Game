// Role: how big and how bright each layer of a claim star is drawn: the halo, the core in the
//   state's shape, the held ring and the focus ring.
// Contract: sizes are screen pixels at zoom k; colours are linear RGB before the theme's boost is
//   clamped by the screen. The app draws these marks, and the contrast check measures them.
// Invariant: a mark's colour comes only from the theme and the star's `StarInput`.

use crate::conformance::lin;
use crate::tokens::{StarInput, Theme};
use atlas_core::layout::SZ;
use atlas_core::state::ClaimState;

/// The largest factor support weight can give a star's radius.
pub const WEIGHT_FACTOR_MAX: f32 = 2.6;
/// How much bigger the focused claim's star is drawn.
pub const FOCUS_FACTOR: f32 = 1.5;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Mark {
    /// sprite side in screen pixels
    pub px: f32,
    /// linear RGB, possibly above 1 (the screen clamps it)
    pub rgb: [f32; 3],
    pub alpha: f32,
}

pub fn star_r0(k: f32) -> f32 {
    (SZ[4] * 0.36 * k).clamp(1.6, 16.0)
}

/// Star radius in pixels for a claim with `weight` supports.
pub fn star_r(k: f32, weight: f32, focus: bool) -> f32 {
    star_r0(k) * (0.85 + 0.28 * weight.sqrt()).min(WEIGHT_FACTOR_MAX) * if focus { FOCUS_FACTOR } else { 1.0 }
}

/// How bright a killed claim's halo is drawn, in every view (D5): dimmed, never hidden.
pub const KILLED_HALO_DIM: f32 = 0.4;
/// How bright a killed claim's core is drawn: not dimmed, because the contrast baseline already
/// holds a killed core in the galaxy theme below 3:1 and a dimmer core would fall further. The
/// claim reads as dimmed through its halo; its shape and its text keep full strength.
pub const KILLED_CORE_DIM: f32 = 1.0;

/// The factors a claim state puts on its halo and its core.
pub fn state_dim(s: ClaimState) -> (f32, f32) {
    if s == ClaimState::Killed { (KILLED_HALO_DIM, KILLED_CORE_DIM) } else { (1.0, 1.0) }
}

fn boost(c: [f32; 3], b: f32) -> [f32; 3] {
    c.map(|x| x * b)
}

/// `tw` is the twinkle wave (1 at rest); `shown` false draws the star as inactive.
pub fn halo(t: &Theme, i: StarInput, r: f32, tw: f32, shown: bool) -> Mark {
    let dim = state_dim(i.state).0 * if shown { 1.0 } else { t.marks.inactive_alpha };
    Mark { px: r * 8.0, rgb: boost(lin(t.star(i).color), t.marks.halo_boost), alpha: t.marks.halo_alpha * tw * dim }
}

pub fn core(t: &Theme, i: StarInput, r: f32, tw: f32, shown: bool) -> Mark {
    let dim = state_dim(i.state).1 * if shown { 1.0 } else { t.marks.inactive_alpha };
    Mark { px: r * 2.0, rgb: boost(lin(t.star(i).color), t.marks.core_boost), alpha: tw * dim }
}

/// `pulse` is the held ring's wave (1 at rest).
pub fn held(t: &Theme, r: f32, pulse: f32) -> Mark {
    Mark { px: (r + 5.0) * 2.4, rgb: boost(lin(t.states.held.color), t.marks.held_boost), alpha: pulse }
}

pub fn focus(t: &Theme, r: f32) -> Mark {
    Mark { px: (r + 3.0) * 2.4, rgb: boost(lin(t.focus), t.marks.focus_boost), alpha: 1.0 }
}

/// A wave of depth `amp` at phase `x`: 1 at rest, between 1 - 2 amp and 1.
pub fn wave(amp: f32, x: f32) -> f32 {
    (1.0 - amp) + amp * x.sin()
}
