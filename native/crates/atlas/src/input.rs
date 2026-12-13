// Role: camera input and motion: cursor-centred wheel zoom, touchpad pinch, drag to pan, click to
//   open a claim or fly one level deeper, keyboard zoom and pan, camera flights, dropped files.
// Contract: reads window input only when the pointer is not over a panel; writes `Cam`, `Flight`
//   and `Ui.focus`; a dropped file is loaded through `FileSource` and reported in `Ui.notices`.
// Invariant: with reduced motion every flight is a cut.

use crate::io::FileSource;
use crate::state::*;
use atlas_core::KernelSource;
use atlas_core::layout::SZ;
use atlas_core::world::ClaimKey;
use atlas_core::zoom;
use bevy::input::gestures::PinchGesture;
use bevy::input::mouse::{MouseScrollUnit, MouseWheel};
use bevy::prelude::*;
use bevy::window::{FileDragAndDrop, PrimaryWindow};
use bevy_egui::input::EguiWantsInput;

#[derive(Resource, Default)]
pub struct Drag {
    pub down: Option<Vec2>,
    pub last: Option<Vec2>,
    pub moved: f32,
}

pub fn fly(flight: &mut Flight, cam: &mut Cam, ui: &Ui, time: &Time, to: Cam, dur: f32) {
    if ui.reduced_motion {
        *cam = to;
        flight.0 = None;
    } else {
        flight.0 = Some(FlightState { from: *cam, to, t0: time.elapsed_secs(), dur });
    }
}

pub fn advance_flight(mut flight: ResMut<Flight>, mut cam: ResMut<Cam>, time: Res<Time>) {
    if let Some(f) = flight.0 {
        let p = ((time.elapsed_secs() - f.t0) / f.dur).clamp(0.0, 1.0);
        let (x, y, k) = zoom::flight((f.from.x, f.from.y, f.from.k), (f.to.x, f.to.y, f.to.k), p);
        *cam = Cam::new(x, y, k);
        if p >= 1.0 {
            flight.0 = None;
        }
    }
}

/// Keep the camera near content (U8): once no flight is under way, pull the camera back so the view
/// always overlaps the essays visible in this mode (`atlas_core::camera::clamp_pan`).
pub fn keep_near_content(atlas: Res<AtlasRes>, ui: Res<Ui>, vp: Res<Viewport>, flight: Res<Flight>, mut cam: ResMut<Cam>) {
    if flight.0.is_some() {
        return;
    }
    let c = atlas_core::camera::clamp_pan(&atlas.0, ui.os, &cam, &vp);
    if c != cam.0 {
        cam.0 = c;
    }
}

pub fn sync_viewport(windows: Query<&Window, With<PrimaryWindow>>, mut vp: ResMut<Viewport>) {
    if let Ok(w) = windows.single() {
        vp.w = w.width();
        vp.h = w.height();
    }
}

pub fn apply_camera(cam: Res<Cam>, mut q: Query<(&mut Transform, &mut Projection), With<Camera2d>>) {
    for (mut tf, mut proj) in &mut q {
        tf.translation.x = cam.x;
        tf.translation.y = -cam.y;
        if let Projection::Orthographic(o) = proj.as_mut() {
            o.scale = 1.0 / cam.k;
        }
    }
}

/// Open the card for a claim (and remember the focus).
pub fn open(ui: &mut Ui, key: ClaimKey) {
    ui.focus = Some(key);
    ui.card_open = true;
}

/// Fly so that a claim is read at `level`, inside the free area and clear of the card.
pub fn go_to_claim(atlas: &AtlasRes, ui: &Ui, vp: &Viewport, key: ClaimKey, level: usize) -> Option<Cam> {
    atlas_core::camera::view_for_claim(&atlas.0, key, level, vp, ui.card_open).map(Cam)
}

