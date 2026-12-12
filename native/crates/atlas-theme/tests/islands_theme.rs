// Role: checks the islands theme: its land section validates, neighbouring provinces get different
//   palette indices, no province tint reads as a claim state, and text over land passes the
//   contrast check.
// Contract: `cargo test -p atlas-theme --test islands_theme`. Each check is shown a broken fixture
//   under tests/fixtures/ or a hand-built broken input that it must reject, so a check that sees
//   nothing cannot pass for one that holds.
// Invariant: kernels are the committed invented fixture and invented kernels made here; nothing real.

mod common;
use atlas_core::kernel::parse_kernel;
use atlas_core::layout::layout_galaxy;
use atlas_core::state::claim_state;
use atlas_core::world::{Atlas, ClaimKey};
use atlas_theme::conformance::{self, Finding, Galaxy};
use atlas_theme::islands::{Across, Cell, Islands, Province, Site, islands, province_colours};
use atlas_theme::registry::parse_theme;
use atlas_theme::{Registry, StarInput, StateName, Theme, ornament, support};
use common::*;
use std::path::Path;

fn fixture(name: &str) -> String {
    std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures").join(name)).unwrap()
}

fn islands_theme() -> Theme {
    Registry::builtin().get("islands").expect("islands is built in").clone()
}

// E1: the land section ----------------------------------------------------------------------------

#[test]
fn the_islands_theme_validates_with_a_land_section() {
    let t = islands_theme();
    t.validate().unwrap_or_else(|e| panic!("{}", e.join("; ")));
    let land = t.land.as_ref().expect("islands has a land section");
    assert!(land.provinces.len() >= 4);
    assert_eq!(land.sea, t.sky.background, "the sea is the islands theme's sky");
    assert!(conformance::is_light(&t), "a light ground, so dark text and no tonemapper");
    // a theme with no land section is unchanged by it
    for name in ["galaxy", "star-chart"] {
        assert!(Registry::builtin().get(name).unwrap().land.is_none(), "{name} gained a land section");
    }
}

#[test]
fn a_palette_of_three_tints_is_refused_with_the_field_named() {
    let e = parse_theme(&fixture("islands-three-tints.json")).unwrap_err();
    assert!(e.iter().any(|m| m.starts_with("land.provinces has 3 tints")), "{e:?}");
}

#[test]
fn a_bad_tint_alpha_or_coast_width_is_refused() {
    let mut t = islands_theme();
    let land = t.land.as_mut().unwrap();
    land.tint_alpha = 1.5;
    land.coast_width = 0.0;
    let e = t.validate().unwrap_err();
    assert!(e.iter().any(|m| m.starts_with("land.tint_alpha is 1.5")), "{e:?}");
    assert!(e.iter().any(|m| m.starts_with("land.coast_width is 0")), "{e:?}");
}

// E2: province colouring -------------------------------------------------------------------------

/// Pairs of provinces that share a land border, read from the cells' `Across::Land` records.
fn borders(is: &Islands) -> Vec<(usize, usize)> {
    let province_of = |cell: usize| is.provinces.iter().position(|p| p.cells.contains(&cell)).unwrap();
    let mut v = Vec::new();
    for (ci, c) in is.cells.iter().enumerate() {
        for a in &c.across {
            if let Across::Land(j) = *a {
                let (p, q) = (province_of(ci), province_of(j));
                if p < q && !v.contains(&(p, q)) {
                    v.push((p, q));
                }
            }
        }
    }
    v
}

/// What a colouring gets wrong: neighbours sharing an index, or an index past the palette.
fn colouring_faults(is: &Islands, colours: &[usize], palette_len: usize) -> Vec<String> {
    let mut e = Vec::new();
    if colours.len() != is.provinces.len() {
        e.push(format!("{} indices for {} provinces", colours.len(), is.provinces.len()));
        return e;
    }
    for (p, &c) in colours.iter().enumerate() {
        if c >= palette_len {
            e.push(format!("province {p} has index {c}, past a palette of {palette_len}"));
        }
    }
    for (p, q) in borders(is) {
        if colours[p] == colours[q] {
            e.push(format!("provinces {p} and {q} share a border and index {}", colours[p]));
        }
    }
    e
}

