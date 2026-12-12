// Contrast checks (T3, marks, panels) over every built-in theme and the golden kernel set.
mod common;

use atlas_core::state::claim_state;
use atlas_core::world::{Atlas, ClaimKey};
use atlas_theme::conformance::{self, Finding, Galaxy};
use atlas_theme::{Registry, StarInput, Theme, ornament, support};
use common::*;
use std::path::Path;

fn atlas() -> Atlas {
    let f = fonts();
    let mut a = Atlas::default();
    for (i, t) in golden_set().iter().enumerate() {
        a.add(&format!("k{i}"), t, &f).unwrap();
    }
    a
}

fn fixture(name: &str) -> String {
    std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures").join(name)).unwrap()
}

/// Findings with the support layer switched on, the harder case: its strands lie under text.
fn findings(t: &Theme, a: &Atlas) -> (Vec<Finding>, Vec<Finding>) {
    let layer = support::support_layer(a);
    let (mut text, mut marks) = (Vec::new(), Vec::new());
    for (gi, g) in a.galaxies.iter().enumerate() {
        let inputs: Vec<StarInput> = g.kernel.claims.iter().map(|c| StarInput { state: claim_state(c), held: c.held }).collect();
        let orn = ornament::by_name(&t.ornament).unwrap()(&g.layout, &g.kernel.document.id);
        let weights: Vec<f32> = (0..g.kernel.claims.len()).map(|c| a.support_weight(ClaimKey { galaxy: gi, claim: c }) as f32).collect();
        let gx = Galaxy { name: &g.kernel.document.id, layout: &g.layout, inputs: &inputs, weights: &weights, ornament: orn, strands: conformance::local_strands(a, gi, &layer) };
        text.extend(conformance::check_text(t, &gx));
        marks.extend(conformance::check_marks(t, &gx));
    }
    (text, marks)
}


// The formula -----------------------------------------------------------------------------------

#[test]
fn contrast_matches_the_web_app() {
    // computed by api/skin-conformance.js's own contrastRatio, run in node on these pairs
    let web = [
        ("#eef2ff", "#070b1c", 17.491652),
        ("#a7b0d6", "#8fb8ff", 1.065540),
        ("#1b1a17", "#f4ecd8", 14.780719),
        ("#7ff0e6", "#ffffff", 1.354046),
        ("#000000", "#ffffff", 21.000000),
        ("#777777", "#ffffff", 4.478089),
    ];
    for (a, b, want) in web {
        let got = conformance::contrast_hex(a, b).unwrap();
        assert!((got - want).abs() < 1e-4, "{a} on {b}: Atlas says {got}, the web app {want}");
    }
}

// T3 --------------------------------------------------------------------------------------------

const BASELINE: &str = "tests/contrast-baseline.txt";

/// Every finding of every built-in theme over the golden kernels, as `key<TAB>ratio`.
fn current() -> Vec<(String, f32, String)> {
    let a = atlas();
    let mut v = Vec::new();
    for t in Registry::builtin().themes() {
        let (text, marks) = findings(t, &a);
        for f in text.into_iter().chain(marks).chain(conformance::check_panels(t)) {
            v.push((f.key, f.ratio, f.what));
        }
    }
    v
}

/// Known findings, each a line `key<TAB>ratio`. A built-in theme may keep a finding listed here, at
/// no lower a ratio, and gains none; a line whose finding is gone must be deleted. So contrast
/// only ever gets better, and fixing a finding shrinks this file.
#[test]
fn built_in_themes_hold_the_contrast_baseline() {
    let text = std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join(BASELINE)).unwrap();
    let base: std::collections::BTreeMap<String, f32> = text
        .lines()
        .filter(|l| !l.starts_with('#') && !l.trim().is_empty())
        .map(|l| {
            let (k, r) = l.rsplit_once('\t').unwrap();
            (k.to_string(), r.parse().unwrap())
        })
        .collect();
    let now = current();
    let mut problems = Vec::new();
    for (k, r, what) in &now {
        match base.get(k) {
            None => problems.push(format!("new: {what}")),
            Some(b) if *r < b - 0.01 => problems.push(format!("worse than its baseline {b:.2}: {what}")),
            _ => {}
        }
    }
    for k in base.keys() {
        if !now.iter().any(|(n, _, _)| n == k) {
            problems.push(format!("{k} now passes; delete its line from {BASELINE}"));
        }
    }
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

