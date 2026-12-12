// Role: checks every installed theme and the cascade that picks one per galaxy. Each check has a
//   broken fixture under tests/fixtures/ that it must reject, so a check that stops checking fails.
// Contract: `cargo test -p atlas-theme`.

mod common;
use atlas_core::kernel::parse_kernel;
use atlas_core::world::Atlas;
use atlas_theme::registry::parse_theme;
use atlas_theme::shapes::difference;
use atlas_theme::{ornament, resolve, Registry, Settings, Shape, StateName};
use common::*;
use std::path::Path;

fn fixture(name: &str) -> String {
    std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures").join(name)).unwrap()
}

#[test]
fn built_in_themes_validate() {
    let r = Registry::builtin();
    assert!(r.names().count() >= 1);
    for t in r.themes() {
        t.validate().unwrap_or_else(|e| panic!("{}: {}", t.name, e.join("; ")));
    }
    assert_eq!(r.default_theme().name, "galaxy");
}

#[test]
fn galaxy_keeps_its_colours() {
    // moved byte for byte from atlas/src/state.rs and ui.rs in P1; in P2 the glow, star halos,
    // thesis and headings were softened or brightened to pass the contrast check (SK-34)
    let t = Registry::builtin().default_theme().clone();
    let hex = |c: atlas_theme::Colour| {
        let [r, g, b] = c.u8();
        (r as u32) << 16 | (g as u32) << 8 | b as u32
    };
    assert_eq!(t.sky.background.srgb(), [0.027, 0.043, 0.110]);
    assert_eq!([hex(t.text.ink), hex(t.text.muted), hex(t.text.heading), hex(t.text.summary), hex(t.text.prose)], [0xeef2ff, 0xa7b0d6, 0xb7d0ff, 0xdfe6ff, 0xc9d0ee]);
    assert_eq!(hex(t.text.thesis), 0xeef2ff);
    assert_eq!(t.marks.halo_alpha, 0.35);
    let s = &t.states;
    assert_eq!([hex(s.read.color), hex(s.secondary.color), hex(s.conjecture.color), hex(s.killed.color), hex(s.held.color)], [0x7ff0e6, 0xf5c76a, 0xb9a3ff, 0xff5d5d, 0xff7aa8]);
    assert_eq!(t.glow.arm.srgb(), [0.5, 0.94, 0.9]);
    assert_eq!(t.glow.dust.srgb(), [0.87, 0.9, 1.0]);
    assert_eq!((t.glow.core_alpha, t.glow.arm_alpha), (0.12, 0.05));
    assert_eq!((t.panel.fill, t.panel.chip, hex(t.panel.rule)), ([14, 21, 46, 238], [20, 28, 60, 230], 0x26305c));
}

// T5 ----------------------------------------------------------------------------------------------

#[test]
fn reduced_motion_is_still() {
    for t in Registry::builtin().themes() {
        let a = t.ambient(true);
        assert_eq!([a.twinkle, a.pulse, a.parallax, a.zoom_parallax, a.drift], [0.0; 5], "{} moves under reduced motion", t.name);
    }
}

#[test]
fn a_theme_that_pulses_under_reduced_motion_is_refused() {
    let e = parse_theme(&fixture("reduced-motion-pulse.json")).unwrap_err();
    assert!(e.iter().any(|m| m.contains("motion.reduced.pulse")), "{e:?}");
}

#[test]
fn a_light_sky_through_the_tonemapper_is_refused() {
    // the tonemapper darkens a cream sky by about a third, which the contrast check does not model
    let e = parse_theme(&fixture("light-sky-tonemapped.json")).unwrap_err();
    assert!(e.iter().any(|m| m.contains("render.tonemapping")), "{e:?}");
}

// T6 ----------------------------------------------------------------------------------------------

#[test]
fn six_states_six_shapes() {
    for t in Registry::builtin().themes() {
        let shapes: std::collections::BTreeSet<Shape> = StateName::ALL.iter().map(|s| t.style(*s).shape).collect();
        assert_eq!(shapes.len(), 6, "{} gives two states one shape", t.name);
    }
}

