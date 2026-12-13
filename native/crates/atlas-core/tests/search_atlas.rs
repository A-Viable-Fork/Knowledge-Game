// Role: checks the search across every galaxy a mode shows (U5), which the map's search box uses.
// Contract: `cargo test -p atlas-core`; loads the committed invented fixture with its generated
//   standing input and an invented kernel built in memory (named so), marked private here.
// Invariant: compares whole result vectors (keys, ids, killed marks and lens flags), never a count
//   alone; a killed claim is found in the public view as well as in OS mode (D5).

use atlas_core::layout::Fonts;
use atlas_core::search::{search_atlas, AtlasHit, MatchOn};
use atlas_core::state::ClaimState;
use atlas_core::text::Measure;
use atlas_core::world::{Atlas, ClaimKey};

const FIXTURE: &str = include_str!("../../../assets/kernels/sample-kernel-invented.json");
const STANDING: &str = include_str!("../../../assets/kernels/sample-kernel-invented.standing.json");
const ALL: [ClaimState; 4] = [ClaimState::Read, ClaimState::Secondary, ClaimState::Conjecture, ClaimState::Killed];

fn fonts() -> Fonts {
    Fonts {
        display: Measure::new(include_bytes!("../../../assets/fonts/RedHatDisplay-ExtraBold.ttf")).unwrap(),
        text: Measure::new(include_bytes!("../../../assets/fonts/RedHatText-Regular.ttf")).unwrap(),
        text_semi: Measure::new(include_bytes!("../../../assets/fonts/RedHatText-SemiBold.ttf")).unwrap(),
    }
}

/// The fixture, then an invented kernel whose claims also say "lamp", marked private.
fn atlas() -> Atlas {
    let invented = r#"{"document":{"id":"invented-harbour","title":"Invented harbour","thesis":"Invented.","source":{"repo":"invented","path":"x","commit":"0"}},
      "parts":[{"id":"h-p0","title":"Invented part","summary":{"text":"Invented.","compresses":[]},"units":[{"claim":"HB-LAMP"},{"claim":"HB-ROPE"}]}],
      "claims":[{"id":"HB-LAMP","text":"An invented harbour lamp.","kind":"truth","mark":"read","glyph":"read","receipt":null,"consists_of":[]},
                {"id":"HB-ROPE","text":"An invented rope.","kind":"truth","mark":"read","glyph":"read","receipt":null,"consists_of":[]}],
      "edges":[]}"#;
    let f = fonts();
    let mut a = Atlas::default();
    a.add_standing("fixture.standing", STANDING).unwrap();
    a.add("fixture", FIXTURE, &f).unwrap();
    let g = a.add("invented", invented, &f).unwrap();
    a.galaxies[g].kernel.document.private = true;
    a
}

fn keyed(a: &Atlas, hits: &[AtlasHit]) -> Vec<(String, bool, bool)> {
    hits.iter().map(|h| (a.claim(h.key).id.clone(), h.hit.killed, h.shown)).collect()
}

#[test]
fn a_killed_claim_is_found_in_public_and_marked() {
    let a = atlas();
    let public = search_atlas(&a, "lamp", false, &ALL);
    assert_eq!(keyed(&a, &public), vec![("LH-LAMP-OIL".to_string(), true, true)], "the private harbour stays out of the public view");
    let os = search_atlas(&a, "lamp", true, &ALL);
    assert_eq!(keyed(&a, &os), vec![("LH-LAMP-OIL".to_string(), true, true), ("HB-LAMP".to_string(), false, true)], "both match in the id, so galaxy order decides");
    assert!(os.iter().all(|h| h.hit.on == MatchOn::Id));
    let text = search_atlas(&a, "rope", true, &ALL);
    assert_eq!(keyed(&a, &text), vec![("HB-ROPE".to_string(), false, true)]);
}

#[test]
fn every_claim_is_found_by_its_own_id_first() {
    let a = atlas();
    for (gi, g) in a.galaxies.iter().enumerate() {
        for (ci, c) in g.kernel.claims.iter().enumerate() {
            let hits = search_atlas(&a, &c.id, true, &ALL);
            assert_eq!(hits[0].key, ClaimKey { galaxy: gi, claim: ci }, "{}", c.id);
            assert_eq!(hits[0].hit.on, MatchOn::IdExact, "{}", c.id);
        }
    }
}

#[test]
fn the_kind_filter_keeps_only_its_states() {
    let a = atlas();
    let killed = search_atlas(&a, "LH-", false, &[ClaimState::Killed]);
    assert_eq!(keyed(&a, &killed), vec![("LH-LAMP-OIL".to_string(), true, true)]);
    let none = search_atlas(&a, "LH-", false, &[]);
    assert!(none.is_empty());
    let read = search_atlas(&a, "LH-NIGHTLY", false, &[ClaimState::Read]);
    assert_eq!(keyed(&a, &read).iter().map(|k| k.0.as_str()).collect::<Vec<_>>(), ["LH-NIGHTLY", "LH-NIGHTLY-COUNT"]);
}

#[test]
fn a_lens_marks_a_hit_hidden_but_still_finds_it() {
    let mut a = atlas();
    a.galaxies[0].lens.killed = false;
    let hits = search_atlas(&a, "LH-LAMP-OIL", false, &ALL);
    assert_eq!(keyed(&a, &hits), vec![("LH-LAMP-OIL".to_string(), true, false)]);
}

#[test]
fn the_same_query_gives_the_same_vector() {
    let a = atlas();
    let first = search_atlas(&a, "invented", true, &ALL);
    for _ in 0..5 {
        assert_eq!(search_atlas(&a, "invented", true, &ALL), first);
    }
}
