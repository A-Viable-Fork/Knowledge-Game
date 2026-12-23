// Role: entry point of the native Atlas starfield: parses arguments, loads kernels, builds the Bevy
//   app (HDR camera with bloom, scene systems, egui panels) and starts it.
// Contract: `atlas --help` prints usage; a malformed kernel is listed in the load report and
//   skipped, never fatal; `--screenshot` and `--sweep` exit after their run; `--home` loads no kernel and exits
//   with 3 before any window when the launcher offers nothing; a start with no display or no graphics driver exits
//   with a sentence and a code of its own (start.rs).
// Invariant: kernels are read only through `atlas_core::KernelSource`; the camera never moves a
//   node.

mod actions;
mod args;
mod capture;
mod input;
mod io;
mod launch;
mod machine;
mod scene;
mod shelf;
mod start;
mod state;
mod ui;

use args::Args;
use atlas_core::KernelSource;
use atlas_core::layout::Fonts;
use atlas_core::text::Measure;
use atlas_core::world::Atlas;
use bevy::core_pipeline::tonemapping::{DebandDither, Tonemapping};
use bevy::post_process::bloom::{Bloom, BloomCompositeMode, BloomPrefilter};
use bevy::prelude::*;
use bevy::render::renderer::RenderAdapterInfo;
use bevy::window::{PresentMode, WindowEvent, WindowResolution};
use bevy::camera::visibility::RenderLayers;
use bevy::camera::ClearColorConfig;
use bevy::winit::{UpdateMode, WinitSettings};
use bevy_egui::{EguiGlobalSettings, EguiPlugin, EguiPrimaryContextPass, PrimaryEguiContext};
use capture::{Capture, FrameClock, Mode, Shots, Step};
use state::*;

const DISPLAY: &[u8] = include_bytes!("../../../assets/fonts/RedHatDisplay-ExtraBold.ttf");
const TEXT: &[u8] = include_bytes!("../../../assets/fonts/RedHatText-Regular.ttf");
const SEMI: &[u8] = include_bytes!("../../../assets/fonts/RedHatText-SemiBold.ttf");

/// The home window's application id, the name of the desktop entry Research_OS gives it.
const HOME_APP_ID: &str = "research-os-machine";
const IDLE: std::time::Duration = std::time::Duration::from_secs(5);
/// Shaders and fonts load over many frames, so a window that rested from the start would stay black.
const STARTUP: f32 = 20.0;
/// A slow computer draws only a few pictures in that time, so it also counts them.
const STARTUP_FRAMES: u32 = 60;
const AFTER_INPUT: f32 = 1.0;

/// A home screen stays open all day: draw every frame while starting and just after input, seldom otherwise.
fn rest(time: Res<Time<Real>>, mut input: MessageReader<WindowEvent>, mut settings: ResMut<WinitSettings>, mut until: Local<f32>, mut frames: Local<u32>) {
    let now = time.elapsed_secs();
    if input.read().count() > 0 {
        *until = now + AFTER_INPUT;
    }
    *frames = frames.saturating_add(1);
    let (focused, unfocused) = if now < until.max(STARTUP) || *frames < STARTUP_FRAMES {
        (UpdateMode::Continuous, UpdateMode::Continuous)
    } else {
        (UpdateMode::reactive(IDLE), UpdateMode::reactive_low_power(IDLE))
    };
    if settings.focused_mode != focused || settings.unfocused_mode != unfocused {
        *settings = WinitSettings { focused_mode: focused, unfocused_mode: unfocused };
    }
}

/// Drawn by software, one picture can take most of a processor, and a home screen stays open all day.
/// Exit before the first picture, with a code of its own, so the caller can open something lighter.
fn need_graphics(adapter: Res<RenderAdapterInfo>) {
    // by its printed name: the enum's crate is not a direct dependency
    if format!("{:?}", adapter.device_type) == "Cpu" {
        eprintln!("atlas: only software can draw here ({}); --software runs anyway", adapter.name);
        std::process::exit(4);
    }
}

