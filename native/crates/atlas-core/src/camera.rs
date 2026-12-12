// Role: the camera arithmetic, with no engine: page coordinates to screen and back, where to stand
//   to read a part or a claim, where the claim card and the free reading area sit on screen, the
//   where-am-I trail, and the rules that keep the camera near content.
// Contract: page coordinates are the layout's (x right, y down, world units); a camera is (x, y) at
//   the screen centre and k screen pixels per world unit; screen coordinates are logical pixels from
//   the window's top left. Every function here is a pure function of the atlas, the camera, the
//   viewport and the mode.
// Invariant: nothing here changes a galaxy's layout; the camera only reads it. `view_for_claim`
//   always leaves the focused claim inside `free_rect`, which never meets `card_rect`, so the card
//   never covers its own claim at any window size.

use crate::layout::{CPL, SZ};
use crate::world::{Atlas, ClaimKey};
use crate::zoom;

/// Width of the claim card on the right of a wide window, in logical pixels.
pub const CARD_W: f32 = 380.0;
/// Width the left panel takes on wide windows.
pub const LEFT_W: f32 = 320.0;
/// Windows at most this wide are narrow: the card becomes a sheet along the bottom.
pub const WIDE: f32 = 900.0;
/// Top of the card on a wide window, below the level ladder, its theme and support buttons and
/// the nearest-claim button.
pub const CARD_TOP: f32 = 268.0;
/// Space kept between a panel and the window edge.
pub const MARGIN: f32 = 16.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Cam {
    pub x: f32,
    pub y: f32,
    pub k: f32,
}

/// Logical size of the window.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Viewport {
    pub w: f32,
    pub h: f32,
}

/// A rectangle on screen, by its edges.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ScreenRect {
    pub x0: f32,
    pub y0: f32,
    pub x1: f32,
    pub y1: f32,
}

impl ScreenRect {
    pub fn w(&self) -> f32 {
        self.x1 - self.x0
    }
    pub fn h(&self) -> f32 {
        self.y1 - self.y0
    }
    /// True when the two rectangles share any area.
    pub fn intersects(&self, o: &ScreenRect) -> bool {
        self.x0 < o.x1 && o.x0 < self.x1 && self.y0 < o.y1 && o.y0 < self.y1
    }
    /// True when `o` lies wholly inside this rectangle, edges included, within `eps` pixels.
    pub fn holds(&self, o: &ScreenRect, eps: f32) -> bool {
        o.x0 >= self.x0 - eps && o.x1 <= self.x1 + eps && o.y0 >= self.y0 - eps && o.y1 <= self.y1 + eps
    }
    fn union(self, o: ScreenRect) -> ScreenRect {
        ScreenRect { x0: self.x0.min(o.x0), y0: self.y0.min(o.y0), x1: self.x1.max(o.x1), y1: self.y1.max(o.y1) }
    }
}

impl Cam {
    pub fn to_screen(&self, vp: &Viewport, x: f32, y: f32) -> (f32, f32) {
        ((x - self.x) * self.k + vp.w / 2.0, (y - self.y) * self.k + vp.h / 2.0)
    }
    pub fn to_page(&self, vp: &Viewport, sx: f32, sy: f32) -> (f32, f32) {
        ((sx - vp.w / 2.0) / self.k + self.x, (sy - vp.h / 2.0) / self.k + self.y)
    }
    /// Visible page rect (x0, y0, x1, y1).
    pub fn view_rect(&self, vp: &Viewport) -> (f32, f32, f32, f32) {
        let hw = vp.w / 2.0 / self.k;
        let hh = vp.h / 2.0 / self.k;
        (self.x - hw, self.y - hh, self.x + hw, self.y + hh)
    }
    /// Zoom about a screen point, keeping the page point under it fixed.
    pub fn zoom_at(&mut self, vp: &Viewport, sx: f32, sy: f32, f: f32) {
        let (ax, ay) = self.to_page(vp, sx, sy);
        self.k = (self.k * f).clamp(zoom::K_MIN, zoom::K_MAX);
        self.x = ax - (sx - vp.w / 2.0) / self.k;
        self.y = ay - (sy - vp.h / 2.0) / self.k;
    }
}

