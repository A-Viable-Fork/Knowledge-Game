// Role: the semantic zoom rules: which level is readable at a camera zoom, each level's opacity,
//   the quantized raster size for text, and the camera flight curve.
// Contract: pure functions of the zoom `k` (screen pixels per world unit) and level index.
// Invariant: alpha follows smoothstep(8, 14, px_l) * (1 - smoothstep(8, 14, px_{l+1})), with no
//   fade-out at the last level.

use crate::layout::SZ;

pub const FADE_IN: f32 = 8.0;
pub const READABLE: f32 = 14.0;
/// Text is rasterized at the on-screen size rounded to a power of this step.
pub const QUANT_STEP: f32 = 1.25;
pub const K_MIN: f32 = 0.05;
pub const K_MAX: f32 = 420.0;

pub fn smoothstep(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

pub fn px(level: usize, k: f32) -> f32 {
    SZ[level] * k
}

pub fn fade_in(px: f32) -> f32 {
    smoothstep(FADE_IN, READABLE, px)
}

pub fn alpha(level: usize, k: f32) -> f32 {
    let a = fade_in(px(level, k));
    if level < 4 { a * (1.0 - fade_in(px(level + 1, k))) } else { a }
}

/// The thesis waits for the title to settle before it fades in, on top of level 0's fade.
pub fn thesis_fade(k: f32) -> f32 {
    smoothstep(0.3, 0.5, k)
}

/// Deepest level whose text is at least readable size.
pub fn depth(k: f32) -> usize {
    (1..5).filter(|&l| px(l, k) >= READABLE).max().unwrap_or(0)
}

/// Quantize an on-screen font size in pixels to a power of QUANT_STEP.
pub fn quantize(px: f32) -> f32 {
    quantize_with(px, QUANT_STEP)
}

/// Quantize to a power of `step` (the spike compares steps with `--quant-step`).
pub fn quantize_with(px: f32, step: f32) -> f32 {
    let e = (px.max(0.5).ln() / step.ln()).round();
    step.powf(e)
}

/// Zoom at which level `l` text renders at `px` pixels.
pub fn k_for(level: usize, px: f32) -> f32 {
    px / SZ[level]
}

/// Camera flight: cubic ease-in-out in log zoom, with a zoom-out dip proportional to the distance
/// travelled on screen (the mock's curve). Returns (x, y, k) at progress `p` in 0..1.
pub fn flight(from: (f32, f32, f32), to: (f32, f32, f32), p: f32) -> (f32, f32, f32) {
    let p = p.clamp(0.0, 1.0);
    let e = if p < 0.5 { 4.0 * p * p * p } else { 1.0 - (-2.0 * p + 2.0).powi(3) / 2.0 };
    let dist = ((to.0 - from.0).powi(2) + (to.1 - from.1).powi(2)).sqrt() * from.2.min(to.2);
    let dip = (dist / 900.0).min(1.2) * (std::f32::consts::PI * e).sin();
    let x = from.0 + (to.0 - from.0) * e;
    let y = from.1 + (to.1 - from.1) * e;
    let k = (from.2.ln() + (to.2.ln() - from.2.ln()) * e - dip).exp();
    (x, y, k)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn levels_hand_over() {
        // at the zoom where level 2 is just readable, level 1 is fading and level 3 is invisible
        let k = k_for(2, READABLE);
        assert!(alpha(2, k) > 0.99);
        assert!(alpha(3, k) < 0.01);
        assert_eq!(depth(k), 2);
        // the sum of neighbouring alphas never drops to zero across the sweep
        let mut k = k_for(0, READABLE);
        while k < 120.0 {
            let total: f32 = (0..5).map(|l| alpha(l, k)).sum();
            assert!(total > 0.2, "nothing readable at k={k}");
            k *= 1.05;
        }
    }

    #[test]
    fn quantize_steps() {
        assert!((quantize(14.0) - 1.25f32.powi(12)).abs() < 1e-3);
        for px in [8.0f32, 13.0, 21.7, 55.0] {
            let q = quantize(px);
            assert!(q / px < 1.119 && px / q < 1.119, "{px} -> {q}");
        }
    }
}