#[test]
fn the_star_chart_passes_every_contrast_check() {
    let r = Registry::builtin();
    let t = r.get("star-chart").unwrap();
    let (text, marks) = findings(t, &atlas());
    let panels = conformance::check_panels(t);
    let all: Vec<String> = text.iter().chain(&marks).chain(&panels).map(|f| f.what.clone()).collect();
    assert!(all.is_empty(), "{}", all.join("\n"));
}

#[test]
fn bright_dust_under_the_title_is_caught() {
    let mut t = atlas_theme::registry::parse_theme(&fixture("bright-dust-under-title.json")).unwrap();
    let a = atlas();
    let titles = |t: &Theme| findings(t, &a).0.into_iter().filter(|f| f.key.contains(" title")).collect::<Vec<_>>();
    let caught = titles(&t);
    assert!(caught.iter().any(|f| f.what.ends_with("mostly from arm dust")), "no title failed over bright dust: {caught:?}");
    // the same theme with its dust turned off passes: the dust is what fails it
    t.glow.dust_alpha = [0.0, 0.0];
    assert!(titles(&t).is_empty(), "{:?}", titles(&t));
}

#[test]
fn a_mark_the_colour_of_the_sky_is_caught() {
    let mut t = Registry::builtin().get("star-chart").unwrap().clone();
    t.states.read.color = t.sky.background;
    let (_, marks) = findings(&t, &atlas());
    assert!(marks.iter().any(|f| f.key.contains("core of claim")), "{marks:?}");
}

#[test]
fn unreadable_panel_text_is_caught() {
    let mut t = Registry::builtin().get("star-chart").unwrap().clone();
    t.panel.on_accent = t.panel.accent;
    let p = conformance::check_panels(&t);
    assert!(p.iter().any(|f| f.key == "star-chart/panel/on-accent text on the accent"), "{p:?}");
}

// Measurement, run by hand: cargo test -p atlas-theme --test contrast -- --ignored --nocapture

#[test]
#[ignore]
fn write_baseline() {
    let mut out = String::from("# Known contrast findings of the built-in themes (key, tab, ratio), written by\n# cargo test -p atlas-theme --test contrast write_baseline -- --ignored. See conformance.rs.\n");
    for (k, r, _) in current() {
        out.push_str(&format!("{k}\t{r:.4}\n"));
    }
    std::fs::write(Path::new(env!("CARGO_MANIFEST_DIR")).join(BASELINE), out).unwrap();
}

#[test]
#[ignore]
fn measure() {
    let a = atlas();
    for t in Registry::builtin().themes() {
        let (text, marks) = findings(t, &a);
        println!("theme {}: {} text findings, {} mark findings, {} panel findings", t.name, text.len(), marks.len(), conformance::check_panels(t).len());
        let mut text = text;
        text.sort_by(|a, b| a.ratio.total_cmp(&b.ratio));
        for f in text.iter().take(15).chain(marks.iter().take(10)) {
            println!("  {}", f.what);
        }
        for f in conformance::check_panels(t) {
            println!("  {}", f.what);
        }
        // lowest per role, failing or not
        let mut low: std::collections::BTreeMap<String, (f32, String)> = Default::default();
        for (gi, g) in a.galaxies.iter().enumerate() {
            let inputs: Vec<StarInput> = g.kernel.claims.iter().map(|c| StarInput { state: claim_state(c), held: c.held }).collect();
            let orn = ornament::by_name(&t.ornament).unwrap()(&g.layout, &g.kernel.document.id);
            let weights: Vec<f32> = (0..g.kernel.claims.len()).map(|c| a.support_weight(ClaimKey { galaxy: gi, claim: c }) as f32).collect();
        let gx = Galaxy { name: &g.kernel.document.id, layout: &g.layout, inputs: &inputs, weights: &weights, ornament: orn, strands: Vec::new() };
            for r in &g.layout.runs {
                if let Some((c, k, l)) = conformance::run_contrast(t, &gx, r, false) {
                    let key = format!("{:?}", r.role).split('(').next().unwrap().to_string();
                    let e = low.entry(key).or_insert((f32::INFINITY, String::new()));
                    if c < e.0 {
                        *e = (c, format!("k={k:.2} {l} {:?}", r.text.chars().take(24).collect::<String>()));
                    }
                }
            }
        }
        for (k, (c, w)) in low {
            println!("  lowest {k}: {c:.2} {w}");
        }
    }
}