fn measures() -> Fonts {
    Fonts {
        display: Measure::new(DISPLAY).expect("bundled display font"),
        text: Measure::new(TEXT).expect("bundled text font"),
        text_semi: Measure::new(SEMI).expect("bundled semibold font"),
    }
}

fn main() -> AppExit {
    let args = match Args::parse(std::env::args()) {
        Ok(a) => a,
        Err(m) => {
            eprintln!("{m}");
            std::process::exit(if m.starts_with("atlas [") { 0 } else { 2 });
        }
    };
    let launcher = launch::connect(args.launcher.as_deref());
    if args.home && launcher.stars.is_empty() {
        eprintln!("atlas: nothing to show at home: {}", launcher.note.as_deref().unwrap_or("the launcher returned an empty list"));
        std::process::exit(3);
    }
    let (w, h) = args.size.unwrap_or((1600, 900));
    let vp = Viewport::new(w as f32, h as f32);

    if let Some(d) = &args.kernels
        && let Err(e) = std::fs::read_dir(d)
    {
        eprintln!("atlas: the --kernels folder {} cannot be read: {e}", d.display());
        std::process::exit(2);
    }

    let fonts = measures();
    let mut atlas = Atlas::default();
    let mut source: Box<dyn KernelSource> = match &args.kernels {
        Some(d) => Box::new(io::DirSource(d.clone())),
        None => Box::new(io::BundledSource),
    };
    let documents = if args.home { Vec::new() } else { source.list() };
    for (name, text) in documents {
        match text {
            Ok(t) => {
                let r = if io::is_standing(&name) { atlas.add_standing(&name, &t) } else { atlas.add(&name, &t, &fonts).map(|_| ()) };
                if let Err(e) = r {
                    eprintln!("skipped {name}: {e}");
                }
            }
            Err(e) => {
                eprintln!("skipped {name}: {e}");
                atlas.rejected.push((name, e));
            }
        }
    }
    for g in &atlas.galaxies {
        for w in &g.warnings {
            eprintln!("{}: {w}", g.source);
        }
    }
    for (kernel, (src, _)) in &atlas.standing {
        eprintln!("{src}: no kernel {kernel} was loaded, so this standing input joined nothing");
    }

    let home = args.home.then(|| args.title.clone().unwrap_or_else(|| "This computer".into()));
    let shelf = shelf::Shelf::new(args.levels.clone(), args.arrangement.clone());
    let mut ui = Ui { machine: (args.machine || args.home).then(|| machine::Machine::new(home.clone(), shelf.clone(), args.reduced_motion)), shelf, os: args.os, reduced_motion: args.reduced_motion, underground: args.support, quant_step: args.quant_step.unwrap_or(atlas_core::zoom::QUANT_STEP), palette: args.palette, search: args.search.clone().unwrap_or_default(), ..default() };
    let settings = match &args.theme_settings {
        None => atlas_theme::Settings::default(),
        Some(p) => match std::fs::read_to_string(p).map_err(|e| e.to_string()).and_then(|t| serde_json::from_str(&t).map_err(|e| e.to_string())) {
            Ok(s) => s,
            Err(e) => {
                eprintln!("atlas: theme settings {}: {e}", p.display());
                ui.notices.push(format!("Theme settings not used ({e}); using the default theme"));
                atlas_theme::Settings::default()
            }
        },
    };
    let mut settings = settings;
    if let Some(name) = &args.theme {
        // the flag picks the default; domain and kernel choices in the settings still apply
        settings.default_theme = Some(name.clone());
    }
    let (themes, notes) = Themes::new(settings);
    ui.notices.extend(notes);
    let mut cam = overview(&atlas, ui.os, &vp);
    if let Some(id) = &args.claim {
        match atlas.index.get(id).copied() {
            Some(key) => {
                if !atlas.live(key.galaxy, ui.os) {
                    ui.os = true;
                    ui.notices.push(format!("{id} is in a private kernel; switched to OS mode"));
                }
                input::open(&mut ui, key);
                ui.arrived = true;
                let pi = atlas.part_of(key).unwrap_or(0);
                cam = atlas_core::camera::view_for_claim(&atlas, key, 3, &vp, true).map(Cam).unwrap_or_else(|| view_for(&atlas, key.galaxy, pi, 3, &vp, true));
                if let (Some(z), Some((x, y))) = (args.zoom, atlas.star_pos(key)) {
                    cam = Cam::new(x + atlas_core::layout::SZ[4] * 12.0, y, z);
                }
            }
            None => {
                eprintln!("atlas: no loaded kernel defines claim {id}");
                ui.notices.push(format!("No loaded kernel defines claim {id}"));
            }
        }
    } else if let Some(z) = args.zoom {
        cam.k = z;
    }

    let capture = if let Some(csv) = &args.sweep {
        // sweep the galaxy with the most claims, centred on its longest level 4 block
        let gi = (0..atlas.galaxies.len()).max_by_key(|&g| atlas.galaxies[g].kernel.claims.len());
        let target = gi
            .map(|gi| {
                let g = &atlas.galaxies[gi];
                let (pi, p) = g.layout.parts.iter().enumerate().max_by(|a, b| a.1.extent[4].h.total_cmp(&b.1.extent[4].h)).unwrap();
                let _ = pi;
                let e = p.extent[4];
                Cam::new(g.center.0 + e.x + e.w / 2.0, g.center.1 + p.top + (e.y + e.h - p.top) / 2.0, 0.3)
            })
            .unwrap_or(Cam::new(0.0, 0.0, 0.3));
        cam = target;
        Some(Capture { mode: Mode::Sweep { csv: csv.clone(), rows: Vec::new(), plan: capture::sweep_plan(), target }, frame: 0, step: 0, pending: 0, exit_in: None })
    } else {
        args.screenshot.as_ref().map(|p| Capture { mode: Mode::Shot(p.clone()), frame: 0, step: 0, pending: 0, exit_in: None })
    };
    let _ = Step::Zoom(0.0);
    let unattended = capture.is_some();

    // A capture renders at scale 1 so its pixels match --size; an interactive window keeps the
    // desktop's scale factor (an override, once given, is taken as the scale itself).
    let resolution = if unattended { WindowResolution::new(w, h).with_scale_factor_override(1.0) } else { WindowResolution::new(w, h) };
    start::explain();
    let mut app = App::new();
    app.add_plugins(DefaultPlugins.set(WindowPlugin {
        primary_window: Some(Window {
            title: home.unwrap_or_else(|| "Atlas".into()),
            name: args.home.then(|| HOME_APP_ID.into()),
            resolution,
            present_mode: if unattended { PresentMode::AutoNoVsync } else { PresentMode::AutoVsync },
            ..default()
        }),
        ..default()
    }))
    .add_plugins(EguiPlugin::default())
    .init_resource::<scene::SupportLayer>()
    .init_resource::<scene::LandIndex>()
    .insert_resource(ClearColor(col(themes.sky.sky.background)))
    .insert_resource(themes)
    .insert_resource(AtlasRes(atlas))
    .insert_resource(cam)
    .insert_resource(vp)
    .insert_resource(ui)
    .insert_resource(actions::load(args.actions.as_deref()))
    .insert_resource(launcher)
    .insert_resource(Flight::default())
    .insert_resource(FontSet { display: Handle::default(), text: Handle::default(), semi: Handle::default(), measure: fonts })
    .init_resource::<scene::Spawned>()
    .init_resource::<scene::TextStats>()
    .insert_resource(scene::RunSamples(args.sweep.as_ref().map(|_| Vec::new())))
    .init_resource::<input::Drag>()
    .init_resource::<Shots>()
    .init_resource::<FrameClock>()
    .add_systems(Startup, (load_fonts, scene::make_textures, setup_camera, scene::spawn_background, scene::spawn_support).chain())
    .add_systems(First, capture::clock_start)
    .add_systems(Last, capture::clock_end)
    .add_systems(PostUpdate, (capture::post_start.before(TransformSystems::Propagate), capture::post_end.after(TransformSystems::Propagate).after(bevy::text::Text2dUpdateSystems)))
    .add_systems(
        Update,
        (
            input::sync_viewport,
            input::camera_input,
            input::advance_flight,
            input::keep_near_content,
            input::apply_camera,
            scene::switch_theme,
            apply_render,
            scene::resolve_themes,
            scene::spawn_galaxies,
            scene::update_text,
            scene::update_stars,
            scene::update_glow,
            scene::update_support,
            scene::update_coast,
            scene::update_background,
            scene::draw_edges,
        )
            .chain(),
    )
    .add_systems(EguiPrimaryContextPass, (ui::setup_fonts, ui::apply_visuals, ui::panels).chain());
    if args.home && !unattended {
        app.add_systems(Last, rest);
        if !args.software {
            app.add_systems(Startup, need_graphics);
        }
    }
    if let Some(c) = capture {
        app.insert_resource(c).add_systems(Update, capture::run_capture.after(scene::draw_edges));
    }
    app.run()
}

