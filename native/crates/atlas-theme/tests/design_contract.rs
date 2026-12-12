// Role: holds Atlas's marks, killed rule and contrast floors to the shared design contract
//   (design/contract.json at the repository root), which the web app and Trellising read too.
// Contract: each check compares a constant or a shipped theme with the contract and names the
//   difference; a broken copy of the contract must fail the same comparison.
// Invariant: nothing here edits the contract or a theme; the contract is read as text.

use atlas_theme::conformance::{LARGE_TEXT, MARK, TEXT, TINT_STATE_DELTA_E};
use atlas_theme::marks::{KILLED_CORE_DIM, KILLED_HALO_DIM};
use atlas_theme::registry::Registry;
use atlas_theme::Shape;
use serde_json::Value;

const CONTRACT: &str = include_str!("../../../../design/contract.json");

fn contract() -> Value {
    serde_json::from_str(CONTRACT).expect("design/contract.json parses")
}

fn f(v: &Value, path: &[&str]) -> f32 {
    let mut x = v;
    for p in path {
        x = &x[*p];
    }
    x.as_f64().unwrap_or_else(|| panic!("{path:?} is not a number")) as f32
}

/// Every difference between a theme's state shapes and the contract's, named.
fn shape_drift(c: &Value, reg: &Registry) -> Vec<String> {
    let mut out = Vec::new();
    for name in reg.names() {
        let t = reg.get(name).unwrap();
        let theirs = [
            ("read", t.states.read.shape),
            ("secondary", t.states.secondary.shape),
            ("conjecture", t.states.conjecture.shape),
            ("killed", t.states.killed.shape),
            ("question", t.states.question.shape),
        ];
        for (state, shape) in theirs {
            let want = c["marks"]["states"][state]["shape"].as_str().unwrap_or("(missing)");
            if shape.name() != want {
                out.push(format!("{name}: {state} is {} but the contract says {want}", shape.name()));
            }
        }
        let want = c["marks"]["held"]["shape"].as_str().unwrap_or("(missing)");
        if t.states.held.shape.name() != want {
            out.push(format!("{name}: held is {} but the contract says {want}", t.states.held.shape.name()));
        }
    }
    out
}

#[test]
fn every_theme_draws_the_contracts_shapes() {
    let d = shape_drift(&contract(), &Registry::builtin());
    assert!(d.is_empty(), "{d:#?}");
}

#[test]
fn a_contract_with_another_shape_is_caught() {
    let mut c = contract();
    c["marks"]["states"]["conjecture"]["shape"] = Value::from("diamond");
    assert_eq!(shape_drift(&c, &Registry::builtin()).len(), 3, "one drift per shipped theme");
}

#[test]
fn the_contract_gives_each_state_its_own_shape() {
    let c = contract();
    let mut seen: Vec<&str> = c["marks"]["states"].as_object().unwrap().values().map(|s| s["shape"].as_str().unwrap()).collect();
    seen.push(c["marks"]["held"]["shape"].as_str().unwrap());
    let n = seen.len();
    seen.sort();
    seen.dedup();
    assert_eq!(seen.len(), n, "two states share a shape");
    for s in &seen {
        assert!(Shape::ALL.iter().any(|x| x.name() == *s), "{s} is not a shape Atlas can draw");
        assert!(c["marks"]["shapes"].get(*s).is_some(), "{s} has no geometry in the contract");
    }
}

#[test]
fn the_killed_rule_matches() {
    let c = contract();
    assert_eq!(f(&c, &["marks", "killed", "halo_dim"]), KILLED_HALO_DIM);
    assert_eq!(f(&c, &["marks", "killed", "core_dim"]), KILLED_CORE_DIM);
    assert_eq!(c["marks"]["killed"]["text_dimmed"], Value::Bool(false));
    assert_eq!(c["marks"]["killed"]["hidden_in_public"], Value::Bool(false));
}

#[test]
fn the_contrast_floors_match() {
    let c = contract();
    assert_eq!(f(&c, &["contrast", "text"]), TEXT);
    assert_eq!(f(&c, &["contrast", "large_text"]), LARGE_TEXT);
    assert_eq!(f(&c, &["contrast", "mark"]), MARK);
    assert_eq!(f(&c, &["contrast", "tint_state_delta_e"]), TINT_STATE_DELTA_E);
}

/// Coverage at a point, to two decimals, for reading where a drawn edge falls.
fn half(shape: Shape, x: f32, y: f32) -> bool {
    (shape.alpha(x, y) - 0.5).abs() < 0.02
}

#[test]
fn each_shape_edge_is_where_the_contract_says() {
    let c = contract();
    let g = |s: &str, k: &str| f(&c, &["marks", "shapes", s, k]);
    // radial edges, read along the positive x axis (and for the half disc, the filled left side)
    assert!(half(Shape::Disc, g("disc", "r"), 0.0), "disc rim");
    for (shape, name) in [(Shape::Ring, "ring"), (Shape::HalfDisc, "half-disc")] {
        assert!(half(shape, 0.0, -g(name, "outer")), "{name} outer edge");
    }
    assert!(half(Shape::Ring, g("ring", "inner"), 0.0), "ring inner edge");
    assert!(half(Shape::HalfDisc, g("half-disc", "inner"), 0.0), "half disc inner edge on the open side");
    // the filled half is the contract's side: inside the ring, full on the left and empty on the right
    assert_eq!(c["marks"]["shapes"]["half-disc"]["filled_half"], Value::from("left"));
    assert!(Shape::HalfDisc.alpha(-0.3, 0.0) > 0.95 && Shape::HalfDisc.alpha(0.3, 0.0) < 0.05, "half disc fill side");
    assert!(half(Shape::OuterRing, g("outer-ring", "inner"), 0.0), "outer ring inner");
    assert!(half(Shape::OuterRing, g("outer-ring", "outer"), 0.0), "outer ring outer");
    assert!(half(Shape::Diamond, g("diamond", "inner"), 0.0), "diamond inner");
    assert!(half(Shape::Diamond, g("diamond", "outer"), 0.0), "diamond outer");
    // the cross: a bar's half width, read across the diagonal at the centre
    let w = g("cross", "half_width") * std::f32::consts::SQRT_2;
    assert!(half(Shape::Cross, w, 0.0), "cross bar edge");
    let r = g("cross", "r") / std::f32::consts::SQRT_2;
    assert!(half(Shape::Cross, r, r), "cross arm end");
}

#[test]
fn a_wrong_geometry_is_caught() {
    assert!(!half(Shape::Disc, 0.80, 0.0));
    assert!(!half(Shape::Ring, 0.60, 0.0));
}
