// Role: the app's shared resources (the loaded atlas, camera, flight, mode, focus, fonts) and the
//   camera arithmetic: page coordinates to screen, where to stand to read a part at a level.
// Contract: page coordinates are the core's (x right, y down, world units); the camera is (x, y)
//   at the screen centre and k screen pixels per world unit.
// Invariant: nothing here changes a galaxy's layout; the camera only reads it.

use atlas_core::layout::{CPL, Fonts, SZ};
use atlas_core::world::{Atlas, ClaimKey};
use atlas_core::zoom;
use atlas_theme::{Colour, Registry, Settings, Theme, resolve};
use bevy::prelude::*;

/// A theme colour as Bevy draws it, exactly as the theme file wrote it.
pub fn col(c: Colour) -> Color {
    match c {
        Colour::U8([r, g, b]) => Color::srgb_u8(r, g, b),
        Colour::F([r, g, b]) => Color::srgb(r, g, b),
    }
}

/// The installed themes, the user's choices, and the theme each galaxy resolved to. The sky
/// (background, panels, the space between galaxies) uses the user's default theme.
#[derive(Resource)]
pub struct Themes {
    pub registry: Registry,
    pub settings: Settings,
    pub sky: Theme,
    pub per_galaxy: Vec<Theme>,
    /// bumped on every switch, so the scene knows to redraw every galaxy
    pub epoch: u32,
}

impl Themes {
    pub fn new(settings: Settings) -> (Self, Vec<String>) {
        let registry = Registry::builtin();
        let mut notes = Vec::new();
        let sky = match settings.default_theme.as_deref() {
            Some(n) => registry.get(n).cloned().unwrap_or_else(|| {
                notes.push(format!("Theme {n} is not installed; using {}", registry.default_theme().name));
                registry.default_theme().clone()
            }),
            None => registry.default_theme().clone(),
        };
        (Themes { registry, settings, sky, per_galaxy: Vec::new(), epoch: 0 }, notes)
    }

    /// Make `name` the default theme. Galaxies that a domain or kernel setting gives a theme keep
    /// it; the rest are resolved again on the next frame.
    pub fn switch_to(&mut self, name: &str) -> Result<(), String> {
        let t = self.registry.get(name).ok_or_else(|| format!("Theme {name} is not installed"))?.clone();
        self.settings.default_theme = Some(name.to_string());
        self.sky = t;
        self.per_galaxy.clear();
        self.epoch += 1;
        Ok(())
    }

    /// The installed theme after the current default, wrapping round.
    pub fn next_name(&self) -> String {
        let names: Vec<&str> = self.registry.names().collect();
        let i = names.iter().position(|n| *n == self.sky.name).unwrap_or(0);
        names[(i + 1) % names.len()].to_string()
    }

    pub fn of(&self, galaxy: usize) -> &Theme {
        self.per_galaxy.get(galaxy).unwrap_or(&self.sky)
    }

    /// Resolve a theme for each galaxy added since the last call. A choice that cannot be honoured
    /// falls back to the sky theme, and the reason comes back as a notice.
    pub fn catch_up(&mut self, a: &Atlas) -> Vec<String> {
        let mut notes = Vec::new();
        for g in &a.galaxies[self.per_galaxy.len().min(a.galaxies.len())..] {
            let t = resolve(&self.registry, &self.settings, &g.kernel.document).unwrap_or_else(|e| {
                notes.push(e);
                self.sky.clone()
            });
            self.per_galaxy.push(t);
        }
        notes
    }
}

#[derive(Resource, Default)]
pub struct AtlasRes(pub Atlas);

#[derive(Resource)]
pub struct FontSet {
    pub display: Handle<Font>,
    pub text: Handle<Font>,
    pub semi: Handle<Font>,
    pub measure: Fonts,
}

#[derive(Resource, Clone, Copy, Debug, PartialEq)]
pub struct Cam {
    pub x: f32,
    pub y: f32,
    pub k: f32,
}

#[derive(Clone, Copy, Debug)]
pub struct FlightState {
    pub from: Cam,
    pub to: Cam,
    pub t0: f32,
    pub dur: f32,
}

