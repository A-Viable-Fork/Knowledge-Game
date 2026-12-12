// Role: checks that a unit id carrying a kernel prefix (race-p1:Q1) is a whole id: two kernels may
//   use the same bare id under different prefixes and never collide, while the same full id twice
//   is refused rather than merged.
// Contract: `cargo test -p atlas-core`; kernels are invented in memory and named so.

use atlas_core::layout::Fonts;
use atlas_core::text::Measure;
use atlas_core::world::Atlas;

fn fonts() -> Fonts {
    Fonts {
        display: Measure::new(include_bytes!("../../../assets/fonts/RedHatDisplay-ExtraBold.ttf")).unwrap(),
        text: Measure::new(include_bytes!("../../../assets/fonts/RedHatText-Regular.ttf")).unwrap(),
        text_semi: Measure::new(include_bytes!("../../../assets/fonts/RedHatText-SemiBold.ttf")).unwrap(),
    }
}

/// An invented kernel `doc` with one claim `id`, resting on `rests_on` if given.
fn kernel(doc: &str, id: &str, rests_on: Option<&str>) -> String {
    let edge = rests_on.map(|t| format!(r#"{{"from":"{id}","to":"{t}","rel":"rests-on"}}"#)).unwrap_or_default();
    format!(
        r#"{{"document":{{"id":"{doc}","title":"Invented {doc}","thesis":"Invented.","source":{{"repo":"invented","path":"x","commit":"0"}}}},
            "parts":[{{"id":"{doc}-p0","title":"Part","summary":{{"text":"Invented.","compresses":[]}},"units":[{{"claim":"{id}"}}]}}],
            "claims":[{{"id":"{id}","text":"Invented claim {id}.","kind":"truth","mark":"read","glyph":"read","receipt":null,"consists_of":[]}}],
            "edges":[{edge}]}}"#
    )
}

#[test]
fn prefixed_ids_with_the_same_bare_id_never_collide() {
    let f = fonts();
    let mut a = Atlas::default();
    a.add("p1", &kernel("race-p1", "race-p1:Q1", None), &f).unwrap();
    a.add("p2", &kernel("race-p2", "race-p2:Q1", Some("race-p1:Q1")), &f).unwrap();
    let (one, two) = (a.index["race-p1:Q1"], a.index["race-p2:Q1"]);
    assert_ne!(one, two);
    assert_ne!(one.galaxy, two.galaxy);
    assert!(a.up[two.galaxy][two.claim].contains(&one), "an edge by full id reaches the other kernel's unit");
    assert!(a.index.get("Q1").is_none(), "a bare id is not an alias for a prefixed one");
}

#[test]
fn the_same_full_id_twice_is_refused_not_merged() {
    let f = fonts();
    let mut a = Atlas::default();
    a.add("p1", &kernel("race-p1", "Q1", None), &f).unwrap();
    let e = a.add("p2", &kernel("race-p2", "Q1", None), &f).unwrap_err();
    assert!(e.contains("Q1") && e.contains("race-p1"), "{e}");
    assert_eq!(a.galaxies.len(), 1);
}
