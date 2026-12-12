// Role: checks the camera arithmetic in `atlas_core::camera`: the card never covers its claim at any
//   window size (U1), every step of the where-am-I trail flies where the level ladder would (U3),
//   and panning never leaves the essays while an arrow points to the nearest claim when none is in
//   view (U8).
// Contract: `cargo test -p atlas-core`; lays out the committed invented fixture and invented kernels
//   built in memory (named so), sweeps window sizes and seeded cameras, and pairs each rule with a
//   camera that breaks it, which the same checker must catch.
// Invariant: the wide-window part view is compared bit for bit with the formula the app used
//   before the camera moved into the core, so the move changed nothing a wide window shows.

use atlas_core::camera::*;
use atlas_core::layout::{Fonts, Lcg, CPL, SZ};
use atlas_core::text::Measure;
use atlas_core::world::{Atlas, ClaimKey};

const FIXTURE: &str = include_str!("../../../assets/kernels/sample-kernel-invented.json");

fn fonts() -> Fonts {
    Fonts {
        display: Measure::new(include_bytes!("../../../assets/fonts/RedHatDisplay-ExtraBold.ttf")).unwrap(),
        text: Measure::new(include_bytes!("../../../assets/fonts/RedHatText-Regular.ttf")).unwrap(),
        text_semi: Measure::new(include_bytes!("../../../assets/fonts/RedHatText-SemiBold.ttf")).unwrap(),
    }
}

