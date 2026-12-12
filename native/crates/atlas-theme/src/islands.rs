// Role: the geometry of an islands theme, with no drawing. A galaxy becomes land and each of its
//   parts a province: the Voronoi cells of the galaxy's stars and part anchors, padded with seeded
//   sea points so the outline rounds into a coastline (the GMap method), clipped to the galaxy's
//   footprint, and merged part by part into provinces.
// Contract: `islands(layout, doc_id) -> Islands`, a pure function of the finished layout and the
//   document id. Every cell is convex and records, for each of its edges, what lies across it: another
//   land cell, the sea, or the rim of the footprint. Coast and province borders are read from those
//   records, never from comparing floats. Points are galaxy-local, like the layout's.
// Invariant: the only randomness is `atlas_core::layout::Lcg` seeded from `doc_id`; no clock, no
//   engine. The same layout and id give the same islands, bit for bit. Every land cell lies inside a
//   regular polygon inscribed half a unit within the footprint, so land never reaches a neighbour
//   (T7). Each star and anchor is a site of its own cell, so it lies inside its own part's province.
//   `province_colours` gives provinces that share a land border different palette indices, read
//   from the cells' `Across::Land` records.

use atlas_core::layout::{GalaxyLayout, Lcg};
use std::f64::consts::TAU;

/// Sea points ringed around each land site.
const RING: usize = 10;
/// Sides of the rim polygon the land is clipped to.
const RIM_SIDES: usize = 96;
/// How far inside the footprint the rim polygon's corners sit.
const RIM_INSET: f64 = 0.5;

/// What lies across one edge of a land cell.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Across {
    /// another land cell, by index into `Islands::cells`
    Land(usize),
    /// a sea point's cell
    Sea,
    /// the rim of the footprint
    Rim,
}