#[test]
fn a_theme_that_gives_two_states_one_shape_is_refused() {
    let e = parse_theme(&fixture("killed-shaped-like-read.json")).unwrap_err();
    assert!(e.iter().any(|m| m == "read and killed would both be drawn as disc"), "{e:?}");
}

#[test]
fn every_shape_looks_different() {
    // shape ids are compared above; this checks the drawings behind them differ too
    for (i, a) in Shape::ALL.iter().enumerate() {
        for b in &Shape::ALL[i + 1..] {
            let d = difference(*a, *b, 64);
            assert!(d >= 0.04, "{} and {} differ on only {:.1}% of the raster", a.name(), b.name(), d * 100.0);
        }
    }
    assert_eq!(difference(Shape::Ring, Shape::Ring, 64), 0.0);
}

// T2 ----------------------------------------------------------------------------------------------

/// Lines that name the claim's recorded field, which a theme must never read.
fn names_the_field(text: &str) -> Vec<usize> {
    text.lines().enumerate().filter(|(_, l)| l.to_ascii_lowercase().contains("glyph")).map(|(i, _)| i + 1).collect()
}

#[test]
fn themes_see_states_not_the_record() {
    let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut files = 0;
    for e in std::fs::read_dir(&src).unwrap() {
        let p = e.unwrap().path();
        let hits = names_the_field(&std::fs::read_to_string(&p).unwrap());
        assert!(hits.is_empty(), "{} names the recorded field on lines {hits:?}; use ClaimState through StarInput", p.display());
        files += 1;
    }
    assert!(files >= 6, "the seam check read only {files} source files");
}

#[test]
fn the_seam_check_flags_a_theme_that_reads_the_record() {
    assert!(!names_the_field(&fixture("theme-matches-state-field.rs.txt")).is_empty());
}

// T1 ----------------------------------------------------------------------------------------------

fn build(kernels: &[String]) -> Atlas {
    let f = fonts();
    let mut a = Atlas::default();
    for (i, t) in kernels.iter().enumerate() {
        a.add(&format!("k{i}"), t, &f).unwrap();
    }
    a
}

fn snapshot(a: &Atlas) -> Vec<u32> {
    let mut v = Vec::new();
    for g in &a.galaxies {
        v.extend([g.center.0.to_bits(), g.center.1.to_bits(), g.layout.radius.to_bits(), g.layout.footprint.to_bits()]);
        for r in &g.layout.runs {
            v.extend([r.x.to_bits(), r.y.to_bits(), r.w.to_bits(), r.size.to_bits()]);
        }
        for s in &g.layout.stars {
            v.extend([s.x.to_bits(), s.y.to_bits()]);
        }
    }
    v
}

fn two_themes() -> Registry {
    let mut r = Registry::builtin();
    r.add(&fixture("plain-second-theme.json")).unwrap();
    r
}

#[test]
fn placement_is_the_same_in_every_theme() {
    let kernels = golden_set();
    let a = build(&kernels);
    let before = snapshot(&a);
    let reg = two_themes();
    for name in reg.names() {
        let s = Settings { default_theme: Some(name.to_string()), ..Default::default() };
        for g in &a.galaxies {
            let t = resolve(&reg, &s, &g.kernel.document).unwrap();
            let orn = ornament::by_name(&t.ornament).unwrap();
            let _ = orn(&g.layout, &g.kernel.document.id);
        }
        assert_eq!(snapshot(&a), before, "drawing in theme {name} moved a node");
    }
    // and with no theme at all: a fresh build gives the same positions
    assert_eq!(snapshot(&build(&kernels)), before);
}

// The cascade -------------------------------------------------------------------------------------