#[test]
#[ignore]
fn model_at_points() {
    // INV9 at zoom 0.49: compare with pixels of a rendered frame (galaxy centre at screen 800,450)
    let f = fonts();
    let mut a = Atlas::default();
    a.add("k0", &invented("INV9", 9), &f).unwrap();
    let t = Registry::builtin().themes().next().unwrap().clone();
    let g = &a.galaxies[0];
    let inputs: Vec<StarInput> = g.kernel.claims.iter().map(|c| StarInput { state: claim_state(c), held: c.held }).collect();
    let weights: Vec<f32> = (0..g.kernel.claims.len()).map(|c| a.support_weight(ClaimKey { galaxy: 0, claim: c }) as f32).collect();
    let orn = ornament::by_name(&t.ornament).unwrap()(&g.layout, &g.kernel.document.id);
    let gx = Galaxy { name: "INV9", layout: &g.layout, inputs: &inputs, weights: &weights, ornament: orn, strands: Vec::new() };
    let k = 0.49;
    for (sx, sy) in [(800.0, 430.0), (800.0, 470.0), (760.0, 470.0), (840.0, 470.0), (800.0, 500.0), (700.0, 470.0), (900.0, 430.0), (1200.0, 450.0)] {
        let (x, y) = ((sx - 800.0) / k, (sy - 450.0) / k);
        let c = conformance::sky(&t, &gx, x, y, k, 7.0 / k);
        println!("({sx},{sy}) L={:.3}", conformance::luminance(c));
    }
    for r in g.layout.runs.iter().filter(|r| r.level == 0) {
        println!("run {:?} x={:.1} y={:.1} w={:.1} size={:.1} -> screen x {:.0}..{:.0} y {:.0}", r.role, r.x, r.y, r.w, r.size, 800.0 + r.x * k, 800.0 + (r.x + r.w) * k, 450.0 + r.y * k);
    }
}

#[test]
#[ignore]
fn variants() {
    use atlas_theme::Colour;
    let a = atlas();
    let base = Registry::builtin().themes().next().unwrap().clone();
    let hex = |s: &str| serde_json::from_str::<Colour>(&format!("\"{s}\"")).unwrap();
    let mut vs: Vec<(&str, Theme)> = vec![("today", base.clone())];
    let mut t = base.clone();
    t.text.thesis = hex("#eef2ff");
    vs.push(("thesis as bright as the title", t));
    let mut t = base.clone();
    t.glow.core_alpha = 0.18;
    t.glow.arm_alpha = 0.06;
    vs.push(("glow at 60%", t));
    let mut t = base.clone();
    t.glow.core_alpha = 0.18;
    t.glow.arm_alpha = 0.06;
    t.text.thesis = hex("#eef2ff");
    t.text.heading = hex("#b7d0ff");
    vs.push(("glow at 60%, thesis and headings brighter", t));
    let mut t = base.clone();
    t.glow.core_alpha = 0.12;
    t.glow.arm_alpha = 0.05;
    t.text.thesis = hex("#eef2ff");
    t.text.heading = hex("#b7d0ff");
    t.marks.halo_alpha = 0.35;
    vs.push(("glow at 40%, halos at 70%, thesis and headings brighter", t));
    for (name, t) in vs {
        let (text, marks) = findings(&t, &a);
        let worst = text.iter().map(|f| f.ratio / f.need).fold(f32::INFINITY, f32::min);
        println!("{name}: {} text, {} marks, worst text at {:.0}% of its need", text.len(), marks.len(), worst * 100.0);
        for f in text.iter().filter(|f| f.ratio / f.need < 0.8).take(3) {
            println!("    {}", f.what);
        }
    }
}
