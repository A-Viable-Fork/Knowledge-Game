// Role: checks the SK-31 ruling as the starfield applies it: a claim's drawn state comes from its
//   generated standing and its mark, never from the glyph stored in the kernel file.
// Contract: `cargo test -p atlas-core`; reads the committed invented fixture and its generated
//   standing input, and scans this crate's and the app's source text.
// Invariant: compares whole state vectors. The parity test reads the stored glyph on purpose, once,
//   to show the interim standing file carries exactly what the file held; nothing under `src/`
//   outside `kernel.rs` may name the glyph field.

use atlas_core::kernel::{apply_standing, parse_kernel, parse_standing, Mark, Standing};
use atlas_core::state::{claim_state, derive_state, ClaimState};
use atlas_core::world::Atlas;
use serde_json::Value;

const FIXTURE: &str = include_str!("../../../assets/kernels/sample-kernel-invented.json");
const STANDING: &str = include_str!("../../../assets/kernels/sample-kernel-invented.standing.json");

fn joined() -> atlas_core::kernel::Kernel {
    let mut k = parse_kernel(FIXTURE).unwrap().kernel;
    apply_standing(&mut k, &parse_standing(STANDING).unwrap()).unwrap();
    k
}

#[test]
fn the_derivation_follows_the_ruling() {
    use ClaimState as S;
    let marks = [Mark::Read, Mark::Secondary, Mark::Inferred, Mark::Recalled, Mark::Unknown];
    let none: Vec<S> = marks.iter().map(|m| derive_state(None, *m)).collect();
    assert_eq!(none, vec![S::Read, S::Secondary, S::Conjecture, S::Conjecture, S::Conjecture], "no standing: read and secondary repeat the mark");
    for m in marks {
        assert_eq!(derive_state(Some(Standing::Killed), m), S::Killed, "killed is standing, whatever the mark");
        assert_eq!(derive_state(Some(Standing::Conjecture), m), S::Conjecture, "conjecture is standing, whatever the mark");
    }
}

#[test]
fn the_interim_standing_carries_what_the_file_held() {
    let k = joined();
    let raw: Value = serde_json::from_str(FIXTURE).unwrap();
    let stored: Vec<String> = raw["claims"].as_array().unwrap().iter().map(|c| c["glyph"].as_str().unwrap().to_string()).collect();
    let derived: Vec<String> = k.claims.iter().map(|c| claim_state(c).name().to_string()).collect();
    assert_eq!(derived, stored);
}

#[test]
fn changing_the_stored_glyph_changes_nothing_drawn() {
    let mut raw: Value = serde_json::from_str(FIXTURE).unwrap();
    for c in raw["claims"].as_array_mut().unwrap() {
        c["glyph"] = Value::String("read".into());
    }
    let mut k = parse_kernel(&raw.to_string()).unwrap().kernel;
    apply_standing(&mut k, &parse_standing(STANDING).unwrap()).unwrap();
    let a: Vec<ClaimState> = k.claims.iter().map(claim_state).collect();
    let b: Vec<ClaimState> = joined().claims.iter().map(claim_state).collect();
    assert_eq!(a, b);
}

#[test]
fn standing_joins_only_before_the_kernel_is_laid_out() {
    let f = atlas_core::layout::Fonts {
        display: atlas_core::text::Measure::new(include_bytes!("../../../assets/fonts/RedHatDisplay-ExtraBold.ttf")).unwrap(),
        text: atlas_core::text::Measure::new(include_bytes!("../../../assets/fonts/RedHatText-Regular.ttf")).unwrap(),
        text_semi: atlas_core::text::Measure::new(include_bytes!("../../../assets/fonts/RedHatText-SemiBold.ttf")).unwrap(),
    };
    let mut first = Atlas::default();
    first.add_standing("s.standing.json", STANDING).unwrap();
    let gi = first.add("k.json", FIXTURE, &f).unwrap();
    assert!(first.standing.is_empty(), "the input is used up by its kernel");
    assert!(first.galaxies[gi].kernel.claims.iter().any(|c| claim_state(c) == ClaimState::Killed));
    assert!(!first.galaxies[gi].warnings.iter().any(|w| w.contains("standing")));

    let mut late = Atlas::default();
    let gi = late.add("k.json", FIXTURE, &f).unwrap();
    assert!(late.galaxies[gi].warnings.iter().any(|w| w.contains("no generated standing input")));
    assert!(!late.galaxies[gi].kernel.claims.iter().any(|c| claim_state(c) == ClaimState::Killed), "killed comes only from standing");
    let e = late.add_standing("s.standing.json", STANDING).unwrap_err();
    assert!(e.contains("already laid out"), "{e}");
}

/// `.glyph` as a whole field name, so a font's `glyph_index` or `glyph_hor_advance` does not count.
fn names_field(l: &str) -> bool {
    l.match_indices(".glyph").any(|(i, m)| !l[i + m.len()..].chars().next().is_some_and(|c| c.is_alphanumeric() || c == '_'))
}

/// Every non-comment line of the given source text that names the stored glyph field.
fn glyph_reads(text: &str) -> Vec<String> {
    text.lines()
        .filter(|l| !l.trim_start().starts_with("//"))
        .filter(|l| names_field(l) || l.contains("Glyph::") || l.contains("Glyph}") || l.contains("Glyph,"))
        .map(|l| l.trim().to_string())
        .collect()
}

#[test]
fn nothing_outside_the_kernel_module_reads_the_stored_glyph() {
    let mut found = Vec::new();
    for dir in [concat!(env!("CARGO_MANIFEST_DIR"), "/src"), concat!(env!("CARGO_MANIFEST_DIR"), "/../atlas/src"), concat!(env!("CARGO_MANIFEST_DIR"), "/../atlas-theme/src")] {
        for e in std::fs::read_dir(dir).unwrap() {
            let p = e.unwrap().path();
            if p.extension().is_some_and(|x| x == "rs") && p.file_name().unwrap() != "kernel.rs" {
                for l in glyph_reads(&std::fs::read_to_string(&p).unwrap()) {
                    found.push(format!("{}: {l}", p.display()));
                }
            }
        }
    }
    assert!(found.is_empty(), "read the state with claim_state instead:\n{}", found.join("\n"));
}

#[test]
fn the_glyph_scan_can_fail() {
    assert_eq!(glyph_reads("let s = c.glyph;\n// c.glyph in a comment\nmatch g { Glyph::Read => 1 }\nface.glyph_index(c)").len(), 2);
}
