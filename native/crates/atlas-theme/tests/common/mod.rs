// Shared helpers for the theme tests: the committed fixture kernel and invented kernels (named so).
#![allow(dead_code)]

use atlas_core::layout::Fonts;
use atlas_core::text::Measure;

pub const FIXTURE: &str = include_str!("../../../../assets/kernels/sample-kernel-invented.json");
/// The fixture's generated standing input (SK-31): without it no fixture claim is killed.
pub const STANDING: &str = include_str!("../../../../assets/kernels/sample-kernel-invented.standing.json");
pub const GALAXY: &str = include_str!("../../../../assets/themes/galaxy.json");

pub fn fonts() -> Fonts {
    Fonts {
        display: Measure::new(include_bytes!("../../../../assets/fonts/RedHatDisplay-ExtraBold.ttf")).unwrap(),
        text: Measure::new(include_bytes!("../../../../assets/fonts/RedHatText-Regular.ttf")).unwrap(),
        text_semi: Measure::new(include_bytes!("../../../../assets/fonts/RedHatText-SemiBold.ttf")).unwrap(),
    }
}

/// An invented kernel with `n` parts, no layout hint and no edges; `extra` is spliced into the
/// document object (for example `,"domain":"physics"`).
pub fn invented_with(id: &str, n: usize, extra: &str) -> String {
    let parts: Vec<String> = (0..n)
        .map(|i| format!(r#"{{"id":"{id}-p{i}","title":"Invented part {i}","summary":{{"text":"An invented summary {i}.","compresses":[]}},"units":[{{"claim":"{id}-C{i}"}},{{"prose":"Invented prose."}}]}}"#))
        .collect();
    let claims: Vec<String> = (0..n)
        .map(|i| format!(r#"{{"id":"{id}-C{i}","text":"Invented claim {i} of {id}.","kind":"truth","mark":"read","glyph":"read","receipt":null,"consists_of":[]}}"#))
        .collect();
    format!(
        r#"{{"document":{{"id":"{id}","title":"Invented kernel {id}","thesis":"Invented.","source":{{"repo":"invented","path":"x","commit":"0"}}{extra}}},"parts":[{}],"claims":[{}],"edges":[]}}"#,
        parts.join(","),
        claims.join(",")
    )
}

pub fn invented(id: &str, n: usize) -> String {
    invented_with(id, n, "")
}

/// The kernels the dust golden was recorded over: the fixture, then INV1 to INV9 with 1 to 9 parts.
pub fn golden_set() -> Vec<String> {
    let mut v = vec![FIXTURE.to_string()];
    v.extend((1..=9).map(|n| invented(&format!("INV{n}"), n)));
    v
}

/// The golden set loaded as the app loads it: the fixture's standing input first, then each kernel.
pub fn golden_atlas() -> atlas_core::world::Atlas {
    let f = fonts();
    let mut a = atlas_core::world::Atlas::default();
    a.add_standing("fixture.standing.json", STANDING).unwrap();
    for (i, t) in golden_set().iter().enumerate() {
        a.add(&format!("k{i}"), t, &f).unwrap();
    }
    a
}

pub fn fnv(h: &mut u64, x: f32) {
    for b in x.to_bits().to_le_bytes() {
        *h ^= b as u64;
        *h = h.wrapping_mul(0x100000001b3);
    }
}