/// The golden kernels and the five larger invented kernels tests/islands.rs adds. Every part of a
/// golden kernel is an island of its own, so only INVT13 and INVT14 have provinces sharing a land
/// border; without them the colouring checks would see nothing.
fn kernel_islands() -> Vec<(String, Islands)> {
    let fonts = fonts();
    let mut kernels = golden_set();
    kernels.extend((10..=14).map(|n| invented(&format!("INVT{n}"), n)));
    kernels
        .iter()
        .map(|t| {
            let k = parse_kernel(t).unwrap().kernel;
            let l = layout_galaxy(&k, &fonts);
            (k.document.id.clone(), islands(&l, &k.document.id))
        })
        .collect()
}

#[test]
fn neighbouring_provinces_get_different_tints() {
    let palette = islands_theme().land.unwrap().provinces.len();
    let mut pairs = 0;
    for (id, is) in kernel_islands() {
        pairs += borders(&is).len();
        for n in [4, palette] {
            let c = province_colours(&is, n);
            let e = colouring_faults(&is, &c, n);
            assert!(e.is_empty(), "{id} with {n} tints: {}", e.join("; "));
            assert_eq!(c, province_colours(&is, n), "{id}: colouring is not deterministic");
        }
    }
    assert!(pairs > 0, "no galaxy has two provinces sharing a border; the check saw nothing");
}

#[test]
fn a_colouring_that_gives_two_neighbours_one_tint_is_caught() {
    let (id, is) = kernel_islands().into_iter().find(|(_, is)| !borders(is).is_empty()).expect("a galaxy with a land border");
    let (p, q) = borders(&is)[0];
    let mut c = province_colours(&is, 4);
    c[q] = c[p];
    let e = colouring_faults(&is, &c, 4);
    assert!(e.iter().any(|m| m.starts_with(&format!("provinces {p} and {q} share a border"))), "{id}: {e:?}");
}

#[test]
fn a_palette_too_short_for_a_galaxy_is_caught() {
    let (id, is) = kernel_islands().into_iter().find(|(_, is)| !borders(is).is_empty()).expect("a galaxy with a land border");
    let c = province_colours(&is, 1);
    let e = colouring_faults(&is, &c, 1);
    assert!(e.iter().any(|m| m.contains("past a palette of 1")), "{id}: {e:?}");
}

/// Islands with one cell per province and the given land borders; no geometry, only records.
fn hand_built(n: usize, edges: &[(usize, usize)]) -> Islands {
    let cells = (0..n)
        .map(|i| Cell {
            site: Site::Anchor(i),
            part: i,
            at: [0.0, 0.0],
            polygon: Vec::new(),
            across: edges.iter().filter_map(|&(a, b)| if a == i { Some(Across::Land(b)) } else if b == i { Some(Across::Land(a)) } else { None }).collect(),
        })
        .collect();
    let provinces = (0..n).map(|i| Province { part: i, cells: vec![i], border: Vec::new() }).collect();
    Islands { cells, provinces, coast: Vec::new(), sea: Vec::new(), cell_of_star: Vec::new() }
}

#[test]
fn the_colouring_backs_up_where_greedy_order_runs_out() {
    // a crown on six provinces, a0 b0 a1 b1 a2 b2 with each a next to every b but its own: greedy in
    // that order needs three tints, yet two suffice
    let crown = hand_built(6, &[(0, 3), (0, 5), (2, 1), (2, 5), (4, 1), (4, 3)]);
    let c = province_colours(&crown, 2);
    assert!(colouring_faults(&crown, &c, 2).is_empty(), "{c:?}");
    // five provinces each bordering the other four cannot take four tints, and the check says so
    let k5: Vec<(usize, usize)> = (0..5).flat_map(|a| (a + 1..5).map(move |b| (a, b))).collect();
    let k5 = hand_built(5, &k5);
    let c = province_colours(&k5, 4);
    assert!(colouring_faults(&k5, &c, 4).iter().any(|m| m.contains("past a palette of 4")), "{c:?}");
    assert!(colouring_faults(&k5, &c, 5).is_empty(), "{c:?}");
}

// Province tints apart from state colours ---------------------------------------------------------