#[test]
fn the_cascade_goes_default_domain_kernel_shapes() {
    let reg = two_themes();
    let phys = parse_kernel(&invented_with("PHYS", 3, r#","domain":"physics""#)).unwrap().kernel.document;
    let bio = parse_kernel(&invented_with("BIO", 3, r#","domain":"biology""#)).unwrap().kernel.document;
    let mut s = Settings::default();
    assert_eq!(resolve(&reg, &s, &bio).unwrap().name, "galaxy", "built-in default");
    s.default_theme = Some("plain".into());
    assert_eq!(resolve(&reg, &s, &bio).unwrap().name, "plain", "the user's default");
    s.domains.insert("physics".into(), "galaxy".into());
    assert_eq!(resolve(&reg, &s, &phys).unwrap().name, "galaxy", "a domain rule beats the default");
    s.kernels.insert("PHYS".into(), "plain".into());
    assert_eq!(resolve(&reg, &s, &phys).unwrap().name, "plain", "a kernel choice beats the domain");
    s.shapes.insert(StateName::Held, Shape::Ring);
    s.shapes.insert(StateName::Conjecture, Shape::OuterRing);
    s.kernel_shapes.entry("PHYS".into()).or_default().insert(StateName::Held, Shape::Cross);
    s.kernel_shapes.entry("PHYS".into()).or_default().insert(StateName::Killed, Shape::Ring);
    let t = resolve(&reg, &s, &phys).unwrap();
    assert_eq!((t.states.held.shape, t.states.killed.shape, t.states.conjecture.shape), (Shape::Cross, Shape::Ring, Shape::OuterRing), "kernel shapes beat the user's shapes");
}

#[test]
fn shapes_that_merge_two_states_are_refused_with_the_pair_named() {
    let reg = Registry::builtin();
    let doc = parse_kernel(FIXTURE).unwrap().kernel.document;
    let mut s = Settings::default();
    s.shapes.insert(StateName::Secondary, Shape::Disc);
    let e = resolve(&reg, &s, &doc).unwrap_err();
    assert!(e.contains("read and secondary would both be drawn as disc"), "{e}");
}

#[test]
fn a_missing_theme_is_named() {
    let reg = Registry::builtin();
    let doc = parse_kernel(FIXTURE).unwrap().kernel.document;
    let s = Settings { kernels: [(doc.id.clone(), "forest".to_string())].into(), ..Default::default() };
    let e = resolve(&reg, &s, &doc).unwrap_err();
    assert!(e.contains("theme forest") && e.contains(&doc.id), "{e}");
}

#[test]
fn resolution_is_pure_in_any_load_order() {
    let reg = two_themes();
    let kernels = vec![
        invented_with("PHYS", 3, r#","domain":"physics""#),
        invented_with("BIO", 4, r#","domain":"biology""#),
        FIXTURE.to_string(),
        invented("INV5", 5),
    ];
    let s = Settings {
        default_theme: Some("plain".into()),
        domains: [("physics".to_string(), "galaxy".to_string())].into(),
        kernels: [("INV5".to_string(), "galaxy".to_string())].into(),
        shapes: [(StateName::Held, Shape::Ring), (StateName::Conjecture, Shape::OuterRing)].into(),
        ..Default::default()
    };
    let per_doc = |order: Vec<&String>| {
        let mut m = std::collections::BTreeMap::new();
        for t in order {
            let d = parse_kernel(t).unwrap().kernel.document;
            m.insert(d.id.clone(), resolve(&reg, &s, &d).unwrap());
        }
        m
    };
    let forward = per_doc(kernels.iter().collect());
    let backward = per_doc(kernels.iter().rev().collect());
    assert_eq!(forward, backward);
    assert_eq!(forward["PHYS"].name, "galaxy");
    assert_eq!(forward["BIO"].name, "plain");
}

#[test]
fn settings_parse_from_the_users_file() {
    let s: Settings = serde_json::from_str(
        r#"{"default_theme":"galaxy","domains":{"physics":"galaxy"},"kernels":{"race-p1":"galaxy"},
            "shapes":{"held":"ring","conjecture":"outer-ring"},"kernel_shapes":{"race-p1":{"killed":"diamond","question":"cross"}}}"#,
    )
    .unwrap();
    assert_eq!(s.kernel_shapes["race-p1"][&StateName::Killed], Shape::Diamond);
    assert!(serde_json::from_str::<Settings>(r#"{"defualt_theme":"galaxy"}"#).is_err(), "a misspelt setting is refused, not ignored");
}