/// Topmost clickable claim under a screen point.
pub fn pick(atlas: &AtlasRes, cam: &Cam, vp: &Viewport, ui: &Ui, s: Vec2) -> Option<ClaimKey> {
    let a = &atlas.0;
    let (px, py) = cam.to_page(vp, s);
    let mut best: Option<(f32, ClaimKey)> = None;
    for (gi, g) in a.galaxies.iter().enumerate() {
        if !a.live(gi, ui.os) {
            continue;
        }
        let (cx, cy) = g.center;
        for (si, st) in g.layout.stars.iter().enumerate() {
            let _ = si;
            let key = ClaimKey { galaxy: gi, claim: st.claim };
            if !a.shown(key, ui.os) {
                continue;
            }
            let d = cam.to_screen(vp, cx + st.x, cy + st.y).distance(s);
            if d <= 10.0 && best.is_none_or(|b| d < b.0) {
                best = Some((d, key));
            }
        }
        for (level, r, ci) in &g.layout.hits {
            if zoom::alpha(*level as usize, cam.k) < 0.5 {
                continue;
            }
            let key = ClaimKey { galaxy: gi, claim: *ci };
            if a.shown(key, ui.os) && r.contains(px - cx, py - cy) && best.is_none() {
                best = Some((11.0, key));
            }
        }
    }
    best.map(|b| b.1)
}

#[allow(clippy::too_many_arguments)]
pub fn camera_input(
    mut wheel: MessageReader<MouseWheel>,
    mut pinch: MessageReader<PinchGesture>,
    mut drops: MessageReader<FileDragAndDrop>,
    buttons: Res<ButtonInput<MouseButton>>,
    keys: Res<ButtonInput<KeyCode>>,
    windows: Query<&Window, With<PrimaryWindow>>,
    egui: Option<Res<EguiWantsInput>>,
    vp: Res<Viewport>,
    time: Res<Time>,
    mut cam: ResMut<Cam>,
    mut flight: ResMut<Flight>,
    mut ui: ResMut<Ui>,
    mut drag: ResMut<Drag>,
    mut atlas: ResMut<AtlasRes>,
    fonts: Res<FontSet>,
) {
    // This machine owns its input. Leave the essay camera and any open card alone.
    if ui.machine.is_some() {
        *drag = Drag::default();
        wheel.clear();
        pinch.clear();
        drops.clear();
        return;
    }
    for d in drops.read() {
        if let FileDragAndDrop::DroppedFile { path_buf, .. } = d {
            for (name, text) in FileSource(path_buf.clone()).list() {
                if crate::io::is_standing(&name) {
                    match text.and_then(|t| atlas.0.add_standing(&name, &t)) {
                        Ok(()) => ui.notices.push(format!("Holding {name} for its kernel")),
                        Err(e) => ui.notices.push(format!("Skipped {name}: {e}")),
                    }
                    continue;
                }
                let r = text.and_then(|t| atlas.0.add(&name, &t, &fonts.measure));
                match r {
                    Ok(gi) => {
                        let g = &atlas.0.galaxies[gi];
                        ui.notices.push(format!("Loaded {name} ({} claims, {} warnings)", g.kernel.claims.len(), g.warnings.len()));
                        let to = view_for(&atlas.0, gi, 0, 1, &vp, ui.card_open);
                        fly(&mut flight, &mut cam, &ui, &time, to, 1.4);
                    }
                    Err(e) => ui.notices.push(format!("Skipped {name}: {e}")),
                }
            }
        }
    }
    let over_ui = egui.as_ref().is_some_and(|e| e.wants_any_pointer_input());
    let Ok(win) = windows.single() else { return };
    let cursor = win.cursor_position();

    if !egui.as_ref().is_some_and(|e| e.wants_any_keyboard_input()) {
        let step = 60.0 / cam.k;
        let center = Vec2::new(vp.w / 2.0, vp.h / 2.0);
        let mut moved = false;
        if keys.pressed(KeyCode::ArrowLeft) { cam.x -= step * 0.2; moved = true; }
        if keys.pressed(KeyCode::ArrowRight) { cam.x += step * 0.2; moved = true; }
        if keys.pressed(KeyCode::ArrowUp) { cam.y -= step * 0.2; moved = true; }
        if keys.pressed(KeyCode::ArrowDown) { cam.y += step * 0.2; moved = true; }
        if keys.just_pressed(KeyCode::Equal) || keys.just_pressed(KeyCode::NumpadAdd) { cam.zoom_at(&vp, center, 1.4); moved = true; }
        if keys.just_pressed(KeyCode::Minus) || keys.just_pressed(KeyCode::NumpadSubtract) { cam.zoom_at(&vp, center, 1.0 / 1.4); moved = true; }
        if keys.just_pressed(KeyCode::Escape) {
            if ui.palette {
                ui.palette = false;
            } else {
                ui.card_open = false;
                ui.focus = None;
            }
        }
        // the map's shortcuts, from the one command table the palette shows
        for (code, c) in [(KeyCode::KeyP, 'P'), (KeyCode::KeyM, 'M'), (KeyCode::Slash, '/'), (KeyCode::KeyC, 'C'), (KeyCode::KeyU, 'U'), (KeyCode::KeyT, 'T')] {
            if keys.just_pressed(code)
                && let Some(cmd) = atlas_core::commands::for_key(c)
            {
                run(&mut ui, cmd);
            }
        }
        if moved {
            flight.0 = None;
        }
    }

    let ctrl = keys.pressed(KeyCode::ControlLeft) || keys.pressed(KeyCode::ControlRight);
    for w in wheel.read() {
        if over_ui {
            continue;
        }
        let Some(c) = cursor else { continue };
        let px = match w.unit {
            MouseScrollUnit::Line => w.y * 100.0,
            MouseScrollUnit::Pixel => w.y,
        };
        let rate = if ctrl { 0.012 } else { 0.0022 };
        cam.zoom_at(&vp, c, (px * rate).exp());
        flight.0 = None;
    }
    for p in pinch.read() {
        if over_ui {
            continue;
        }
        let c = cursor.unwrap_or(Vec2::new(vp.w / 2.0, vp.h / 2.0));
        cam.zoom_at(&vp, c, (p.0).exp());
        flight.0 = None;
    }

    if buttons.just_pressed(MouseButton::Left) && !over_ui {
        drag.down = cursor;
        drag.last = cursor;
        drag.moved = 0.0;
        flight.0 = None;
    }
    if buttons.pressed(MouseButton::Left) && drag.down.is_some() {
        if let (Some(c), Some(l)) = (cursor, drag.last) {
            let d = c - l;
            drag.moved += d.x.abs() + d.y.abs();
            cam.x -= d.x / cam.k;
            cam.y -= d.y / cam.k;
            drag.last = Some(c);
        }
    }
    if buttons.just_released(MouseButton::Left) && drag.down.is_some() {
        drag.down = None;
        if drag.moved <= 6.0 {
            if let Some(c) = cursor {
                click(c, &atlas, &mut cam, &vp, &mut ui, &mut flight, &time);
            }
        }
    }
}