#[test]
fn delta_e_matches_published_lab_values() {
    // CIE L*a*b* (D65) of sRGB red and white, as standard converters give them
    let red = conformance::lab(conformance::lin(serde_json::from_str("\"#ff0000\"").unwrap()));
    for (got, want) in red.iter().zip([53.24, 80.09, 67.20]) {
        assert!((got - want).abs() < 0.05, "red: {red:?}");
    }
    let white = conformance::lab([1.0, 1.0, 1.0]);
    assert!((white[0] - 100.0).abs() < 0.01 && white[1].abs() < 0.01 && white[2].abs() < 0.01, "white: {white:?}");
    assert!((conformance::delta_e([1.0, 1.0, 1.0], [0.0, 0.0, 0.0]) - 100.0).abs() < 0.01);
}

#[test]
fn province_tints_never_read_as_a_claim_state() {
    let t = islands_theme();
    let land = t.land.as_ref().unwrap();
    for (i, tint) in land.provinces.iter().enumerate() {
        let shown = conformance::over(conformance::lin(land.fill), conformance::lin(*tint), land.tint_alpha);
        for s in StateName::ALL {
            let d = conformance::delta_e(shown, conformance::lin(t.style(s).color));
            assert!(d >= conformance::TINT_STATE_DELTA_E, "tint {i} over the fill is {d:.1} from {}", s.name());
        }
    }
    assert!(conformance::tint_state_clashes(&t).is_empty());
}

#[test]
fn a_tint_equal_to_a_state_colour_is_refused_with_the_pair_named() {
    // drawn at full strength, the tint over the fill is the killed colour itself
    let e = parse_theme(&fixture("islands-tint-like-a-state.json")).unwrap_err();
    assert!(e.iter().any(|m| m.starts_with("land.provinces[2] over the land fill is 0.0 from the killed colour")), "{e:?}");
}

// E3: text over land ------------------------------------------------------------------------------

fn atlas() -> Atlas {
    let f = fonts();
    let mut a = Atlas::default();
    for (i, t) in golden_set().iter().enumerate() {
        a.add(&format!("k{i}"), t, &f).unwrap();
    }
    a
}

/// Text, mark and panel findings with the support layer switched on, as tests/contrast.rs counts them.
fn findings(t: &Theme, a: &Atlas) -> Vec<Finding> {
    let layer = support::support_layer(a);
    let mut out = Vec::new();
    for (gi, g) in a.galaxies.iter().enumerate() {
        let inputs: Vec<StarInput> = g.kernel.claims.iter().map(|c| StarInput { state: claim_state(c), held: c.held }).collect();
        let orn = ornament::by_name(&t.ornament).unwrap()(&g.layout, &g.kernel.document.id);
        let weights: Vec<f32> = (0..g.kernel.claims.len()).map(|c| a.support_weight(ClaimKey { galaxy: gi, claim: c }) as f32).collect();
        let gx = Galaxy { name: &g.kernel.document.id, layout: &g.layout, inputs: &inputs, weights: &weights, ornament: orn, strands: conformance::local_strands(a, gi, &layer) };
        out.extend(conformance::check_text(t, &gx));
        out.extend(conformance::check_marks(t, &gx));
    }
    out.extend(conformance::check_panels(t));
    out
}

#[test]
fn the_islands_theme_passes_every_contrast_check() {
    let f = findings(&islands_theme(), &atlas());
    assert!(f.is_empty(), "{}", f.iter().map(|f| f.what.as_str()).collect::<Vec<_>>().join("\n"));
}

#[test]
fn land_the_colour_of_the_text_is_caught() {
    let a = atlas();
    let mut t = parse_theme(&fixture("islands-land-as-ink.json")).unwrap();
    let text = |t: &Theme| findings(t, &a).into_iter().filter(|f| !f.key.contains("/panel/") && !f.key.contains(" of claim ")).collect::<Vec<_>>();
    let caught = text(&t);
    assert!(caught.iter().any(|f| f.key.contains(" title") && f.what.ends_with("mostly from the land")), "no title failed over land the colour of its ink: {caught:?}");
    // the same theme with the islands' own land fill passes: the land is what fails it
    t.land.as_mut().unwrap().fill = islands_theme().land.unwrap().fill;
    assert!(text(&t).is_empty(), "{:?}", text(&t));
}
