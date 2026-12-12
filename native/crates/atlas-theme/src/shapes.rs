// Role: the star shapes a theme can give a claim state, as ids and as coverage functions the app
//   rasterizes into textures.
// Contract: `Shape::alpha(dx, dy)` is coverage in 0..1 at a point of the unit square (-1..1 on each
//   axis, y down); it is pure and the same on every platform.
// Invariant: no two shapes have the same coverage; `shapes_differ` checks it on a raster, so a
//   state is never told apart by colour alone (T6).

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Shape {
    Disc,
    HalfDisc,
    Ring,
    Cross,
    OuterRing,
    Diamond,
}

fn smoothstep(e0: f32, e1: f32, x: f32) -> f32 {
    let t = ((x - e0) / (e1 - e0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

impl Shape {
    pub const ALL: [Shape; 6] = [Shape::Disc, Shape::HalfDisc, Shape::Ring, Shape::Cross, Shape::OuterRing, Shape::Diamond];

    pub fn name(self) -> &'static str {
        match self {
            Shape::Disc => "disc",
            Shape::HalfDisc => "half-disc",
            Shape::Ring => "ring",
            Shape::Cross => "cross",
            Shape::OuterRing => "outer-ring",
            Shape::Diamond => "diamond",
        }
    }

    pub fn alpha(self, dx: f32, dy: f32) -> f32 {
        let r = (dx * dx + dy * dy).sqrt();
        let disc = smoothstep(1.0, 0.82, r);
        let ring = smoothstep(0.62, 0.72, r) * smoothstep(1.0, 0.9, r);
        let a = match self {
            // the disc and ring are today's star textures, unchanged
            Shape::Disc => disc,
            Shape::Ring => ring,
            // a ring with its left half filled
            Shape::HalfDisc => ring.max(disc * smoothstep(0.06, -0.06, dx)),
            // two diagonal bars inside the disc
            Shape::Cross => {
                let d = ((dx - dy).abs()).min((dx + dy).abs()) / std::f32::consts::SQRT_2;
                smoothstep(0.22, 0.13, d) * smoothstep(0.98, 0.86, r)
            }
            // a thin ring at the rim, drawn around a star (held)
            Shape::OuterRing => smoothstep(0.80, 0.86, r) * smoothstep(1.0, 0.94, r),
            // an open diamond
            Shape::Diamond => {
                let d = dx.abs() + dy.abs();
                smoothstep(0.62, 0.72, d) * smoothstep(1.0, 0.9, d)
            }
        };
        a.clamp(0.0, 1.0)
    }

    /// Coverage on an `n` by `n` raster, row by row, as the app's textures sample it.
    pub fn raster(self, n: u32) -> Vec<f32> {
        let mut v = Vec::with_capacity((n * n) as usize);
        for y in 0..n {
            for x in 0..n {
                let dx = (x as f32 + 0.5) / n as f32 * 2.0 - 1.0;
                let dy = (y as f32 + 0.5) / n as f32 * 2.0 - 1.0;
                v.push(self.alpha(dx, dy));
            }
        }
        v
    }
}

/// Share of raster cells where two shapes differ by more than half coverage.
pub fn difference(a: Shape, b: Shape, n: u32) -> f32 {
    let (ra, rb) = (a.raster(n), b.raster(n));
    let differ = ra.iter().zip(&rb).filter(|(x, y)| (*x - *y).abs() > 0.5).count();
    differ as f32 / ra.len() as f32
}