fn click(c: Vec2, atlas: &AtlasRes, cam: &mut Cam, vp: &Viewport, ui: &mut Ui, flight: &mut Flight, time: &Time) {
    if let Some(key) = pick(atlas, cam, vp, ui, c) {
        open(ui, key);
        // the card must not land on the claim just picked: move only when it would
        let level = zoom::depth(cam.k).max(3);
        let covered = atlas_core::camera::claim_rect(&atlas.0, key, level, cam, vp).is_some_and(|r| r.intersects(&atlas_core::camera::card_rect(vp)));
        if covered {
            if let Some(to) = go_to_claim(atlas, ui, vp, key, level) {
                fly(flight, cam, ui, time, to, 0.6);
            }
        }
        return;
    }
    let a = &atlas.0;
    let l = zoom::depth(cam.k);
    if l >= 4 {
        return;
    }
    let (px, py) = cam.to_page(vp, c);
    if l == 0 {
        let best = (0..a.galaxies.len()).filter(|&g| a.live(g, ui.os)).min_by(|&i, &j| {
            let d = |g: usize| (a.galaxies[g].center.0 - px).powi(2) + (a.galaxies[g].center.1 - py).powi(2);
            d(i).total_cmp(&d(j))
        });
        if let Some(gi) = best {
            let to = view_for(a, gi, 0, 1, vp, ui.card_open);
            fly(flight, cam, ui, time, to, 1.0);
        }
        return;
    }
    let mut best: Option<(f32, usize, usize)> = None;
    for (gi, g) in a.galaxies.iter().enumerate() {
        if !a.live(gi, ui.os) {
            continue;
        }
        for (pi, p) in g.layout.parts.iter().enumerate() {
            let d = (g.center.0 + p.x + 2.0 * SZ[1] - px).powi(2) + (g.center.1 + p.top - py).powi(2);
            if best.is_none_or(|b| d < b.0) {
                best = Some((d, gi, pi));
            }
        }
    }
    if let Some((_, gi, pi)) = best {
        let to = view_for(a, gi, pi, l + 1, vp, ui.card_open);
        fly(flight, cam, ui, time, to, 1.0);
    }
}
