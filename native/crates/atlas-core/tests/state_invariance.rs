// Role: checks that a claim's display state (its glyph and its held flag) never moves anything: no
//   star, no text run other than the claim's own meta label, and no galaxy footprint.
// Contract: `cargo test -p atlas-core`; rewrites the committed invented fixture in memory, setting each
//   claim in turn to each glyph and to each held value, and lays out every variant.
// Invariant: compares positions bit for bit (f32::to_bits), never within a tolerance. The one run allowed
//   to differ is Role::Meta of the changed claim, whose text names the glyph and so changes its width;
//   its position (x, y) must still be equal. A theme that reads state can therefore never move a star.

use atlas_core::kernel::parse_kernel;
use atlas_core::layout::{layout_galaxy, Fonts, GalaxyLayout, Role};
use atlas_core::text::Measure;
use serde_json::Value;

const FIXTURE: &str = include_str!("../../../assets/kernels/sample-kernel-invented.json");
const GLYPHS: [&str; 4] = ["read", "secondary", "conjecture", "killed"];

fn fonts() -> Fonts {
    Fonts {
        display: Measure::new(include_bytes!("../../../assets/fonts/RedHatDisplay-ExtraBold.ttf")).unwrap(),
        text: Measure::new(include_bytes!("../../../assets/fonts/RedHatText-Regular.ttf")).unwrap(),
        text_semi: Measure::new(include_bytes!("../../../assets/fonts/RedHatText-SemiBold.ttf")).unwrap(),
    }
}

/// Every position in one galaxy, as bits, with the meta run of `changed` reduced to its position.
fn snapshot(l: &GalaxyLayout, changed: Option<usize>) -> Vec<u32> {
    let mut v = vec![l.radius.to_bits(), l.footprint.to_bits()];
    for r in &l.runs {
        v.extend([r.x.to_bits(), r.y.to_bits()]);
        if matches!(r.role, Role::Meta(i) if Some(i) == changed) {
            continue;
        }
        v.extend([r.w.to_bits(), r.size.to_bits()]);
    }
    for s in &l.stars {
        v.extend([s.x.to_bits(), s.y.to_bits()]);
    }
    for d in &l.dust {
        v.extend(d.iter().map(|x| x.to_bits()));
    }
    v
}

fn layout(json: &Value, f: &Fonts) -> GalaxyLayout {
    let loaded = parse_kernel(&json.to_string()).unwrap_or_else(|e| panic!("variant failed to parse: {e:?}"));
    layout_galaxy(&loaded.kernel, f)
}

#[test]
fn state_change_moves_nothing() {
    let f = fonts();
    let base: Value = serde_json::from_str(FIXTURE).unwrap();
    let n = base["claims"].as_array().unwrap().len();
    assert!(n >= 10, "the fixture has enough claims to mean something");
    let mut variants = 0;
    for i in 0..n {
        let reference = snapshot(&layout(&base, &f), Some(i));
        for g in GLYPHS {
            for held in [false, true] {
                let mut v = base.clone();
                v["claims"][i]["glyph"] = Value::String(g.into());
                v["claims"][i]["held"] = Value::Bool(held);
                let got = snapshot(&layout(&v, &f), Some(i));
                assert_eq!(got, reference, "claim {i} set to glyph {g}, held {held} moved something");
                variants += 1;
            }
        }
    }
    assert_eq!(variants, n * GLYPHS.len() * 2);
}

/// The check must be able to fail: the meta run of an unchanged claim is not excused, so a snapshot
/// taken without the excuse sees the label's width change when the glyph name's length changes.
#[test]
fn the_check_sees_a_label_width_change() {
    let f = fonts();
    let base: Value = serde_json::from_str(FIXTURE).unwrap();
    let mut v = base.clone();
    let before = base["claims"][0]["glyph"].as_str().unwrap().to_string();
    let other = GLYPHS.iter().find(|g| g.len() != before.len()).unwrap();
    v["claims"][0]["glyph"] = Value::String((*other).into());
    assert_ne!(snapshot(&layout(&base, &f), None), snapshot(&layout(&v, &f), None));
}
