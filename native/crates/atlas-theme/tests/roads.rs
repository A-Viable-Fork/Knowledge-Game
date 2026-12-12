// Role: checks that a support strand over an islands theme is a solid road on land and a dashed
//   ferry line over the sea.
// Contract: each check has a case it must catch; nothing here reads a kernel.
// Invariant: invented lines only.

use atlas_theme::support::roads_and_ferries;

fn drawn(pieces: &[[(f32, f32); 2]]) -> f32 {
    pieces.iter().map(|[p, q]| ((q.0 - p.0).powi(2) + (q.1 - p.1).powi(2)).sqrt()).sum()
}

const LINE: [(f32, f32); 3] = [(0.0, 0.0), (50.0, 0.0), (100.0, 0.0)];

#[test]
fn a_road_on_land_is_drawn_whole() {
    let p = roads_and_ferries(&LINE, &|_, _| true, 2.0);
    assert!((drawn(&p) - 100.0).abs() < 1e-3, "{}", drawn(&p));
}

#[test]
fn a_ferry_over_sea_is_dashed_about_half() {
    let p = roads_and_ferries(&LINE, &|_, _| false, 2.0);
    let d = drawn(&p);
    assert!((d - 50.0).abs() <= 2.0, "{d}");
    // a gap follows every drawn piece: no two drawn pieces meet end to start
    for w in p.windows(2) {
        assert!(w[0][1] != w[1][0], "two ferry dashes run together at {:?}", w[0][1]);
    }
}

#[test]
fn land_and_sea_split_where_the_coast_is() {
    // land up to x = 40, sea after
    let p = roads_and_ferries(&LINE, &|x, _| x < 40.0, 2.0);
    let land: f32 = drawn(&p.iter().copied().filter(|[a, b]| (a.0 + b.0) / 2.0 < 40.0).collect::<Vec<_>>());
    let sea: f32 = drawn(&p.iter().copied().filter(|[a, b]| (a.0 + b.0) / 2.0 >= 40.0).collect::<Vec<_>>());
    assert!((land - 40.0).abs() < 1e-3, "land {land}");
    assert!((sea - 30.0).abs() <= 2.0, "sea {sea}");
}

#[test]
fn a_bad_dash_draws_nothing() {
    for d in [0.0, -1.0, f32::NAN, f32::INFINITY] {
        assert!(roads_and_ferries(&LINE, &|_, _| true, d).is_empty(), "{d}");
    }
}

#[test]
fn the_same_line_gives_the_same_pieces() {
    let f = |x: f32, y: f32| (x * 0.3 + y).sin() > 0.0;
    assert_eq!(roads_and_ferries(&LINE, &f, 1.7), roads_and_ferries(&LINE, &f, 1.7));
}
