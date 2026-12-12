// Role: checks the islands geometry: deterministic bit for bit, every star on its own galaxy's land
//   and in its own part's province, and all land inside the galaxy's footprint (T7).
// Contract: `cargo test -p atlas-theme`; positions compared bit for bit, never within a tolerance.
//   Each check is a function that returns its violations, and each is shown a broken fixture it must
//   reject, so a check that sees nothing cannot pass for one that holds.
// Invariant: kernels are the committed invented fixture and invented kernels made here; nothing real.

mod common;
use atlas_core::kernel::parse_kernel;
use atlas_core::layout::{GalaxyLayout, layout_galaxy};
use atlas_theme::islands::{Across, Islands, convex_contains, islands};
use common::*;

fn kernels() -> Vec<String> {
    let mut v = golden_set();
    v.extend((10..=14).map(|n| invented(&format!("INVT{n}"), n)));
    v
}

fn each(mut f: impl FnMut(&str, &GalaxyLayout, &Islands)) {
    let fonts = fonts();
    for t in kernels() {
        let k = parse_kernel(&t).unwrap().kernel;
        let l = layout_galaxy(&k, &fonts);
        let is = islands(&l, &k.document.id);
        f(&k.document.id, &l, &is);
    }
}

fn hash(is: &Islands) -> u64 {
    let mut h = 0xcbf29ce484222325u64;
    for c in &is.cells {
        c.polygon.iter().flatten().for_each(|x| fnv(&mut h, *x));
        c.at.iter().for_each(|x| fnv(&mut h, *x));
    }
    is.sea.iter().flatten().for_each(|x| fnv(&mut h, *x));
    is.coast.iter().flatten().flatten().for_each(|x| fnv(&mut h, *x));
    for p in &is.provinces {
        p.border.iter().flatten().flatten().for_each(|x| fnv(&mut h, *x));
    }
    h
}

/// Stars that lie on no land cell.
fn off_land(l: &GalaxyLayout, is: &Islands) -> Vec<usize> {
    (0..l.stars.len()).filter(|&i| !is.land_contains(l.stars[i].x, l.stars[i].y)).collect()
}

/// Stars that lie outside their own part's province.
fn out_of_province(l: &GalaxyLayout, is: &Islands) -> Vec<usize> {
    (0..l.stars.len()).filter(|&i| !is.province_contains(l.stars[i].part, l.stars[i].x, l.stars[i].y)).collect()
}

/// Land vertices past the footprint.
fn strays(l: &GalaxyLayout, is: &Islands) -> Vec<f32> {
    is.cells
        .iter()
        .flat_map(|c| c.polygon.iter())
        .map(|v| (v[0] * v[0] + v[1] * v[1]).sqrt())
        .filter(|r| *r > l.footprint)
        .collect()
}

fn shift(poly: &mut [[f32; 2]], dx: f32, dy: f32) {
    for v in poly {
        v[0] += dx;
        v[1] += dy;
    }
}

/// Move a star's own cell so that the cell's edge nearest the star passes one unit beyond it.
fn push_cell_past_star(l: &GalaxyLayout, is: &mut Islands, star: usize) {
    let (sx, sy) = (l.stars[star].x, l.stars[star].y);
    let c = &mut is.cells[is.cell_of_star[star]];
    let n = c.polygon.len();
    let (mut best, mut normal) = (f32::INFINITY, [0.0f32, 0.0]);
    for k in 0..n {
        let (a, b) = (c.polygon[k], c.polygon[(k + 1) % n]);
        let (ex, ey) = (b[0] - a[0], b[1] - a[1]);
        let len = (ex * ex + ey * ey).sqrt();
        if len == 0.0 {
            continue;
        }
        let inward = [-ey / len, ex / len]; // counter-clockwise polygon: the interior is on the left
        let d = (sx - a[0]) * inward[0] + (sy - a[1]) * inward[1];
        if d < best {
            best = d;
            normal = inward;
        }
    }
    shift(&mut c.polygon, normal[0] * (best + 1.0), normal[1] * (best + 1.0));
}

#[test]
fn islands_are_deterministic() {
    let fonts = fonts();
    for t in kernels() {
        let k = parse_kernel(&t).unwrap().kernel;
        let a = islands(&layout_galaxy(&k, &fonts), &k.document.id);
        let b = islands(&layout_galaxy(&k, &fonts), &k.document.id);
        let bits = |is: &Islands| {
            let mut v: Vec<u32> = Vec::new();
            for c in &is.cells {
                v.extend(c.polygon.iter().flatten().map(|x| x.to_bits()));
            }
            v.extend(is.sea.iter().flatten().map(|x| x.to_bits()));
            v
        };
        assert_eq!(bits(&a), bits(&b), "{}: two builds differ", k.document.id);
        assert_eq!(a, b, "{}: two builds differ", k.document.id);
    }
}

#[test]
fn the_determinism_check_sees_one_bit() {
    each(|id, _, is| {
        let mut broken = is.clone();
        let v = &mut broken.cells[0].polygon[0][0];
        *v = f32::from_bits(v.to_bits() + 1);
        assert_ne!(hash(is), hash(&broken), "{id}: a one-bit change to one vertex must change the hash");
    });
}

