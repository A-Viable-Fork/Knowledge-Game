// Role: unattended runs: `--screenshot` renders one settled frame to a PNG and exits; `--sweep` is
//   the text spike, sweeping the zoom across every level and back while logging font atlas memory,
//   frame time and text relayouts per frame, saving sample frames, then exiting.
// Contract: writes only the paths given on the command line (sweep frames go beside the CSV).
// Invariant: the app exits after the run, so it can run headless in CI: with 1 and a sentence when a
//   picture was not taken or not written, otherwise with 0.

use crate::scene::{RunSamples, Spawned, TextStats};
use crate::state::*;
use atlas_core::layout::SZ;
use atlas_core::zoom;
use bevy::prelude::*;
use bevy::render::view::screenshot::{Screenshot, ScreenshotCaptured};
use bevy::text::FontAtlasSet;
use std::io::Write;
use std::path::PathBuf;
use std::time::Instant;

pub enum Mode {
    Shot(PathBuf),
    Sweep { csv: PathBuf, rows: Vec<String>, plan: Vec<Step>, target: Cam },
}

#[derive(Clone, Copy)]
pub enum Step {
    Zoom(f32),
    Hold(f32, u8),
    Shoot(u8),
}

#[derive(Resource)]
pub struct Capture {
    pub mode: Mode,
    pub frame: u32,
    pub step: usize,
    pub pending: u32,
    pub exit_in: Option<u32>,
}

/// Pictures taken so far, and why the first one that was not written failed.
#[derive(Resource, Default)]
pub struct Shots {
    pub taken: u32,
    pub failed: Option<String>,
}

#[derive(Resource, Default)]
pub struct FrameClock {
    pub start: Option<Instant>,
    pub last_ms: f32,
    pub post: Option<Instant>,
    pub post_ms: f32,
}

pub fn clock_start(mut c: ResMut<FrameClock>) {
    c.start = Some(Instant::now());
}

pub fn post_start(mut c: ResMut<FrameClock>) {
    c.post = Some(Instant::now());
}

pub fn post_end(mut c: ResMut<FrameClock>) {
    if let Some(s) = c.post.take() {
        c.post_ms = s.elapsed().as_secs_f32() * 1000.0;
    }
}

pub fn clock_end(mut c: ResMut<FrameClock>) {
    if let Some(s) = c.start.take() {
        c.last_ms = s.elapsed().as_secs_f32() * 1000.0;
    }
}

/// The sweep plan: geometric zoom in from the overview to deep level 4, holding to shoot each level
/// at a readable size, then back out, so atlas growth and reuse both show.
pub fn sweep_plan() -> Vec<Step> {
    let (k0, k1, n) = (0.3f32, 240.0f32, 360usize);
    let mut v = Vec::new();
    let shoot_at: Vec<f32> = (0..5).map(|l| 20.0 / SZ[l]).collect();
    let mut next_shot = 0;
    for i in 0..=n {
        let k = k0 * (k1 / k0).powf(i as f32 / n as f32);
        if next_shot < shoot_at.len() && k >= shoot_at[next_shot] {
            v.push(Step::Hold(shoot_at[next_shot], 4));
            v.push(Step::Shoot(next_shot as u8));
            next_shot += 1;
        }
        v.push(Step::Zoom(k));
    }
    for i in (0..=n).rev() {
        v.push(Step::Zoom(k0 * (k1 / k0).powf(i as f32 / n as f32)));
    }
    v
}

/// Bevy's own `save_to_disk` only logs a picture it could not write, so this saves it and keeps the reason.
fn shoot(commands: &mut Commands, path: PathBuf) {
    commands.spawn(Screenshot::primary_window()).observe(move |shot: On<ScreenshotCaptured>, mut shots: ResMut<Shots>| {
        let saved = match shot.image.clone().try_into_dynamic() {
            // without the alpha channel, which carries brightness when HDR is on
            Ok(picture) => picture.to_rgb8().save(&path).map_err(|e| e.to_string()),
            Err(e) => Err(e.to_string()),
        };
        if let Err(e) = saved {
            shots.failed.get_or_insert(format!("the picture could not be written to {}: {e}", path.display()));
        }
        shots.taken += 1;
    });
}