/// An invented kernel with `n` parts and one long claim per part (named so).
fn invented(id: &str, n: usize) -> String {
    let long = "An invented claim whose words run on long enough to wrap across several lines of the text level";
    let parts: Vec<String> = (0..n)
        .map(|i| format!(r#"{{"id":"{id}-p{i}","title":"Invented part {i}","summary":{{"text":"An invented summary {i}.","compresses":[]}},"units":[{{"claim":"{id}-C{i}"}},{{"prose":"Invented prose."}}]}}"#))
        .collect();
    let claims: Vec<String> = (0..n)
        .map(|i| format!(r#"{{"id":"{id}-C{i}","text":"{long} {i}.","kind":"truth","mark":"read","glyph":"read","receipt":null,"consists_of":[]}}"#))
        .collect();
    format!(
        r#"{{"document":{{"id":"{id}","title":"Invented kernel {id}","thesis":"Invented.","source":{{"repo":"invented","path":"x","commit":"0"}}}},"parts":[{}],"claims":[{}],"edges":[]}}"#,
        parts.join(","),
        claims.join(",")
    )
}

fn atlas() -> Atlas {
    let f = fonts();
    let mut a = Atlas::default();
    a.add("fixture", FIXTURE, &f).unwrap();
    for n in [1, 3, 6] {
        a.add(&format!("inv{n}"), &invented(&format!("INV{n}"), n), &f).unwrap();
    }
    a
}

fn starred(a: &Atlas) -> Vec<ClaimKey> {
    let mut v = Vec::new();
    for (gi, g) in a.galaxies.iter().enumerate() {
        for st in &g.layout.stars {
            v.push(ClaimKey { galaxy: gi, claim: st.claim });
        }
    }
    v
}

fn sizes() -> Vec<Viewport> {
    let mut v = Vec::new();
    for w in (500..=1920).step_by(20) {
        for h in [600, 768, 900, 1080] {
            v.push(Viewport { w: w as f32, h: h as f32 });
        }
    }
    v
}

/// The U1 checker: the claim lies inside the free area and shares no pixel with the open card.
fn card_covers(a: &Atlas, key: ClaimKey, level: usize, cam: &Cam, vp: &Viewport) -> Option<String> {
    let r = claim_rect(a, key, level, cam, vp)?;
    let card = card_rect(vp);
    if r.intersects(&card) {
        return Some(format!("{} at level {level} meets the card at {}x{}: {r:?} vs {card:?}", a.claim(key).id, vp.w, vp.h));
    }
    if !free_rect(vp, true).holds(&r, 0.5) {
        return Some(format!("{} at level {level} leaves the free area at {}x{}: {r:?}", a.claim(key).id, vp.w, vp.h));
    }
    None
}

#[test]
fn screen_and_page_round_trip() {
    let vp = Viewport { w: 1280.0, h: 800.0 };
    let mut c = Cam { x: 120.0, y: -40.0, k: 2.5 };
    let (sx, sy) = c.to_screen(&vp, 133.0, -17.0);
    let (x, y) = c.to_page(&vp, sx, sy);
    assert!((x - 133.0).abs() < 1e-3 && (y + 17.0).abs() < 1e-3);
    // zooming about a screen point keeps the page point under it
    let before = c.to_page(&vp, 900.0, 200.0);
    c.zoom_at(&vp, 900.0, 200.0, 1.7);
    let after = c.to_page(&vp, 900.0, 200.0);
    assert!((before.0 - after.0).abs() < 1e-3 && (before.1 - after.1).abs() < 1e-3);
}

#[test]
fn the_free_area_never_meets_the_card() {
    for vp in sizes() {
        let (f, c) = (free_rect(&vp, true), card_rect(&vp));
        assert!(!f.intersects(&c), "{}x{}: {f:?} meets {c:?}", vp.w, vp.h);
        assert!(f.w() > 0.0 && f.h() > 0.0, "{}x{}: no free area", vp.w, vp.h);
    }
}

#[test]
fn the_card_never_covers_its_claim() {
    let a = atlas();
    let keys = starred(&a);
    assert!(keys.len() >= 10, "the sweep needs claims to place");
    let mut checked = 0;
    for vp in sizes() {
        for &key in &keys {
            for level in [3, 4] {
                let cam = view_for_claim(&a, key, level, &vp, true).expect("every starred claim has a part");
                assert_eq!(card_covers(&a, key, level, &cam, &vp), None);
                checked += 1;
            }
        }
    }
    assert_eq!(checked, sizes().len() * keys.len() * 2);
}

#[test]
fn a_camera_that_ignores_the_card_is_caught() {
    // centring the claim's star on a narrow window puts it under the bottom sheet
    let a = atlas();
    let vp = Viewport { w: 600.0, h: 900.0 };
    let key = starred(&a)[0];
    let (x, y) = a.star_pos(key).unwrap();
    let naive = Cam { x, y: y - 50.0, k: view_for_claim(&a, key, 4, &vp, true).unwrap().k };
    assert!(card_covers(&a, key, 4, &naive, &vp).is_some(), "the checker must reject a claim under the sheet");
}

/// The part view as the app computed it before the move, for wide windows.
fn old_view_for(a: &Atlas, gi: usize, pi: usize, level: usize, vp: &Viewport, card_open: bool) -> Cam {
    let g = &a.galaxies[gi];
    let (cx, cy) = g.center;
    if level == 0 {
        return Cam { x: cx, y: cy, k: 0.5 };
    }
    if level == 1 {
        return Cam { x: cx, y: cy, k: (vp.w / (g.layout.radius * 3.2)).min(2.6) };
    }
    let p = &g.layout.parts[pi];
    let wide = vp.w > 900.0;
    let pl = if wide { 320.0 + 20.0 } else { 16.0 };
    let pr = if card_open && wide { 380.0 + 40.0 } else if wide { if level == 4 { 230.0 } else { 130.0 } } else { 16.0 };
    let bw = SZ[level] * CPL * if level == 4 { 1.15 } else { 1.0 };
    let e = p.extent[level];
    let bh = (e.y + e.h - p.top).max(SZ[level]);
    let k = (26.0 / SZ[level]).min((vp.w - pl - pr) / bw).min(vp.h * 0.8 / bh * 1.4);
    Cam { x: cx + p.x + bw / 2.0 - ((pl - pr) / 2.0) / k, y: cy + p.top + bh.min(vp.h * 0.8 / k) / 2.0, k }
}

#[test]
fn wide_windows_frame_parts_as_before() {
    let a = atlas();
    for vp in sizes().into_iter().filter(is_wide) {
        for (gi, g) in a.galaxies.iter().enumerate() {
            for pi in 0..g.layout.parts.len() {
                for level in 0..5 {
                    for open in [false, true] {
                        let (n, o) = (view_for(&a, gi, pi, level, &vp, open), old_view_for(&a, gi, pi, level, &vp, open));
                        assert_eq!([n.x.to_bits(), n.y.to_bits(), n.k.to_bits()], [o.x.to_bits(), o.y.to_bits(), o.k.to_bits()]);
                    }
                }
            }
        }
    }
}

#[test]
fn each_trail_step_flies_where_the_ladder_would() {
    let a = atlas();
    let vp = Viewport { w: 1440.0, h: 900.0 };
    for key in starred(&a) {
        let pi = a.part_of(key).unwrap();
        for open in [false, true] {
            let here = view_for_claim(&a, key, 4, &vp, open).unwrap();
            // the full record, so every claim is shown whatever its state
            let t = trail(&a, true, &here, Some(key), &vp, open);
            let levels: Vec<usize> = t.iter().map(|s| s.level).collect();
            assert_eq!(levels, vec![0, 1, 2, 4], "{}", a.claim(key).id);
            assert_eq!(t[0].cam, overview(&a, true, &vp));
            assert_eq!(t[1].cam, view_for(&a, key.galaxy, 0, 1, &vp, open));
            assert_eq!(t[2].cam, view_for(&a, key.galaxy, pi, 2, &vp, open));
            assert_eq!(t[3].cam, here);
            assert_eq!(t[1].label, a.galaxies[key.galaxy].kernel.document.title);
            assert_eq!(t[2].label, a.galaxies[key.galaxy].kernel.parts[pi].title);
            assert_eq!(t[3].label, a.claim(key).id);
        }
    }
    // with no focus, far out, the trail is the overview alone
    let far = overview(&a, false, &vp);
    assert_eq!(trail(&a, false, &far, None, &vp, false).len(), 1);
}

/// Seeded cameras anywhere around the essays, at every zoom from the overview to the deepest.
fn cameras(a: &Atlas, n: usize) -> Vec<Cam> {
    let b = bounds(a, false).unwrap();
    let (w, h) = (b.2 - b.0, b.3 - b.1);
    let mut r = Lcg::from_str("camera-sweep");
    (0..n)
        .map(|_| Cam {
            x: b.0 - 4.0 * w + r.next() * 9.0 * w,
            y: b.1 - 4.0 * h + r.next() * 9.0 * h,
            k: (0.05f32.ln() + r.next() * (420.0f32.ln() - 0.05f32.ln())).exp(),
        })
        .collect()
}

#[test]
fn panning_never_leaves_the_essays() {
    let a = atlas();
    let vp = Viewport { w: 1280.0, h: 800.0 };
    let cams = cameras(&a, 4000);
    let mut out = 0;
    for c in &cams {
        if !overlaps_content(&a, false, c, &vp) {
            out += 1;
        }
        let k = clamp_pan(&a, false, c, &vp);
        assert!(overlaps_content(&a, false, &k, &vp), "{c:?} clamped to {k:?} still misses the essays");
        assert_eq!(k.k, c.k, "clamping pans and never zooms");
        // a camera already in range is left alone
        assert_eq!(clamp_pan(&a, false, &k, &vp), k);
    }
    // the sweep must include cameras the checker rejects, or it proves nothing
    assert!(out > 100, "only {out} of the seeded cameras were off the essays");
}

#[test]
fn an_empty_view_points_to_the_nearest_claim() {
    let a = atlas();
    let vp = Viewport { w: 1280.0, h: 800.0 };
    let mut empty = 0;
    for c in cameras(&a, 4000).iter().map(|c| clamp_pan(&a, false, c, &vp)) {
        let (x0, y0, x1, y1) = c.view_rect(&vp);
        let any_in_view = starred(&a).iter().filter(|k| a.shown(**k, false)).any(|k| {
            let (x, y) = a.star_pos(*k).unwrap();
            x >= x0 && x <= x1 && y >= y0 && y <= y1
        });
        match nearest_content(&a, false, &c, &vp) {
            None => assert!(any_in_view, "no arrow, yet nothing in view at {c:?}"),
            Some((key, (x, y), (dx, dy))) => {
                empty += 1;
                assert!(!any_in_view, "an arrow while a claim is in view at {c:?}");
                assert!(a.shown(key, false));
                assert!(((dx * dx + dy * dy).sqrt() - 1.0).abs() < 1e-3);
                // the arrow points at the star it names
                let along = (x - c.x) * dx + (y - c.y) * dy;
                let d = ((x - c.x).powi(2) + (y - c.y).powi(2)).sqrt();
                assert!((along - d).abs() < 1e-2 * d.max(1.0));
            }
        }
    }
    assert!(empty > 100, "the sweep must reach empty views; it reached {empty}");
}