pub fn is_wide(vp: &Viewport) -> bool {
    vp.w > WIDE
}

/// Height of the bottom sheet that holds the card on a narrow window.
pub fn sheet_h(vp: &Viewport) -> f32 {
    (vp.h * 0.42).clamp(160.0, 420.0)
}

/// Where the open claim card sits: a column on the right of a wide window, a sheet along the
/// bottom of a narrow one.
pub fn card_rect(vp: &Viewport) -> ScreenRect {
    if is_wide(vp) {
        ScreenRect { x0: vp.w - MARGIN - CARD_W, y0: CARD_TOP, x1: vp.w - MARGIN, y1: vp.h - MARGIN }
    } else {
        ScreenRect { x0: 0.0, y0: vp.h - sheet_h(vp), x1: vp.w, y1: vp.h }
    }
}

/// The part of the screen a focused claim is placed in: clear of the left panel on a wide window
/// and clear of the card when it is open.
pub fn free_rect(vp: &Viewport, card_open: bool) -> ScreenRect {
    if is_wide(vp) {
        let x1 = if card_open { vp.w - MARGIN - CARD_W - 24.0 } else { vp.w - MARGIN };
        ScreenRect { x0: LEFT_W + 20.0, y0: MARGIN, x1, y1: vp.h - MARGIN }
    } else {
        let y1 = if card_open { vp.h - sheet_h(vp) - 12.0 } else { vp.h - MARGIN };
        ScreenRect { x0: MARGIN, y0: MARGIN, x1: vp.w - MARGIN, y1 }
    }
}

/// Where to stand to read part `pi` of galaxy `gi` at `level`. On a wide window this is the
/// mock's `view`; on a narrow window with the card open, the bottom sheet's height is kept free.
pub fn view_for(a: &Atlas, gi: usize, pi: usize, level: usize, vp: &Viewport, card_open: bool) -> Cam {
    let g = &a.galaxies[gi];
    let (cx, cy) = g.center;
    if level == 0 {
        return Cam { x: cx, y: cy, k: 0.5 };
    }
    if level == 1 {
        return Cam { x: cx, y: cy, k: (vp.w / (g.layout.radius * 3.2)).min(2.6) };
    }
    let p = &g.layout.parts[pi];
    let wide = is_wide(vp);
    let pl = if wide { LEFT_W + 20.0 } else { 16.0 };
    let pr = if card_open && wide { CARD_W + 40.0 } else if wide { if level == 4 { 230.0 } else { 130.0 } } else { 16.0 };
    // the height the part may use: the whole window, less the sheet on a narrow window with the card
    let below = if card_open && !wide { sheet_h(vp) } else { 0.0 };
    let h = vp.h - below;
    let bw = SZ[level] * CPL * if level == 4 { 1.15 } else { 1.0 };
    let e = p.extent[level];
    let bh = (e.y + e.h - p.top).max(SZ[level]);
    let k = (26.0 / SZ[level]).min((vp.w - pl - pr) / bw).min(h * 0.8 / bh * 1.4);
    Cam { x: cx + p.x + bw / 2.0 - ((pl - pr) / 2.0) / k, y: cy + p.top + bh.min(h * 0.8 / k) / 2.0 + below / 2.0 / k, k }
}

/// The page bounds of every galaxy visible in this mode, as (x0, y0, x1, y1), or None.
pub fn bounds(a: &Atlas, os: bool) -> Option<(f32, f32, f32, f32)> {
    let mut b = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
    for (i, g) in a.galaxies.iter().enumerate() {
        if !a.live(i, os) {
            continue;
        }
        let f = g.layout.footprint;
        b = (b.0.min(g.center.0 - f), b.1.min(g.center.1 - f), b.2.max(g.center.0 + f), b.3.max(g.center.1 + f));
    }
    (b.0 <= b.2).then_some(b)
}

/// A camera that frames every galaxy visible in this mode.
pub fn overview(a: &Atlas, os: bool, vp: &Viewport) -> Cam {
    let Some(b) = bounds(a, os) else { return Cam { x: 0.0, y: 0.0, k: 0.5 } };
    let k = (vp.w / (b.2 - b.0)).min(vp.h / (b.3 - b.1)) * 0.95;
    Cam { x: (b.0 + b.2) / 2.0, y: (b.1 + b.3) / 2.0, k: k.clamp(zoom::K_MIN, 1.2) }
}