/// The site a land cell grows from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Site {
    /// index into `GalaxyLayout::stars`
    Star(usize),
    /// index into `GalaxyLayout::parts`
    Anchor(usize),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Cell {
    pub site: Site,
    pub part: usize,
    pub at: [f32; 2],
    /// convex, counter-clockwise
    pub polygon: Vec<[f32; 2]>,
    /// `across[k]` lies beyond the edge from `polygon[k]` to `polygon[k + 1]`
    pub across: Vec<Across>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Province {
    pub part: usize,
    /// indices into `Islands::cells`
    pub cells: Vec<usize>,
    /// edges facing the sea, the rim or another part
    pub border: Vec<[[f32; 2]; 2]>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Islands {
    pub cells: Vec<Cell>,
    pub provinces: Vec<Province>,
    /// edges facing the sea or the rim
    pub coast: Vec<[[f32; 2]; 2]>,
    /// the seeded sea points that shape the coast
    pub sea: Vec<[f32; 2]>,
    /// for each star of the layout, the cell it grows (a star sharing a point with an earlier
    /// site shares that site's cell)
    pub cell_of_star: Vec<usize>,
}

impl Islands {
    /// Whether (x, y) lies on the galaxy's land.
    pub fn land_contains(&self, x: f32, y: f32) -> bool {
        self.cells.iter().any(|c| convex_contains(&c.polygon, x, y))
    }

    /// Whether (x, y) lies in the province of `part`.
    pub fn province_contains(&self, part: usize, x: f32, y: f32) -> bool {
        self.provinces
            .iter()
            .filter(|p| p.part == part)
            .flat_map(|p| p.cells.iter())
            .any(|&i| convex_contains(&self.cells[i].polygon, x, y))
    }
}

/// Whether (x, y) lies inside or on a convex counter-clockwise polygon.
pub fn convex_contains(poly: &[[f32; 2]], x: f32, y: f32) -> bool {
    if poly.len() < 3 {
        return false;
    }
    let (x, y) = (x as f64, y as f64);
    (0..poly.len()).all(|k| {
        let a = poly[k];
        let b = poly[(k + 1) % poly.len()];
        let (ax, ay, bx, by) = (a[0] as f64, a[1] as f64, b[0] as f64, b[1] as f64);
        (bx - ax) * (y - ay) - (by - ay) * (x - ax) >= -1e-6
    })
}

/// A polygon vertex and the label of the edge that leaves it.
type Ring = Vec<([f64; 2], Label)>;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Label {
    Site(usize),
    Rim,
}

/// Keep the part of a convex polygon on `site`'s side of the bisector between `site` and `other`;
/// the new edge along the bisector is labelled `other`.
fn clip(poly: &Ring, site: [f64; 2], other: [f64; 2], label: usize) -> Ring {
    let n = [other[0] - site[0], other[1] - site[1]];
    let m = [(site[0] + other[0]) / 2.0, (site[1] + other[1]) / 2.0];
    let side = |p: [f64; 2]| (p[0] - m[0]) * n[0] + (p[1] - m[1]) * n[1];
    let mut out = Ring::with_capacity(poly.len() + 1);
    for k in 0..poly.len() {
        let (cur, lab) = poly[k];
        let (nxt, _) = poly[(k + 1) % poly.len()];
        let (dc, dn) = (side(cur), side(nxt));
        let cut = |dc: f64, dn: f64| {
            let t = dc / (dc - dn);
            [cur[0] + (nxt[0] - cur[0]) * t, cur[1] + (nxt[1] - cur[1]) * t]
        };
        match (dc <= 0.0, dn <= 0.0) {
            (true, true) => out.push((cur, lab)),
            (true, false) => {
                out.push((cur, lab));
                out.push((cut(dc, dn), Label::Site(label)));
            }
            (false, true) => out.push((cut(dc, dn), lab)),
            (false, false) => {}
        }
    }
    out
}

fn dist2(a: [f64; 2], b: [f64; 2]) -> f64 {
    (a[0] - b[0]) * (a[0] - b[0]) + (a[1] - b[1]) * (a[1] - b[1])
}

/// The islands of one galaxy.
pub fn islands(layout: &GalaxyLayout, doc_id: &str) -> Islands {
    // land sites: every star, then every part anchor; a site on a point already taken is folded
    // into the earlier site's cell
    let mut land: Vec<([f64; 2], Site, usize)> = Vec::new();
    let mut site_of_star = Vec::with_capacity(layout.stars.len());
    fn add(p: [f64; 2], site: Site, part: usize, land: &mut Vec<([f64; 2], Site, usize)>) -> usize {
        if let Some(i) = land.iter().position(|(q, _, _)| *q == p) {
            return i;
        }
        land.push((p, site, part));
        land.len() - 1
    }
    for (i, s) in layout.stars.iter().enumerate() {
        let at = add([s.x as f64, s.y as f64], Site::Star(i), s.part, &mut land);
        site_of_star.push(at);
    }
    for (i, p) in layout.parts.iter().enumerate() {
        add([p.x as f64, p.y as f64], Site::Anchor(i), i, &mut land);
    }

    // sea: a seeded ring around every land site, kept only where no land site is near
    let pad = sea_pad(layout);
    let mut rng = Lcg::from_str(doc_id);
    let mut sea: Vec<[f64; 2]> = Vec::new();
    for (p, _, _) in &land {
        let turn = rng.next() as f64 * TAU / RING as f64;
        for k in 0..RING {
            let a = turn + k as f64 * TAU / RING as f64;
            let r = pad * (0.9 + 0.2 * rng.next() as f64);
            let q = [p[0] + a.cos() * r, p[1] + a.sin() * r];
            if land.iter().all(|(l, _, _)| dist2(*l, q) >= (0.8 * pad) * (0.8 * pad)) {
                sea.push(q);
            }
        }
    }

    // the rim: a regular polygon inscribed within the footprint
    let rim_r = layout.footprint as f64 - RIM_INSET;
    let rim: Ring = (0..RIM_SIDES)
        .map(|k| {
            let a = k as f64 * TAU / RIM_SIDES as f64;
            ([a.cos() * rim_r, a.sin() * rim_r], Label::Rim)
        })
        .collect();

    // every site, land first, for the half-plane cuts; label < land.len() is land, else sea
    let all: Vec<[f64; 2]> = land.iter().map(|(p, _, _)| *p).chain(sea.iter().copied()).collect();
    let mut cells = Vec::with_capacity(land.len());
    for (i, (p, site, part)) in land.iter().enumerate() {
        let mut order: Vec<usize> = (0..all.len()).filter(|&j| j != i).collect();
        order.sort_by(|&a, &b| dist2(all[a], *p).total_cmp(&dist2(all[b], *p)).then(a.cmp(&b)));
        let mut poly = rim.clone();
        for j in order {
            let reach = poly.iter().map(|(v, _)| dist2(*v, *p)).fold(0.0f64, f64::max);
            if dist2(all[j], *p) > 4.0 * reach {
                break;
            }
            poly = clip(&poly, *p, all[j], j);
            if poly.is_empty() {
                break;
            }
        }
        let polygon = poly.iter().map(|(v, _)| [v[0] as f32, v[1] as f32]).collect();
        let across = poly
            .iter()
            .map(|(_, l)| match *l {
                Label::Rim => Across::Rim,
                Label::Site(j) if j < land.len() => Across::Land(j),
                Label::Site(_) => Across::Sea,
            })
            .collect();
        cells.push(Cell { site: *site, part: *part, at: [p[0] as f32, p[1] as f32], polygon, across });
    }

    let edge = |c: &Cell, k: usize| [c.polygon[k], c.polygon[(k + 1) % c.polygon.len()]];
    let mut coast = Vec::new();
    for c in &cells {
        for (k, a) in c.across.iter().enumerate() {
            if matches!(a, Across::Sea | Across::Rim) {
                coast.push(edge(c, k));
            }
        }
    }
    let provinces = (0..layout.parts.len())
        .map(|part| {
            let members: Vec<usize> = (0..cells.len()).filter(|&i| cells[i].part == part).collect();
            let mut border = Vec::new();
            for &i in &members {
                let c = &cells[i];
                for (k, a) in c.across.iter().enumerate() {
                    let foreign = match *a {
                        Across::Land(j) => cells[j].part != part,
                        Across::Sea | Across::Rim => true,
                    };
                    if foreign {
                        border.push(edge(c, k));
                    }
                }
            }
            Province { part, cells: members, border }
        })
        .collect();

    Islands {
        cells,
        provinces,
        coast,
        sea: sea.iter().map(|q| [q[0] as f32, q[1] as f32]).collect(),
        cell_of_star: site_of_star,
    }
}

/// For each pair of provinces, whether they share a land border: some cell of one has an edge
/// recorded as `Across::Land` into a cell of the other. Indexed by position in `Islands::provinces`.
pub fn province_neighbours(is: &Islands) -> Vec<Vec<usize>> {
    let mut of_cell = vec![usize::MAX; is.cells.len()];
    for (pi, p) in is.provinces.iter().enumerate() {
        for &c in &p.cells {
            of_cell[c] = pi;
        }
    }
    let mut near = vec![Vec::new(); is.provinces.len()];
    for (ci, c) in is.cells.iter().enumerate() {
        for a in &c.across {
            if let Across::Land(j) = *a {
                let (p, q) = (of_cell[ci], of_cell[j]);
                if p != q && p != usize::MAX && q != usize::MAX && !near[p].contains(&q) {
                    near[p].push(q);
                }
            }
        }
    }
    for n in &mut near {
        n.sort_unstable();
    }
    near
}

/// How many assignments the exact search may try before it gives up on a palette.
const COLOUR_BUDGET: usize = 200_000;

/// A palette index for each province, in the order of `Islands::provinces`, such that no two
/// provinces sharing a land border get the same index. Provinces are taken in order and each gets
/// the smallest index its coloured neighbours leave free; when that would run past `palette_len`,
/// a search in the same order backs up and tries the next index, so the first colouring found is the
/// greedy one whenever the greedy one fits. If no colouring within `palette_len` is found, the
/// greedy colouring is returned unbounded: an index at or past `palette_len` says the palette is too
/// short for this galaxy, and a check that compares indices with the palette's length catches it.
pub fn province_colours(is: &Islands, palette_len: usize) -> Vec<usize> {
    let near = province_neighbours(is);
    let n = near.len();
    let mut colour = vec![usize::MAX; n];
    let free = |colour: &[usize], i: usize, from: usize, limit: usize| (from..limit).find(|c| near[i].iter().all(|&j| colour[j] != *c));
    // exact search within the palette, greedy first
    let mut i = 0;
    let mut tries = 0;
    let mut found = palette_len > 0 || n == 0;
    while found && i < n {
        tries += 1;
        if tries > COLOUR_BUDGET {
            found = false;
            break;
        }
        let from = if colour[i] == usize::MAX { 0 } else { colour[i] + 1 };
        colour[i] = usize::MAX;
        match free(&colour, i, from, palette_len) {
            Some(c) => {
                colour[i] = c;
                i += 1;
            }
            None if i == 0 => found = false,
            None => i -= 1,
        }
    }
    if found {
        return colour;
    }
    let mut colour = vec![usize::MAX; n];
    for i in 0..n {
        colour[i] = free(&colour, i, 0, usize::MAX).unwrap_or(0);
    }
    colour
}

/// How far the sea rings stand from each land site: two and a half times the median distance from a
/// star to its nearest neighbour, at least 24 units, and at most a third of the galaxy radius when
/// that is more than 24. Stars closer together than the ring keep the land between them.
fn sea_pad(layout: &GalaxyLayout) -> f64 {
    let pts: Vec<[f64; 2]> = layout.stars.iter().map(|s| [s.x as f64, s.y as f64]).collect();
    let mut near: Vec<f64> = pts
        .iter()
        .enumerate()
        .filter_map(|(i, p)| {
            pts.iter()
                .enumerate()
                .filter(|(j, q)| *j != i && *q != p)
                .map(|(_, q)| dist2(*p, *q))
                .min_by(|a, b| a.total_cmp(b))
                .map(f64::sqrt)
        })
        .collect();
    near.sort_by(|a, b| a.total_cmp(b));
    let median = near.get(near.len() / 2).copied().unwrap_or(0.0);
    let cap = layout.radius as f64 / 3.0;
    (median * 2.5).max(24.0).min(cap.max(24.0))
}
