// Role: ornament, the deterministic decoration a theme draws around a finished galaxy layout.
// Contract: every ornament is an `OrnamentFn`: it reads the layout and the document id and returns
//   galaxy-local points (x, y, brightness in 0..1). It cannot change the layout.
// Invariant: the same layout and id give the same points, bit for bit.

use atlas_core::layout::{GalaxyLayout, Lcg};
use std::f32::consts::{PI, TAU};

pub type OrnamentFn = fn(&GalaxyLayout, &str) -> Vec<[f32; 3]>;

/// The galaxy theme's arm dust: the generator moved out of atlas-core's layout unchanged
/// (`dust_moved_not_changed` holds it to its old output), with the few points that fell outside
/// the galaxy's footprint left out, so dust never reaches a neighbour (T7).
pub fn arm_dust(layout: &GalaxyLayout, doc_id: &str) -> Vec<[f32; 3]> {
    let mut dust = arm_dust_raw(layout, doc_id);
    dust.retain(|d| (d[0] * d[0] + d[1] * d[1]).sqrt() <= layout.footprint);
    dust
}

/// 300 points scattered along the part arms, seeded by the document id, exactly as atlas-core
/// produced them before the move.
pub fn arm_dust_raw(layout: &GalaxyLayout, doc_id: &str) -> Vec<[f32; 3]> {
    let n = layout.parts.len().max(1);
    let radius = layout.radius;
    let mut rng = Lcg::from_str(doc_id);
    let mut dust = Vec::with_capacity(300);
    for i in 0..300 {
        let arm = i % n;
        let u = rng.next();
        let a = -PI / 2.0 + arm as f32 / n as f32 * TAU + u * 1.6;
        let r = 20.0 + u * radius * 1.35 + rng.next() * 22.0;
        let b = rng.next();
        dust.push([a.cos() * r, a.sin() * r, b]);
    }
    dust
}

/// The ornament a theme names, if the name is known.
pub fn by_name(name: &str) -> Option<OrnamentFn> {
    match name {
        "arm-dust" => Some(arm_dust),
        "none" => Some(|_, _| Vec::new()),
        _ => None,
    }
}