#[test]
fn the_seed_is_the_document_id() {
    let fonts = fonts();
    let k = parse_kernel(FIXTURE).unwrap().kernel;
    let l = layout_galaxy(&k, &fonts);
    let a = islands(&l, &k.document.id);
    let b = islands(&l, "an-invented-other-id");
    assert_ne!(a.sea, b.sea, "the sea points do not depend on the document id");
    assert_eq!(a.cells.len(), b.cells.len(), "the land sites depend on the id; only the sea may");
}

#[test]
fn every_star_is_on_its_galaxys_land() {
    each(|id, l, is| {
        let bad = off_land(l, is);
        assert!(bad.is_empty(), "{id}: stars {bad:?} lie on no land");
        assert!(!is.coast.is_empty(), "{id}: the land has no coast");
    });
}

#[test]
fn the_land_check_rejects_a_moved_cell() {
    each(|id, l, is| {
        let mut broken = is.clone();
        push_cell_past_star(l, &mut broken, 0);
        assert!(off_land(l, &broken).contains(&0), "{id}: star 0's cell moved one unit past it, and the land check still found the star on land");
    });
}

#[test]
fn every_star_is_in_its_parts_province() {
    each(|id, l, is| {
        let bad = out_of_province(l, is);
        assert!(bad.is_empty(), "{id}: stars {bad:?} lie outside their own part's province");
        assert_eq!(is.provinces.len(), l.parts.len(), "{id}: one province per part");
        for p in &is.provinces {
            assert!(!p.cells.is_empty() && !p.border.is_empty(), "{id}: province {} is empty", p.part);
            assert!(p.cells.iter().all(|&i| is.cells[i].part == p.part), "{id}: province {} holds another part's cell", p.part);
        }
    });
}

#[test]
fn the_province_check_rejects_a_moved_cell_and_a_relabelled_one() {
    each(|id, l, is| {
        let mut moved = is.clone();
        push_cell_past_star(l, &mut moved, 0);
        assert!(out_of_province(l, &moved).contains(&0), "{id}: star 0's cell moved one unit past it, and the province check still found it home");
        if l.parts.len() >= 2 {
            let mut relabelled = is.clone();
            let c = relabelled.cell_of_star[0];
            let from = relabelled.cells[c].part;
            let to = (from + 1) % l.parts.len();
            relabelled.cells[c].part = to;
            relabelled.provinces[from].cells.retain(|&i| i != c);
            relabelled.provinces[to].cells.push(c);
            assert!(out_of_province(l, &relabelled).contains(&0), "{id}: star 0's cell given to part {to}, and the province check did not see it");
        }
    });
}

#[test]
fn land_stays_home() {
    // T7: all land lies inside the galaxy's footprint, like `ornament_stays_home`
    each(|id, l, is| {
        let out = strays(l, is);
        assert!(out.is_empty(), "{id}: land at radius {out:?} lies outside the footprint {}", l.footprint);
    });
}

#[test]
fn the_footprint_check_rejects_a_cell_moved_past_the_rim() {
    each(|id, l, is| {
        let mut broken = is.clone();
        let (ci, vi, r) = broken
            .cells
            .iter()
            .enumerate()
            .flat_map(|(ci, c)| c.polygon.iter().enumerate().map(move |(vi, v)| (ci, vi, (v[0] * v[0] + v[1] * v[1]).sqrt())))
            .max_by(|a, b| a.2.total_cmp(&b.2))
            .unwrap();
        let v = broken.cells[ci].polygon[vi];
        let step = l.footprint - r + 1.0;
        shift(&mut broken.cells[ci].polygon, v[0] / r * step, v[1] / r * step);
        assert!(!strays(l, &broken).is_empty(), "{id}: a cell moved one unit past the rim, and the footprint check saw nothing");
    });
}

#[test]
fn cells_are_convex_and_name_what_lies_across() {
    each(|id, l, is| {
        for (i, c) in is.cells.iter().enumerate() {
            assert!(c.polygon.len() >= 3 && c.polygon.len() == c.across.len(), "{id}: cell {i} is degenerate");
            assert!(convex_contains(&c.polygon, c.at[0], c.at[1]), "{id}: cell {i} does not hold its own site");
            for a in &c.across {
                if let Across::Land(j) = a {
                    assert!(*j < is.cells.len() && *j != i, "{id}: cell {i} names a land neighbour {j} that is not another cell");
                }
            }
        }
        assert_eq!(is.cell_of_star.len(), l.stars.len(), "{id}: every star has a cell");
    });
}

#[test]
fn the_rim_holds_when_land_reaches_it() {
    // the invented layouts keep land well inside the footprint, so tighten one until the coast
    // would cross it: the rim must cut the land, and the land must still stay home
    each(|id, l, _| {
        let mut tight = l.clone();
        let far = l.stars.iter().map(|s| (s.x * s.x + s.y * s.y).sqrt()).fold(0.0f32, f32::max);
        tight.footprint = far + 4.0;
        let is = islands(&tight, id);
        assert!(strays(&tight, &is).is_empty(), "{id}: land crossed a tightened footprint");
        assert!(is.cells.iter().any(|c| c.across.contains(&Across::Rim)), "{id}: no cell met the tightened rim, so it was not tested");
        assert!(off_land(&tight, &is).is_empty(), "{id}: a star inside the tightened rim fell off the land");
    });
}