#[derive(Resource, Default)]
pub struct Flight(pub Option<FlightState>);

#[derive(Resource, Default)]
pub struct Ui {
    pub os: bool,
    pub focus: Option<ClaimKey>,
    pub arrived: bool,
    pub reduced_motion: bool,
    /// galaxy whose lens the panel edits: the nearest one once zoomed in
    pub current: Option<usize>,
    pub notices: Vec<String>,
    pub card_open: bool,
    pub quant_step: f32,
    /// a theme the user picked in the panels, applied by the scene on the next frame
    pub switch_theme: Option<String>,
    /// the underground support layer: every support link drawn beneath the stars
    pub underground: bool,
}

/// Logical size of the primary window, refreshed every frame.
#[derive(Resource, Clone, Copy)]
pub struct Viewport {
    pub w: f32,
    pub h: f32,
}

/// Width of the claim card on the right, in logical pixels.
pub const CARD_W: f32 = 380.0;
/// Width the left panel takes on wide windows.
pub const LEFT_W: f32 = 320.0;

impl Cam {
    pub fn to_screen(&self, vp: &Viewport, x: f32, y: f32) -> Vec2 {
        Vec2::new((x - self.x) * self.k + vp.w / 2.0, (y - self.y) * self.k + vp.h / 2.0)
    }
    pub fn to_page(&self, vp: &Viewport, s: Vec2) -> (f32, f32) {
        ((s.x - vp.w / 2.0) / self.k + self.x, (s.y - vp.h / 2.0) / self.k + self.y)
    }
    /// Visible page rect (x0, y0, x1, y1).
    pub fn view_rect(&self, vp: &Viewport) -> (f32, f32, f32, f32) {
        let hw = vp.w / 2.0 / self.k;
        let hh = vp.h / 2.0 / self.k;
        (self.x - hw, self.y - hh, self.x + hw, self.y + hh)
    }
    /// Zoom about a screen point, keeping the page point under it fixed.
    pub fn zoom_at(&mut self, vp: &Viewport, s: Vec2, f: f32) {
        let (ax, ay) = self.to_page(vp, s);
        self.k = (self.k * f).clamp(zoom::K_MIN, zoom::K_MAX);
        self.x = ax - (s.x - vp.w / 2.0) / self.k;
        self.y = ay - (s.y - vp.h / 2.0) / self.k;
    }
}

/// Where to stand to read part `pi` of galaxy `gi` at `level` (the mock's `view`).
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
    let wide = vp.w > 900.0;
    let pl = if wide { LEFT_W + 20.0 } else { 16.0 };
    let pr = if card_open && wide { CARD_W + 40.0 } else if wide { if level == 4 { 230.0 } else { 130.0 } } else { 16.0 };
    let bw = SZ[level] * CPL * if level == 4 { 1.15 } else { 1.0 };
    let e = p.extent[level];
    let bh = (e.y + e.h - p.top).max(SZ[level]);
    let k = (26.0 / SZ[level]).min((vp.w - pl - pr) / bw).min(vp.h * 0.8 / bh * 1.4);
    Cam { x: cx + p.x + bw / 2.0 - ((pl - pr) / 2.0) / k, y: cy + p.top + bh.min(vp.h * 0.8 / k) / 2.0, k }
}

/// A camera that frames every galaxy visible in this mode.
pub fn overview(a: &Atlas, os: bool, vp: &Viewport) -> Cam {
    let mut b = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
    for (i, g) in a.galaxies.iter().enumerate() {
        if !a.live(i, os) {
            continue;
        }
        let f = g.layout.footprint;
        b = (b.0.min(g.center.0 - f), b.1.min(g.center.1 - f), b.2.max(g.center.0 + f), b.3.max(g.center.1 + f));
    }
    if b.0 > b.2 {
        return Cam { x: 0.0, y: 0.0, k: 0.5 };
    }
    let k = (vp.w / (b.2 - b.0)).min(vp.h / (b.3 - b.1)) * 0.95;
    Cam { x: (b.0 + b.2) / 2.0, y: (b.1 + b.3) / 2.0, k: k.clamp(zoom::K_MIN, 1.2) }
}