/// The part whose heading is nearest a page point, among galaxies visible in this mode.
pub fn nearest_part(a: &Atlas, os: bool, x: f32, y: f32) -> Option<(usize, usize)> {
    let mut best: Option<(f32, usize, usize)> = None;
    for (gi, g) in a.galaxies.iter().enumerate() {
        if !a.live(gi, os) {
            continue;
        }
        for (pi, p) in g.layout.parts.iter().enumerate() {
            let d = (g.center.0 + p.x + 20.0 - x).powi(2) + (g.center.1 + p.top - y).powi(2);
            if best.is_none_or(|b| d < b.0) {
                best = Some((d, gi, pi));
            }
        }
    }
    best.map(|b| (b.1, b.2))
}

/// The galaxy nearest the camera once it is close enough to read one, as the lens panel picks it.
pub fn current_galaxy(a: &Atlas, os: bool, cam: &Cam) -> Option<usize> {
    if cam.k <= 0.9 {
        return None;
    }
    let d = |g: usize| (a.galaxies[g].center.0 - cam.x).powi(2) + (a.galaxies[g].center.1 - cam.y).powi(2);
    (0..a.galaxies.len()).filter(|&g| a.live(g, os)).min_by(|&i, &j| d(i).total_cmp(&d(j)))
}

/// A claim's screen rect at `level` under `cam`: its text where the layout records it at that level,
/// and its star, padded by the star's pick radius.
pub fn claim_rect(a: &Atlas, key: ClaimKey, level: usize, cam: &Cam, vp: &Viewport) -> Option<ScreenRect> {
    let g = &a.galaxies[key.galaxy];
    let (cx, cy) = g.center;
    let mut r: Option<ScreenRect> = a.star_pos(key).map(|(x, y)| {
        let (sx, sy) = cam.to_screen(vp, x, y);
        ScreenRect { x0: sx - 10.0, y0: sy - 10.0, x1: sx + 10.0, y1: sy + 10.0 }
    });
    for (l, h, ci) in &g.layout.hits {
        if *l as usize != level || *ci != key.claim {
            continue;
        }
        let (x0, y0) = cam.to_screen(vp, cx + h.x, cy + h.y);
        let (x1, y1) = cam.to_screen(vp, cx + h.x + h.w, cy + h.y + h.h);
        let t = ScreenRect { x0, y0, x1, y1 };
        r = Some(r.map_or(t, |r| r.union(t)));
    }
    r
}

/// Where to stand to read a claim at `level` with the card open or closed: the part's view, then
/// shifted, and zoomed out if it must be, until the claim lies wholly inside `free_rect`.
pub fn view_for_claim(a: &Atlas, key: ClaimKey, level: usize, vp: &Viewport, card_open: bool) -> Option<Cam> {
    let pi = a.part_of(key)?;
    let mut cam = view_for(a, key.galaxy, pi, level, vp, card_open);
    let free = free_rect(vp, card_open);
    let r = claim_rect(a, key, level, &cam, vp)?;
    // too big for the free area: zoom out about the claim's centre until it fits
    let fit = (free.w() / r.w()).min(free.h() / r.h());
    if fit < 1.0 {
        let (sx, sy) = ((r.x0 + r.x1) / 2.0, (r.y0 + r.y1) / 2.0);
        cam.zoom_at(vp, sx, sy, fit * 0.98);
    }
    let r = claim_rect(a, key, level, &cam, vp)?;
    // then slide it in: a positive shift moves the camera right or down, the claim left or up
    let shift = |lo: f32, hi: f32, a0: f32, a1: f32| {
        if a1 > hi {
            a1 - hi
        } else if a0 < lo {
            a0 - lo
        } else {
            0.0
        }
    };
    cam.x += shift(free.x0, free.x1, r.x0, r.x1) / cam.k;
    cam.y += shift(free.y0, free.y1, r.y0, r.y1) / cam.k;
    Some(cam)
}

/// One step of the where-am-I trail and the camera it flies to.
#[derive(Clone, Debug, PartialEq)]
pub struct Step {
    pub label: String,
    /// the zoom level the step stands for: 0 every essay, 1 an essay, 2 a part, 4 a claim
    pub level: usize,
    pub cam: Cam,
}

