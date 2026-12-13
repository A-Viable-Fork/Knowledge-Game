// Role: checks that a claim's display state (its mark, its standing and its held flag) never moves
//   anything: no star, no text run other than the claim's own meta label, and no galaxy footprint.
// Contract: `cargo test -p atlas-core`; rewrites the committed invented fixture in memory, setting each
//   claim in turn to each mark, each standing (none, conjecture, killed) and each held value, and
//   lays out every variant.
// Invariant: compares positions bit for bit (f32::to_bits), never within a tolerance. The one run allowed
//   to differ is Role::Meta of the changed claim, whose text names the state and so changes its width;
//   its position (x, y) must still be equal. A theme that reads state can therefore never move a star.

use atlas_core::kernel::{apply_standing, parse_kernel, parse_standing};
use atlas_core::layout::{layout_galaxy, Fonts, GalaxyLayout, Role};
use atlas_core::text::Measure;
use serde_json::Value;

const FIXTURE: &str = include_str!("../../../assets/kernels/sample-kernel-invented.json");
const MARKS: [&str; 5] = ["read", "secondary", "inferred", "recalled", "unknown"];
const STANDINGS: [Option<&str>; 3] = [None, Some("conjecture"), Some("killed")];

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
    v
}

fn layout(json: &Value, standing: &Value, f: &Fonts) -> GalaxyLayout {
    let mut k = parse_kernel(&json.to_string()).unwrap_or_else(|e| panic!("variant failed to parse: {e:?}")).kernel;
    apply_standing(&mut k, &parse_standing(&standing.to_string()).unwrap()).unwrap();
    layout_galaxy(&k, f)
}

fn standing_for(id: Option<(&str, &str)>) -> Value {
    let mut m = serde_json::Map::new();
    if let Some((claim, st)) = id {
        m.insert(claim.to_string(), Value::String(st.into()));
    }
    serde_json::json!({"generated": true, "generator": "state_invariance", "kernel": "invented-lighthouse", "standing": m})
}

#[test]
fn state_change_moves_nothing() {
    let f = fonts();
    let base: Value = serde_json::from_str(FIXTURE).unwrap();
    let n = base["claims"].as_array().unwrap().len();
    assert!(n >= 10, "the fixture has enough claims to mean something");
    let mut variants = 0;
    for i in 0..n {
        let id = base["claims"][i]["id"].as_str().unwrap().to_string();
        let reference = snapshot(&layout(&base, &standing_for(None), &f), Some(i));
        for mark in MARKS {
            for st in STANDINGS {
                for held in [false, true] {
                    let mut v = base.clone();
                    v["claims"][i]["mark"] = Value::String(mark.into());
                    v["claims"][i]["held"] = Value::Bool(held);
                    let got = snapshot(&layout(&v, &standing_for(st.map(|s| (id.as_str(), s))), &f), Some(i));
                    assert_eq!(got, reference, "claim {i} set to mark {mark}, standing {st:?}, held {held} moved something");
                    variants += 1;
                }
            }
        }
    }
    assert_eq!(variants, n * MARKS.len() * STANDINGS.len() * 2);
}

/// The check must be able to fail: the meta run of an unchanged claim is not excused, so a snapshot
/// taken without the excuse sees the label's width change when the state name's length changes.
#[test]
fn the_check_sees_a_label_width_change() {
    let f = fonts();
    let base: Value = serde_json::from_str(FIXTURE).unwrap();
    let id = base["claims"][0]["id"].as_str().unwrap().to_string();
    assert_eq!(base["claims"][0]["mark"], "read", "the first fixture claim is drawn as read");
    let killed = standing_for(Some((id.as_str(), "killed")));
    assert_ne!(snapshot(&layout(&base, &standing_for(None), &f), None), snapshot(&layout(&base, &killed, &f), None));
}