fn load_fonts(mut set: ResMut<FontSet>, mut fonts: ResMut<Assets<Font>>) {
    set.display = fonts.add(Font::from_bytes(DISPLAY.to_vec()));
    set.text = fonts.add(Font::from_bytes(TEXT.to_vec()));
    set.semi = fonts.add(Font::from_bytes(SEMI.to_vec()));
}

/// The camera that draws the starfield, as opposed to the panels' overlay.
#[derive(Component)]
struct SkyCamera;

/// The default theme's tonemapper and bloom on the starfield camera, set again when the theme switches.
fn apply_render(mut commands: Commands, themes: Res<Themes>, cam: Query<Entity, With<SkyCamera>>, mut seen: Local<Option<u32>>) {
    if *seen == Some(themes.epoch) {
        return;
    }
    let Ok(e) = cam.single() else { return };
    let r = themes.sky.render;
    let mut ec = commands.entity(e);
    ec.insert(match r.tonemapping {
        atlas_theme::Tonemap::TonyMcMapface => Tonemapping::TonyMcMapface,
        atlas_theme::Tonemap::None => Tonemapping::None,
    });
    if r.bloom > 0.0 {
        // only HDR highlights (stars, held rings) bloom; text stays below the threshold
        ec.insert(Bloom {
            intensity: r.bloom,
            prefilter: BloomPrefilter { threshold: 1.0, threshold_softness: 0.4 },
            composite_mode: BloomCompositeMode::Additive,
            ..Bloom::NATURAL
        });
    } else {
        ec.remove::<Bloom>();
    }
    *seen = Some(themes.epoch);
}

fn setup_camera(mut commands: Commands, mut store: ResMut<GizmoConfigStore>, mut egui: ResMut<EguiGlobalSettings>) {
    // The panels draw on their own overlay camera: bevy_egui's 2D pass runs before the HDR
    // post-processing chain, which drops its output when bloom is on.
    egui.auto_create_primary_context = false;
    commands.spawn((
        Camera2d,
        Camera { order: 1, clear_color: ClearColorConfig::None, ..default() },
        RenderLayers::layer(31),
        PrimaryEguiContext,
    ));
    // tonemapping and bloom come from the theme, set by apply_render
    commands.spawn((Camera2d, bevy::camera::Hdr, Tonemapping::None, DebandDither::Enabled, SkyCamera));
    let (cfg, _) = store.config_mut::<DefaultGizmoConfigGroup>();
    cfg.line.width = 1.4;
}
