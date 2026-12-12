// Role: checks the galaxy ornament: moved out of atlas-core without changing a point, deterministic,
//   and kept inside its own galaxy's footprint (T7).
// Contract: `cargo test -p atlas-theme`; positions compared bit for bit, never within a tolerance.

mod common;
use atlas_core::kernel::parse_kernel;
use atlas_core::layout::layout_galaxy;
use atlas_theme::ornament::{arm_dust, arm_dust_raw};
use common::*;

/// Recorded on the P1 branch before the move, from `GalaxyLayout::dust` in atlas-core's layout.
const DUST_GOLDEN: (usize, u64) = (3000, 0x793d1e891c98ce49);

#[test]
fn dust_moved_not_changed() {
    let f = fonts();
    let (mut n, mut h) = (0usize, 0xcbf29ce484222325u64);
    for t in golden_set() {
        let k = parse_kernel(&t).unwrap().kernel;
        for d in arm_dust_raw(&layout_galaxy(&k, &f), &k.document.id) {
            n += 1;
            d.iter().for_each(|x| fnv(&mut h, *x));
        }
    }
    assert_eq!((n, h), DUST_GOLDEN, "the arm dust generator no longer gives the output recorded before the move");
}

#[test]
fn the_golden_sees_one_moved_point() {
    let f = fonts();
    let k = parse_kernel(FIXTURE).unwrap().kernel;
    let a = arm_dust_raw(&layout_galaxy(&k, &f), &k.document.id);
    let mut b = a.clone();
    b[150][0] = f32::from_bits(b[150][0].to_bits() + 1);
    let hash = |v: &[[f32; 3]]| {
        let mut h = 0xcbf29ce484222325u64;
        v.iter().flatten().for_each(|x| fnv(&mut h, *x));
        h
    };
    assert_ne!(hash(&a), hash(&b), "a one-bit change to one dust point must change the hash");
}

/// Points outside the layout's footprint.
fn strays(l: &atlas_core::layout::GalaxyLayout, pts: &[[f32; 3]]) -> Vec<f32> {
    pts.iter().map(|d| (d[0] * d[0] + d[1] * d[1]).sqrt()).filter(|r| *r > l.footprint).collect()
}

#[test]
fn ornament_stays_home() {
    // T7: every point lies inside its own galaxy's footprint, so neighbours in different themes
    // never draw over each other (`place` keeps footprints a gap apart).
    let f = fonts();
    let mut kernels = golden_set();
    kernels.extend((10..=14).map(|n| invented(&format!("INVT{n}"), n)));
    for t in kernels {
        let k = parse_kernel(&t).unwrap().kernel;
        let l = layout_galaxy(&k, &f);
        let out = strays(&l, &arm_dust(&l, &k.document.id));
        assert!(out.is_empty(), "{}: dust at {out:?} lies outside the footprint {}", k.document.id, l.footprint);
    }
}

#[test]
fn the_footprint_check_catches_the_old_dust() {
    // the generator as it was before P1 put a few points past the rim; the check must see them
    let f = fonts();
    let n: usize = golden_set()
        .iter()
        .map(|t| {
            let k = parse_kernel(t).unwrap().kernel;
            let l = layout_galaxy(&k, &f);
            strays(&l, &arm_dust_raw(&l, &k.document.id)).len()
        })
        .sum();
    assert!(n > 0, "the footprint check found no stray in the unfiltered dust, so it is not checking");
}

#[test]
fn keeping_dust_home_drops_few_points() {
    let f = fonts();
    let (mut raw, mut kept) = (0usize, 0usize);
    for t in golden_set() {
        let k = parse_kernel(&t).unwrap().kernel;
        let l = layout_galaxy(&k, &f);
        raw += arm_dust_raw(&l, &k.document.id).len();
        kept += arm_dust(&l, &k.document.id).len();
    }
    println!("arm dust kept {kept} of {raw}");
    assert!(kept * 100 >= raw * 98, "keeping dust inside the footprint dropped {} of {raw} points", raw - kept);
}

#[test]
fn ornament_is_deterministic() {
    let f = fonts();
    for t in golden_set() {
        let k = parse_kernel(&t).unwrap().kernel;
        let l = layout_galaxy(&k, &f);
        let bits = |v: Vec<[f32; 3]>| v.iter().flatten().map(|x| x.to_bits()).collect::<Vec<_>>();
        assert_eq!(bits(arm_dust(&l, &k.document.id)), bits(arm_dust(&l, &k.document.id)));
    }
}
