// The underground support layer (P3): it reads a finished atlas and moves nothing (T1), its
// strands are a pure function of the declared rests-on links and their load, it is still under
// reduced motion (T5), and it draws only links the kernels declare, bridges included.
mod common;

use atlas_core::world::Atlas;
use atlas_theme::registry::parse_theme;
use atlas_theme::support::{self, Strand, strand_px, support_layer, trim};
use common::*;
use std::path::Path;

fn fixture(name: &str) -> String {
    std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures").join(name)).unwrap()
}

/// The golden set plus a kernel whose two claims rest on the fixture's, so bridges exist.
fn kernels() -> Vec<String> {
    let mut v = golden_set();
    let bridge = invented("BRIDGE", 2).replace(
        r#""edges":[]"#,
        r#""edges":[{"from":"BRIDGE-C0","to":"LH-NIGHTLY","rel":"rests-on"},{"from":"BRIDGE-C1","to":"BRIDGE-C0","rel":"rests-on"},{"from":"BRIDGE-C1","to":"LH-TIDES","rel":"rests-on"}]"#,
    );
    v.push(bridge);
    v
}

fn build(kernels: &[String]) -> Atlas {
    let f = fonts();
    let mut a = Atlas::default();
    for (i, t) in kernels.iter().enumerate() {
        a.add(&format!("k{i}"), t, &f).unwrap();
    }
    a
}

fn bits(layer: &[Strand]) -> Vec<u32> {
    let mut v = Vec::new();
    for s in layer {
        v.extend([s.from.galaxy as u32, s.from.claim as u32, s.to.galaxy as u32, s.to.claim as u32, s.carried as u32, s.bridge as u32]);
        for p in &s.points {
            v.extend([p.0.to_bits(), p.1.to_bits()]);
        }
    }
    v
}

#[test]
fn the_layer_moves_no_star() {
    let a = build(&kernels());
    let stars = |a: &Atlas| -> Vec<u32> {
        a.galaxies.iter().flat_map(|g| g.layout.stars.iter().flat_map(|s| [s.x.to_bits(), s.y.to_bits()])).chain(a.galaxies.iter().flat_map(|g| [g.center.0.to_bits(), g.center.1.to_bits()])).collect()
    };
    let before = stars(&a);
    let layer = support_layer(&a);
    assert_eq!(stars(&a), before);
    // every strand starts and ends exactly on its stars
    for s in &layer {
        assert_eq!(s.points.len(), support::CURVE_POINTS);
        let (p, q) = (a.star_pos(s.from).unwrap(), a.star_pos(s.to).unwrap());
        assert_eq!((s.points[0].0.to_bits(), s.points[0].1.to_bits()), (p.0.to_bits(), p.1.to_bits()));
        let l = s.points[support::CURVE_POINTS - 1];
        assert_eq!((l.0.to_bits(), l.1.to_bits()), (q.0.to_bits(), q.1.to_bits()));
    }
}

#[test]
fn two_builds_give_the_same_strands() {
    let k = kernels();
    assert_eq!(bits(&support_layer(&build(&k))), bits(&support_layer(&build(&k))));
}

#[test]
fn only_declared_links_are_drawn_and_bridges_are_kept() {
    let a = build(&kernels());
    let layer = support_layer(&a);
    let declared: usize = a.up.iter().flatten().map(|ups| ups.len()).sum();
    assert_eq!(layer.len(), declared, "one strand per declared rests-on link between placed stars");
    for s in &layer {
        assert!(a.up[s.from.galaxy][s.from.claim].contains(&s.to));
        assert_eq!(s.bridge, s.from.galaxy != s.to.galaxy);
    }
    assert_eq!(layer.iter().filter(|s| s.bridge).count(), 2, "the two links into the lighthouse kernel");
}

#[test]
fn thickness_follows_the_load_carried() {
    let a = build(&kernels());
    for s in support_layer(&a) {
        assert_eq!(s.carried, 1 + a.support_weight(s.from));
    }
    let mut last = 0.0;
    for c in 1..200 {
        let w = strand_px(c);
        assert!(w >= last && w <= support::STRAND_PX_MAX);
        last = w;
    }
    assert_eq!(strand_px(1), 1.0);
    assert_eq!(strand_px(0), 1.0);
}

#[test]
fn strands_stop_short_of_their_stars() {
    let line: Vec<(f32, f32)> = (0..=10).map(|i| (i as f32, 0.0)).collect();
    let t = trim(&line, 2.5, 3.0);
    assert_eq!(t.first().copied(), Some((2.5, 0.0)));
    assert_eq!(t.last().copied(), Some((7.0, 0.0)));
    assert!(trim(&line, 6.0, 5.0).is_empty());
    assert!(support::gap(1.0, 0.0) > 0.0);
}

#[test]
fn the_flow_is_still_under_reduced_motion() {
    for t in atlas_theme::Registry::builtin().themes() {
        assert_eq!(t.ambient(true).flow, 0.0, "{}", t.name);
    }
    let e = parse_theme(&fixture("reduced-motion-flow.json")).unwrap_err();
    assert!(e.iter().any(|m| m.contains("motion.reduced.flow")), "{e:?}");
}
