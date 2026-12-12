// Role: checks the islands as drawable meshes: the fill tiles the land exactly, every triangle keeps
//   its cell's part, province borders are the cross-part edges once each, and the build is pure.
// Contract: `cargo test -p atlas-theme`; over the golden kernels and invented ones made here (named
//   so). A fill that drops a triangle and a border list with a same-part edge are fixtures the
//   same checkers must reject.
// Invariant: compares areas in f64 and positions bit for bit.

mod common;
use atlas_core::kernel::parse_kernel;
use atlas_core::layout::layout_galaxy;
use atlas_theme::islands::{Across, Islands, islands};
use atlas_theme::land_mesh::{LandMesh, area2, borders, land_mesh, strips};
use common::*;

fn each(mut f: impl FnMut(&str, &Islands)) {
    let fonts = fonts();
    let mut ks = golden_set();
    ks.extend((10..=14).map(|n| invented(&format!("INVT{n}"), n)));
    for t in ks {
        let k = parse_kernel(&t).unwrap().kernel;
        let l = layout_galaxy(&k, &fonts);
        f(&k.document.id, &islands(&l, &k.document.id));
    }
}

fn cell_area(is: &Islands) -> f64 {
    is.cells.iter().map(|c| (1..c.polygon.len() - 1).map(|k| area2(c.polygon[0], c.polygon[k], c.polygon[k + 1])).sum::<f64>()).sum()
}

fn mesh_area(m: &LandMesh) -> f64 {
    m.indices.chunks(3).map(|t| area2(m.positions[t[0] as usize], m.positions[t[1] as usize], m.positions[t[2] as usize])).sum()
}

/// What is wrong with a fill: area off, a triangle across two parts, or one turned clockwise.
fn fill_faults(is: &Islands, m: &LandMesh) -> Vec<String> {
    let mut out = Vec::new();
    let (want, got) = (cell_area(is), mesh_area(m));
    if (want - got).abs() > want * 1e-9 {
        out.push(format!("fill area {got} against land {want}"));
    }
    for t in m.indices.chunks(3) {
        let p: Vec<usize> = t.iter().map(|&i| m.part_of_vertex[i as usize]).collect();
        if p[0] != p[1] || p[1] != p[2] {
            out.push(format!("a triangle spans parts {p:?}"));
        }
        if area2(m.positions[t[0] as usize], m.positions[t[1] as usize], m.positions[t[2] as usize]) < 0.0 {
            out.push("a triangle turns clockwise".into());
        }
    }
    out
}

fn border_faults(is: &Islands, b: &[[[f32; 2]; 2]]) -> Vec<String> {
    let mut want = 0;
    for (ci, c) in is.cells.iter().enumerate() {
        want += c.across.iter().filter(|a| matches!(a, Across::Land(j) if *j > ci && is.cells[*j].part != c.part)).count();
    }
    let mut out = Vec::new();
    if b.len() != want {
        out.push(format!("{} border edges, {want} cross-part edges", b.len()));
    }
    // each listed edge is, bit for bit, an edge some cell records as facing another part
    let cross: Vec<[[f32; 2]; 2]> = is
        .cells
        .iter()
        .flat_map(|c| {
            let n = c.polygon.len();
            c.across.iter().enumerate().filter(move |(_, a)| matches!(a, Across::Land(j) if is.cells[*j].part != c.part)).map(move |(k, _)| [c.polygon[k], c.polygon[(k + 1) % n]])
        })
        .collect();
    if b.iter().any(|e| !cross.contains(e)) {
        out.push("a border edge is not an edge between two provinces".into());
    }
    out
}

#[test]
fn the_fill_tiles_the_land() {
    each(|id, is| {
        let m = land_mesh(is);
        assert_eq!(fill_faults(is, &m), Vec::<String>::new(), "{id}");
    });
}

#[test]
fn a_fill_missing_a_triangle_is_caught() {
    each(|id, is| {
        let mut m = land_mesh(is);
        m.indices.truncate(m.indices.len() - 3);
        assert!(!fill_faults(is, &m).is_empty(), "{id}");
    });
}

#[test]
fn borders_are_the_cross_part_edges_once_each() {
    let mut any = false;
    each(|id, is| {
        let b = borders(is);
        any |= !b.is_empty();
        assert_eq!(border_faults(is, &b), Vec::<String>::new(), "{id}");
    });
    assert!(any, "some galaxy must have two provinces meeting");
}

#[test]
fn a_border_list_with_a_doubled_edge_is_caught() {
    each(|id, is| {
        let mut b = borders(is);
        if let Some(e) = b.first().copied() {
            b.push(e);
            assert!(!border_faults(is, &b).is_empty(), "{id}");
        }
    });
}

#[test]
fn strips_make_two_triangles_per_edge_of_the_given_width() {
    each(|_, is| {
        let (p, i) = strips(&is.coast, 1.5);
        assert_eq!(i.len(), is.coast.len() * 6);
        for (q, e) in p.chunks(4).zip(&is.coast) {
            let len = ((e[1][0] - e[0][0]).powi(2) + (e[1][1] - e[0][1]).powi(2)).sqrt() as f64;
            let a = (area2(q[0], q[1], q[2]) + area2(q[0], q[2], q[3])).abs() / 2.0;
            assert!((a - len * 3.0).abs() < 1e-3 * len.max(1.0), "quad area {a} for length {len}");
        }
    });
}

#[test]
fn the_mesh_is_the_same_twice() {
    each(|id, is| {
        assert_eq!(land_mesh(is), land_mesh(is), "{id}");
        assert_eq!(borders(is), borders(is), "{id}");
    });
}
