// Role: checks that layout is deterministic and that adding a kernel moves no existing node.
// Contract: `cargo test -p atlas-core`; reads the committed fixture and generates further kernels in
//   memory (invented, and named so).
// Invariant: compares positions bit for bit (f32::to_bits), never within a tolerance.

use atlas_core::layout::Fonts;
use atlas_core::text::Measure;
use atlas_core::world::Atlas;

const FIXTURE: &str = include_str!("../../../assets/kernels/sample-kernel-invented.json");

fn fonts() -> Fonts {
    Fonts {
        display: Measure::new(include_bytes!("../../../assets/fonts/RedHatDisplay-ExtraBold.ttf")).unwrap(),
        text: Measure::new(include_bytes!("../../../assets/fonts/RedHatText-Regular.ttf")).unwrap(),
        text_semi: Measure::new(include_bytes!("../../../assets/fonts/RedHatText-SemiBold.ttf")).unwrap(),
    }
}

/// An invented kernel with `n` parts and no layout hint.
fn invented(id: &str, n: usize) -> String {
    let parts: Vec<String> = (0..n)
        .map(|i| format!(r#"{{"id":"{id}-p{i}","title":"Invented part {i}","summary":{{"text":"An invented summary {i}.","compresses":[]}},"units":[{{"claim":"{id}-C{i}"}},{{"prose":"Invented prose."}}]}}"#))
        .collect();
    let claims: Vec<String> = (0..n)
        .map(|i| format!(r#"{{"id":"{id}-C{i}","text":"Invented claim {i} of {id}.","kind":"truth","mark":"read","glyph":"read","receipt":null,"consists_of":[]}}"#))
        .collect();
    format!(
        r#"{{"document":{{"id":"{id}","title":"Invented kernel {id}","thesis":"Invented.","source":{{"repo":"invented","path":"x","commit":"0"}}}},"parts":[{}],"claims":[{}],"edges":[{{"from":"{id}-C0","to":"LH-NIGHTLY","rel":"rests-on"}}]}}"#,
        parts.join(","),
        claims.join(",")
    )
}

/// Every position in the atlas, as bits.
fn snapshot(a: &Atlas) -> Vec<Vec<u32>> {
    a.galaxies
        .iter()
        .map(|g| {
            let mut v = vec![g.center.0.to_bits(), g.center.1.to_bits(), g.layout.radius.to_bits()];
            for r in &g.layout.runs {
                v.extend([r.x.to_bits(), r.y.to_bits(), r.w.to_bits(), r.size.to_bits()]);
            }
            for s in &g.layout.stars {
                v.extend([s.x.to_bits(), s.y.to_bits()]);
            }
            for d in &g.layout.dust {
                v.extend(d.iter().map(|x| x.to_bits()));
            }
            v
        })
        .collect()
}

fn build(kernels: &[(String, String)]) -> Atlas {
    let f = fonts();
    let mut a = Atlas::default();
    for (n, t) in kernels {
        a.add(n, t, &f).unwrap_or_else(|e| panic!("{n}: {e}"));
    }
    a
}

#[test]
fn same_kernels_same_layout() {
    let ks = vec![
        ("fixture".to_string(), FIXTURE.to_string()),
        ("a".to_string(), invented("INVA", 5)),
        ("b".to_string(), invented("INVB", 9)),
    ];
    let one = snapshot(&build(&ks));
    let two = snapshot(&build(&ks));
    assert_eq!(one, two);
    assert!(one.iter().map(|v| v.len()).sum::<usize>() > 500, "layout produced positions");
}

#[test]
fn adding_a_kernel_moves_nothing() {
    let f = fonts();
    let mut a = Atlas::default();
    a.add("fixture", FIXTURE, &f).unwrap();
    a.add("a", &invented("INVA", 4), &f).unwrap();
    let before = snapshot(&a);
    for i in 0..6 {
        a.add(&format!("n{i}"), &invented(&format!("INVN{i}"), 3 + i), &f).unwrap();
        let now = snapshot(&a);
        assert_eq!(&now[..before.len()], &before[..], "an existing node moved when kernel n{i} was added");
    }
    // and no two galaxies overlap
    for (i, g) in a.galaxies.iter().enumerate() {
        for h in &a.galaxies[i + 1..] {
            let d = ((g.center.0 - h.center.0).powi(2) + (g.center.1 - h.center.1).powi(2)).sqrt();
            assert!(d >= g.layout.footprint + h.layout.footprint, "{} and {} overlap", g.kernel.document.id, h.kernel.document.id);
        }
    }
}

#[test]
fn cross_kernel_edge_resolves_when_target_arrives() {
    let f = fonts();
    let mut a = Atlas::default();
    a.add("a", &invented("INVA", 2), &f).unwrap();
    assert_eq!(a.dangling.len(), 1);
    a.add("fixture", FIXTURE, &f).unwrap();
    let from = a.index["INVA-C0"];
    let to = a.index["LH-NIGHTLY"];
    assert!(a.up[from.galaxy][from.claim].contains(&to));
    assert!(a.down[to.galaxy][to.claim].contains(&from));
}

#[test]
fn duplicate_and_malformed_are_rejected_not_fatal() {
    let f = fonts();
    let mut a = Atlas::default();
    a.add("fixture", FIXTURE, &f).unwrap();
    assert!(a.add("again", FIXTURE, &f).unwrap_err().contains("already loaded"));
    assert!(a.add("broken", "{\"document\":", &f).is_err());
    assert_eq!(a.galaxies.len(), 1);
    assert_eq!(a.rejected.len(), 2);
}

#[test]
fn subclaims_nest_at_level_four() {
    let a = build(&[("fixture".into(), FIXTURE.into())]);
    let g = &a.galaxies[0];
    let id = |s: &str| a.index[s].claim;
    let star = |s: &str| &g.layout.stars[g.layout.star_of[id(s)].unwrap()];
    assert_eq!(star("LH-NIGHTLY").depth, 0);
    assert_eq!(star("LH-NIGHTLY-NOGAP").depth, 1);
    assert_eq!(star("LH-NIGHTLY-NOGAP-SCAN").depth, 2);
    assert!(star("LH-NIGHTLY-NOGAP").x > star("LH-NIGHTLY").x, "subclaims are indented");
    assert!(g.layout.star_of[id("LH-USEFUL")].is_some(), "orphan claim is still drawn");
}