/// The where-am-I trail: every essay, then the essay, part and claim the camera is in, each with
/// the camera `view_for` (or `view_for_claim`) gives for that level, so a step flies exactly where
/// the level ladder would.
pub fn trail(a: &Atlas, os: bool, cam: &Cam, focus: Option<ClaimKey>, vp: &Viewport, card_open: bool) -> Vec<Step> {
    let mut v = vec![Step { label: "All essays".into(), level: 0, cam: overview(a, os, vp) }];
    let here = match focus {
        Some(f) if a.shown(f, os) => a.part_of(f).map(|p| (f.galaxy, p)),
        _ => None,
    };
    let gi = here.map(|h| h.0).or_else(|| current_galaxy(a, os, cam));
    let Some(gi) = gi else { return v };
    let g = &a.galaxies[gi];
    v.push(Step { label: g.kernel.document.title.clone(), level: 1, cam: view_for(a, gi, 0, 1, vp, card_open) });
    let pi = here.map(|h| h.1).or_else(|| {
        if zoom::depth(cam.k) < 2 {
            return None;
        }
        nearest_part(a, os, cam.x, cam.y).filter(|(g2, _)| *g2 == gi).map(|(_, p)| p)
    });
    let Some(pi) = pi else { return v };
    v.push(Step { label: g.kernel.parts[pi].title.clone(), level: 2, cam: view_for(a, gi, pi, 2, vp, card_open) });
    if let Some(f) = focus.filter(|f| a.shown(*f, os)) {
        if let Some(c) = view_for_claim(a, f, 4, vp, card_open) {
            v.push(Step { label: a.claim(f).id.clone(), level: 4, cam: c });
        }
    }
    v
}

/// Keep the camera near content: its centre stays within 90 percent of half a viewport of the
/// bounds of the essays visible in this mode, so at least a tenth of the view always overlaps them.
pub fn clamp_pan(a: &Atlas, os: bool, cam: &Cam, vp: &Viewport) -> Cam {
    let Some(b) = bounds(a, os) else { return *cam };
    let hw = vp.w / 2.0 / cam.k * 0.9;
    let hh = vp.h / 2.0 / cam.k * 0.9;
    Cam { x: cam.x.clamp(b.0 - hw, b.2 + hw), y: cam.y.clamp(b.1 - hh, b.3 + hh), k: cam.k }
}

/// True when the view shares area with the bounds of the essays visible in this mode.
pub fn overlaps_content(a: &Atlas, os: bool, cam: &Cam, vp: &Viewport) -> bool {
    let Some(b) = bounds(a, os) else { return true };
    let (x0, y0, x1, y1) = cam.view_rect(vp);
    x0 <= b.2 && b.0 <= x1 && y0 <= b.3 && b.1 <= y1
}

/// With no star of a shown claim in view, the nearest such star: its key, its page position, and
/// the unit direction from the camera centre towards it. None when a star is in view.
pub fn nearest_content(a: &Atlas, os: bool, cam: &Cam, vp: &Viewport) -> Option<(ClaimKey, (f32, f32), (f32, f32))> {
    let (x0, y0, x1, y1) = cam.view_rect(vp);
    let mut best: Option<(f32, ClaimKey, (f32, f32))> = None;
    for (gi, g) in a.galaxies.iter().enumerate() {
        if !a.live(gi, os) {
            continue;
        }
        for st in &g.layout.stars {
            let key = ClaimKey { galaxy: gi, claim: st.claim };
            if !a.shown(key, os) {
                continue;
            }
            let (x, y) = (g.center.0 + st.x, g.center.1 + st.y);
            if x >= x0 && x <= x1 && y >= y0 && y <= y1 {
                return None;
            }
            let d = (x - cam.x).powi(2) + (y - cam.y).powi(2);
            if best.is_none_or(|b| d < b.0) {
                best = Some((d, key, (x, y)));
            }
        }
    }
    best.map(|(d, key, p)| {
        let n = d.sqrt().max(1e-6);
        (key, p, ((p.0 - cam.x) / n, (p.1 - cam.y) / n))
    })
}
