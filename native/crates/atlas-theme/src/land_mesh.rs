// Role: the islands of `islands.rs` as triangles and line quads the app can draw: the land fill with
//   each triangle's part, the coast, and the borders between provinces. No engine types.
// Contract: `land_mesh(islands)` fans each land cell from its first vertex and records the part of
//   every vertex, so the app tints provinces by part. `borders(islands)` lists each edge between
//   cells of different parts once, read from the cells' `Across::Land` records. `strips(edges, w)`
//   turns segments into quads `w` either side of each edge, two triangles per edge.
// Invariant: pure and deterministic; the triangles tile the land cells exactly (their areas sum to
//   the cells' areas), and no edge is found by comparing floats.

use crate::islands::{Across, Islands};

#[derive(Debug, Clone, PartialEq, Default)]
pub struct LandMesh {
    pub positions: Vec<[f32; 2]>,
    pub indices: Vec<u32>,
    /// the part (province) each vertex belongs to
    pub part_of_vertex: Vec<usize>,
}

pub fn land_mesh(is: &Islands) -> LandMesh {
    let mut m = LandMesh::default();
    for c in &is.cells {
        let base = m.positions.len() as u32;
        m.positions.extend_from_slice(&c.polygon);
        m.part_of_vertex.extend(std::iter::repeat_n(c.part, c.polygon.len()));
        for k in 1..c.polygon.len().saturating_sub(1) {
            m.indices.extend([base, base + k as u32, base + k as u32 + 1]);
        }
    }
    m
}

pub fn borders(is: &Islands) -> Vec<[[f32; 2]; 2]> {
    let mut out = Vec::new();
    for (ci, c) in is.cells.iter().enumerate() {
        let n = c.polygon.len();
        for (k, a) in c.across.iter().enumerate() {
            if let Across::Land(j) = *a
                && j > ci
                && is.cells[j].part != c.part
            {
                out.push([c.polygon[k], c.polygon[(k + 1) % n]]);
            }
        }
    }
    out
}

/// Quads `half` either side of each segment; zero-length segments are skipped.
pub fn strips(edges: &[[[f32; 2]; 2]], half: f32) -> (Vec<[f32; 2]>, Vec<u32>) {
    let (mut pos, mut idx) = (Vec::with_capacity(edges.len() * 4), Vec::with_capacity(edges.len() * 6));
    for [a, b] in edges {
        let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
        let len = (dx * dx + dy * dy).sqrt();
        if len == 0.0 {
            continue;
        }
        let (nx, ny) = (-dy / len * half, dx / len * half);
        let base = pos.len() as u32;
        pos.extend([[a[0] + nx, a[1] + ny], [b[0] + nx, b[1] + ny], [b[0] - nx, b[1] - ny], [a[0] - nx, a[1] - ny]]);
        idx.extend([base, base + 1, base + 2, base, base + 2, base + 3]);
    }
    (pos, idx)
}

/// Twice the signed area of a triangle; positive for counter-clockwise.
pub fn area2(a: [f32; 2], b: [f32; 2], c: [f32; 2]) -> f64 {
    (b[0] as f64 - a[0] as f64) * (c[1] as f64 - a[1] as f64) - (b[1] as f64 - a[1] as f64) * (c[0] as f64 - a[0] as f64)
}
