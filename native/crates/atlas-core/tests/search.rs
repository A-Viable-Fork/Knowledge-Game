// Role: checks the deterministic text search over a loaded kernel.
// Contract: `cargo test -p atlas-core`; reads the committed invented fixture with its generated
//   standing input joined, and builds a further invented kernel in memory (named so).
// Invariant: compares whole result vectors, ids, match places and killed marks, never a count alone.

use atlas_core::kernel::{apply_standing, parse_kernel, parse_standing};
use atlas_core::search::{search, Hit, MatchOn};

const FIXTURE: &str = include_str!("../../../assets/kernels/sample-kernel-invented.json");
const STANDING: &str = include_str!("../../../assets/kernels/sample-kernel-invented.standing.json");

fn fixture() -> atlas_core::kernel::Kernel {
    let mut k = parse_kernel(FIXTURE).expect("fixture parses").kernel;
    apply_standing(&mut k, &parse_standing(STANDING).expect("standing parses")).expect("standing joins");
    k
}

fn ids(hits: &[Hit]) -> Vec<&str> {
    hits.iter().map(|h| h.id.as_str()).collect()
}

#[test]
fn empty_query_returns_nothing() {
    let k = fixture();
    assert!(search(&k, "").is_empty());
    assert!(search(&k, "   \t ").is_empty(), "an all-whitespace query is empty too");
}

#[test]
fn no_match_returns_nothing() {
    let k = fixture();
    assert!(search(&k, "zeppelin").is_empty());
}

#[test]
fn case_folding_matches_ids_and_text() {
    let k = fixture();
    let lower = search(&k, "lh-tides");
    assert_eq!(lower, vec![Hit { id: "LH-TIDES".into(), on: MatchOn::IdExact, killed: false }]);
    assert_eq!(search(&k, "KEEPER"), search(&k, "keeper"), "upper and lower case queries agree");
    assert_eq!(ids(&search(&k, "KEEPER")), vec!["LH-NIGHTLY", "LH-PROSE"]);

    // invented kernel with non-ASCII text, to show folding goes beyond ASCII
    let invented = r#"{"document":{"id":"inv","title":"Invented","source":{"repo":"invented","path":"x","commit":"0"}},"parts":[{"id":"p","title":"P","units":[{"claim":"INV-A"},{"claim":"INV-B"}]}],"claims":[{"id":"INV-A","text":"Die Ärger-Kurve steigt.","kind":"truth","mark":"read","glyph":"read"},{"id":"INV-B","text":"Η ΘΆΛΑΣΣΑ ήταν ήρεμη.","kind":"truth","mark":"read","glyph":"read"}]}"#;
    let k = parse_kernel(invented).expect("invented kernel parses").kernel;
    assert_eq!(ids(&search(&k, "ärger")), vec!["INV-A"]);
    assert_eq!(ids(&search(&k, "ÄRGER")), vec!["INV-A"]);
    assert_eq!(ids(&search(&k, "θάλασσα")), vec!["INV-B"]);
}

#[test]
fn order_is_exact_id_then_id_then_text_then_document_order() {
    let k = fixture();
    let hits = search(&k, "lh-nightly");
    assert_eq!(ids(&hits), vec!["LH-NIGHTLY", "LH-NIGHTLY-COUNT", "LH-NIGHTLY-NOGAP", "LH-NIGHTLY-NOGAP-SCAN"]);
    assert_eq!(hits[0].on, MatchOn::IdExact);
    assert!(hits[1..].iter().all(|h| h.on == MatchOn::Id));

    // "312" appears only in claim text, in three claims; they come back in the kernel's own order
    let hits = search(&k, "312");
    assert_eq!(ids(&hits), vec!["LH-NIGHTLY", "LH-NIGHTLY-COUNT", "LH-TIDES"]);
    assert!(hits.iter().all(|h| h.on == MatchOn::Text));
}

#[test]
fn same_query_same_result_across_runs() {
    let a = search(&fixture(), "ledger");
    let b = search(&fixture(), "ledger");
    assert_eq!(a, b, "two independent parses and searches agree exactly");
    assert_eq!(ids(&a), vec!["LH-LEDGER", "LH-USEFUL"]);
    assert_eq!(a[0].on, MatchOn::Id);
    assert_eq!(a[1].on, MatchOn::Text);
}

#[test]
fn killed_claims_are_returned_with_the_mark_set() {
    let k = fixture();
    let hits = search(&k, "oil");
    assert_eq!(hits, vec![Hit { id: "LH-LAMP-OIL".into(), on: MatchOn::Id, killed: true }]);
    let hits = search(&k, "lamp burned");
    assert_eq!(hits, vec![Hit { id: "LH-LAMP-OIL".into(), on: MatchOn::Text, killed: true }]);
    // across a query that mixes killed and live claims, only the killed one carries the mark
    let hits = search(&k, "lh-");
    assert_eq!(hits.len(), k.claims.len(), "every fixture claim id contains lh-");
    for h in &hits {
        assert_eq!(h.killed, h.id == "LH-LAMP-OIL", "{} killed mark", h.id);
    }
}
