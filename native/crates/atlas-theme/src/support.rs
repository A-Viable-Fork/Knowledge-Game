// Role: the underground support layer: every rests-on link the loaded kernels declare, as a strand
//   drawn beneath the surface theme, thicker the more claims it carries.
// Contract: a pure function of a finished `&Atlas`, like an ornament, so it cannot move a star; it
//   draws only links the kernels already declare, bridges between galaxies included. The app adds
//   the lens and OS-mode filter, the camera's zoom and the theme's colour.
// Invariant: two builds of the same kernels give the same strands, bit for bit.

use atlas_core::world::{Atlas, ClaimKey};

/// Points along a strand's curve, from the claim that rests to the claim it rests on.
pub const CURVE_POINTS: usize = 17;
/// Thickest strand, in pixels, however much it carries.
pub const STRAND_PX_MAX: f32 = 4.5;

/// One rests-on link: `from` rests on `to`.
#[derive(Debug, Clone, PartialEq)]
pub struct Strand {
    pub from: ClaimKey,
    pub to: ClaimKey,
    /// the two ends lie in different galaxies
    pub bridge: bool,
    /// claims whose support runs through this link: `from` and everything resting on it
    pub carried: usize,
    /// the curve in page coordinates, `CURVE_POINTS` long
    pub points: Vec<(f32, f32)>,
}

/// Width in screen pixels of a strand carrying `carried` claims: one pixel for a single claim,
/// growing with the log of the load, capped.
pub fn strand_px(carried: usize) -> f32 {
    (1.0 + 0.9 * (carried.max(1) as f32).log2()).min(STRAND_PX_MAX)
}

/// How strongly strands show at zoom `k`: whole while galaxies and parts are being read, then
/// down to 15% as text becomes readable, so the web stays faint under paragraphs.
pub fn strand_fade(k: f32) -> f32 {
    1.0 - 0.85 * atlas_core::zoom::smoothstep(2.0, 6.0, k)
}

/// A gentle bend from `p` to `q`, the same curve the surface lines have always used.
pub fn curve(p: (f32, f32), q: (f32, f32)) -> Vec<(f32, f32)> {
    let (ax, ay, bx, by) = (p.0, p.1, q.0, q.1);
    let (mx, my) = ((ax + bx) / 2.0 + (by - ay) * 0.25, (ay + by) / 2.0 - (bx - ax) * 0.25);
    (0..CURVE_POINTS)
        .map(|i| {
            let t = i as f32 / (CURVE_POINTS - 1) as f32;
            let u = 1.0 - t;
            (u * u * ax + 2.0 * u * t * mx + t * t * bx, u * u * ay + 2.0 * u * t * my + t * t * by)
        })
        .collect()
}

/// Every rests-on link between two placed stars, in the atlas's own order (galaxy, claim, then
/// the order the kernel lists what a claim rests on).
pub fn support_layer(a: &Atlas) -> Vec<Strand> {
    let mut out = Vec::new();
    for (gi, per) in a.up.iter().enumerate() {
        for (ci, ups) in per.iter().enumerate() {
            let from = ClaimKey { galaxy: gi, claim: ci };
            let Some(p) = a.star_pos(from) else { continue };
            let carried = 1 + a.support_weight(from);
            for &to in ups {
                let Some(q) = a.star_pos(to) else { continue };
                out.push(Strand { from, to, bridge: from.galaxy != to.galaxy, carried, points: curve(p, q) });
            }
        }
    }
    out
}

/// How far a strand stops short of a star, in world units at zoom `k`: the radius of the star's
/// halo, so strands meet a star at the edge of its glow and never pile up under its label.
pub fn gap(k: f32, weight: f32) -> f32 {
    crate::marks::star_r(k, weight, false) * 4.0 / k
}

/// The polyline with `start` cut from its first end and `end` from its last, by length along it;
/// empty when the two cuts meet.
pub fn trim(points: &[(f32, f32)], start: f32, end: f32) -> Vec<(f32, f32)> {
    let seg = |a: (f32, f32), b: (f32, f32)| ((b.0 - a.0).powi(2) + (b.1 - a.1).powi(2)).sqrt();
    let total: f32 = points.windows(2).map(|w| seg(w[0], w[1])).sum();
    if start + end >= total {
        return Vec::new();
    }
    let at = |d: f32| -> (usize, (f32, f32)) {
        let mut run = 0.0;
        for (i, w) in points.windows(2).enumerate() {
            let l = seg(w[0], w[1]);
            if run + l >= d {
                let t = if l > 0.0 { (d - run) / l } else { 0.0 };
                return (i, (w[0].0 + t * (w[1].0 - w[0].0), w[0].1 + t * (w[1].1 - w[0].1)));
            }
            run += l;
        }
        (points.len() - 2, points[points.len() - 1])
    };
    let (i0, p0) = at(start);
    let (i1, p1) = at(total - end);
    let mut out = vec![p0];
    out.extend_from_slice(&points[i0 + 1..=i1]);
    out.push(p1);
    out
}

/// Distance from (x, y) to the nearest point of a polyline.
pub fn distance(points: &[(f32, f32)], x: f32, y: f32) -> f32 {
    let mut best = f32::INFINITY;
    for w in points.windows(2) {
        let ((ax, ay), (bx, by)) = (w[0], w[1]);
        let (dx, dy) = (bx - ax, by - ay);
        let len2 = dx * dx + dy * dy;
        let t = if len2 > 0.0 { (((x - ax) * dx + (y - ay) * dy) / len2).clamp(0.0, 1.0) } else { 0.0 };
        let (px, py) = (ax + t * dx - x, ay + t * dy - y);
        best = best.min((px * px + py * py).sqrt());
    }
    best
}

/// One drawn piece of a strand over an islands theme: solid as a road where it crosses land, every
/// other piece as a ferry's dashes where it crosses the sea. `dash` is the piece length in page
/// units (the app passes a screen width divided by the zoom). Which ground a piece lies on is read
/// at its midpoint, so a piece never straddles the decision.
pub fn roads_and_ferries(line: &[(f32, f32)], on_land: &dyn Fn(f32, f32) -> bool, dash: f32) -> Vec<[(f32, f32); 2]> {
    let mut out = Vec::new();
    if !(dash.is_finite() && dash > 0.0) {
        return out;
    }
    let mut sea_piece = 0usize;
    for w in line.windows(2) {
        let ((ax, ay), (bx, by)) = (w[0], w[1]);
        let len = ((bx - ax).powi(2) + (by - ay).powi(2)).sqrt();
        if len <= 0.0 {
            continue;
        }
        let n = (len / dash).ceil().max(1.0) as usize;
        for i in 0..n {
            let (t0, t1) = (i as f32 / n as f32, (i + 1) as f32 / n as f32);
            let p = (ax + (bx - ax) * t0, ay + (by - ay) * t0);
            let q = (ax + (bx - ax) * t1, ay + (by - ay) * t1);
            if on_land((p.0 + q.0) / 2.0, (p.1 + q.1) / 2.0) {
                out.push([p, q]);
            } else {
                if sea_piece % 2 == 0 {
                    out.push([p, q]);
                }
                sea_piece += 1;
            }
        }
    }
    out
}