#[allow(clippy::too_many_arguments)]
pub fn run_capture(
    mut commands: Commands,
    mut cap: ResMut<Capture>,
    mut cam: ResMut<Cam>,
    flight: Res<Flight>,
    spawned: Res<Spawned>,
    atlas: Res<AtlasRes>,
    shots: Res<Shots>,
    set: Res<FontAtlasSet>,
    images: Res<Assets<Image>>,
    stats: Res<TextStats>,
    clock: Res<FrameClock>,
    time: Res<Time<Real>>,
    mut exit: MessageWriter<AppExit>,
    samples: Res<RunSamples>,
) {
    cap.frame += 1;
    if let Some(why) = &shots.failed {
        eprintln!("atlas: {why}");
        exit.write(AppExit::from_code(1));
        return;
    }
    if let Some(n) = cap.exit_in {
        if n == 0 {
            exit.write(AppExit::Success);
        } else {
            cap.exit_in = Some(n - 1);
        }
        return;
    }
    let settled = spawned.0 == atlas.0.galaxies.len() && flight.0.is_none() && cap.frame > 30;
    let frame = cap.frame;
    let step_i = cap.step;
    let pending = cap.pending;
    let (mut step, mut pend, mut exit_in) = (cap.step, cap.pending, cap.exit_in);
    let cap = &mut *cap;
    match &mut cap.mode {
        Mode::Shot(path) => {
            if pending == 0 && settled {
                shoot(&mut commands, path.clone());
                pend = 1;
            } else if pending == 1 && shots.taken >= 1 {
                exit_in = Some(3);
            } else if frame > 2000 {
                eprintln!("atlas: no picture was taken: the view never came to rest");
                exit.write(AppExit::error());
            }
        }
        Mode::Sweep { csv, rows, plan, target } => {
            if !settled {
                return;
            }
            let atlases: usize = set.values().map(|v| v.len()).sum();
            let bytes = set.total_bytes(&images);
            rows.push(format!(
                "{frame},{:.4},{},{:.2},{:.2},{:.2},{},{},{},{},{},{:.4}",
                cam.k,
                zoom::depth(cam.k),
                time.delta_secs() * 1000.0,
                clock.last_ms,
                clock.post_ms,
                set.len(),
                atlases,
                bytes,
                stats.visible,
                stats.relayouts,
                stats.max_drift_em
            ));
            let tgt = *target;
            let set_k = |cam: &mut Cam, k: f32| {
                *cam = Cam::new(tgt.x, tgt.y, k);
            };
            if step_i >= plan.len() {
                let mut f = std::fs::File::create(&*csv).expect("create sweep csv");
                writeln!(f, "frame,k,depth,frame_ms,main_ms,post_ms,atlas_keys,atlas_textures,atlas_bytes,visible_runs,relayouts,max_drift_em").unwrap();
                for r in rows.iter() {
                    writeln!(f, "{r}").unwrap();
                }
                if let Some(v) = samples.0.as_ref() {
                    let mut f = std::fs::File::create(csv.with_file_name("runs.csv")).expect("create runs csv");
                    writeln!(f, "galaxy,run,q,layout_w,rendered_w").unwrap();
                    for (g, r, q, lw, rw) in v {
                        writeln!(f, "{g},{r},{q:.3},{lw:.5},{rw:.5}").unwrap();
                    }
                }
                info!("sweep written to {}", csv.display());
                exit_in = Some(3);
            } else {
            match plan[step_i] {
                Step::Zoom(k) => {
                    set_k(&mut cam, k);
                    step += 1;
                }
                Step::Hold(k, n) => {
                    set_k(&mut cam, k);
                    if pending >= n as u32 {
                        pend = 0;
                        step += 1;
                    } else {
                        pend += 1;
                    }
                }
                Step::Shoot(l) => {
                    if pending == 0 {
                        let p = csv.with_file_name(format!("sweep-level{l}.png"));
                        shoot(&mut commands, p);
                        pend = 1;
                    } else if shots.taken > l as u32 {
                        pend = 0;
                        step += 1;
                    }
                }
            }
            }
        }
    }
    cap.step = step;
    cap.pending = pend;
    cap.exit_in = exit_in;
}
