// Role: the app's shared resources (the loaded atlas, camera, flight, mode, focus, fonts), with the
//   core's camera arithmetic (`atlas_core::camera`) wrapped for Bevy's screen vectors.
// Contract: page coordinates are the core's (x right, y down, world units); the camera is (x, y)
//   at the screen centre and k screen pixels per world unit.
// Invariant: nothing here changes a galaxy's layout; the camera only reads it.

use atlas_core::camera;
pub use atlas_core::camera::{CARD_W, LEFT_W};
use atlas_core::layout::Fonts;
use atlas_core::world::{Atlas, ClaimKey};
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

/// The camera, as the app holds it: the core's camera (see `atlas_core::camera`) as a resource.
#[derive(Resource, Clone, Copy, Debug, PartialEq, Deref, DerefMut)]
pub struct Cam(pub camera::Cam);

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
    /// move to the next theme on the next frame (T, or the palette)
    pub next_theme: bool,
    /// the command palette is open (P)
    pub palette: bool,
    pub machine: Option<crate::machine::Machine>,
    /// the files This machine reads
    pub shelf: crate::shelf::Shelf,
    pub palette_query: String,
    /// the claim search box and the claim states it leaves out
    pub search: String,
    pub search_off: Vec<atlas_core::state::ClaimState>,
    /// put the cursor in the search box on the next frame (/, or the palette)
    pub focus_search: bool,
}

/// Run one of the map's commands, from its key or from the palette.
pub fn run(ui: &mut Ui, cmd: atlas_core::commands::Command) {
    use atlas_core::commands::Command::*;
    match cmd {
        Palette => {
            ui.palette = !ui.palette;
            ui.palette_query.clear();
        }
        Machine => {
            ui.palette = false;
            ui.machine = Some(crate::machine::Machine::new(None, ui.shelf.clone(), ui.reduced_motion));
        }
        FlyTo => {
            ui.palette = false;
            ui.focus_search = true;
        }
        OpenCard => {
            ui.palette = false;
            if ui.focus.is_some() {
                ui.card_open = true;
            } else {
                ui.notices.push("No claim in focus: click a star or search for one first.".into());
            }
        }
        Underground => ui.underground = !ui.underground,
        SwitchTheme => ui.next_theme = true,
    }
}

/// Logical size of the primary window, refreshed every frame.
#[derive(Resource, Clone, Copy, Debug, Deref, DerefMut)]
pub struct Viewport(pub camera::Viewport);

impl Viewport {
    pub fn new(w: f32, h: f32) -> Self {
        Viewport(camera::Viewport { w, h })
    }
}

impl Cam {
    pub fn new(x: f32, y: f32, k: f32) -> Self {
        Cam(camera::Cam { x, y, k })
    }
    pub fn to_screen(&self, vp: &Viewport, x: f32, y: f32) -> Vec2 {
        let (sx, sy) = self.0.to_screen(vp, x, y);
        Vec2::new(sx, sy)
    }
    pub fn to_page(&self, vp: &Viewport, s: Vec2) -> (f32, f32) {
        self.0.to_page(vp, s.x, s.y)
    }
    /// Zoom about a screen point, keeping the page point under it fixed.
    pub fn zoom_at(&mut self, vp: &Viewport, s: Vec2, f: f32) {
        self.0.zoom_at(vp, s.x, s.y, f);
    }
}

/// Where to stand to read part `pi` of galaxy `gi` at `level` (`atlas_core::camera::view_for`).
pub fn view_for(a: &Atlas, gi: usize, pi: usize, level: usize, vp: &Viewport, card_open: bool) -> Cam {
    Cam(camera::view_for(a, gi, pi, level, vp, card_open))
}

/// A camera that frames every galaxy visible in this mode.
pub fn overview(a: &Atlas, os: bool, vp: &Viewport) -> Cam {
    Cam(camera::overview(a, os, vp))
}
