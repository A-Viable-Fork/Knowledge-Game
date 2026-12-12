// Role: puts each galaxy on screen and keeps it current every frame: text runs rasterized at their
//   quantized on-screen size, claim stars sized by what rests on them, galaxy glow and arm dust,
//   the background dust field, and support lines.
// Contract: `spawn_galaxies` spawns entities for galaxies added to the atlas since its last run;
//   the update systems read the camera, mode, lenses and focus and write only visual state
//   (visibility, colour, raster size, transform scale).
// Invariant: no system here moves a node: a run or star's page position is set once at spawn from
//   the layout and only its scale changes afterwards.

use crate::state::*;
use atlas_core::kernel::Glyph;
use atlas_core::state::claim_state;
use atlas_theme::{Shape, StarInput, ornament};
use std::collections::BTreeMap;
use atlas_core::layout::{Face, LH, Lcg, Role, SZ};
use atlas_core::world::ClaimKey;
use atlas_core::zoom::{self, smoothstep};
use bevy::asset::RenderAssetUsages;
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
use bevy::sprite::Anchor;
use bevy::text::{FontSize, FontWeight, TextLayout, TextLayoutInfo};

/// Largest raster size for a run; beyond it the glyphs are magnified (only at extreme zoom).
pub const MAX_RASTER: f32 = 160.0;
/// Below this on-screen size a run is not drawn (the mock's cut-off).
pub const MIN_PX: f32 = 5.0;

#[derive(Component)]
pub struct RunText {
    pub galaxy: usize,
    pub run: usize,
    pub q: f32,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum StarLayer {
    Glow,
    Core,
    Held,
    Focus,
}

#[derive(Component)]
pub struct StarSprite {
    pub key: ClaimKey,
    pub layer: StarLayer,
    pub phase: f32,
    pub weight: f32,
}

#[derive(Component)]
pub struct ArmDust {
    pub galaxy: usize,
    pub bright: f32,
}

#[derive(Component)]
pub struct GalaxyGlow {
    pub galaxy: usize,
    pub base_alpha: f32,
}

#[derive(Component)]
pub struct BgDust {
    pub layer: u8,
    pub base: Vec2,
    pub bright: f32,
}

#[derive(Resource)]
pub struct Textures {
    pub glow: Handle<Image>,
    /// one texture per star shape; the disc also draws dust and the background field
    pub shapes: BTreeMap<Shape, Handle<Image>>,
}

impl Textures {
    pub fn shape(&self, s: Shape) -> &Handle<Image> {
        &self.shapes[&s]
    }
}

/// Galaxies already spawned.
#[derive(Resource, Default)]
pub struct Spawned(pub usize);

/// Per-frame text statistics, read by the sweep.
#[derive(Resource, Default, Clone, Copy)]
pub struct TextStats {
    pub visible: u32,
    pub relayouts: u32,
    /// largest gap, in ems, between a visible run's rendered width and its laid-out width
    pub max_drift_em: f32,
}

/// Per-run width samples for the spike: (galaxy, run, raster size, laid-out width, rendered width)
/// in world units, filled only during `--sweep`.
#[derive(Resource, Default)]
pub struct RunSamples(pub Option<Vec<(usize, usize, f32, f32, f32)>>);

fn tex(images: &mut Assets<Image>, f: impl Fn(f32, f32) -> f32) -> Handle<Image> {
    let n = 128u32;
    let mut data = Vec::with_capacity((n * n * 4) as usize);
    for y in 0..n {
        for x in 0..n {
            let dx = (x as f32 + 0.5) / n as f32 * 2.0 - 1.0;
            let dy = (y as f32 + 0.5) / n as f32 * 2.0 - 1.0;
            let a = f(dx, dy).clamp(0.0, 1.0);
            data.extend_from_slice(&[255, 255, 255, (a * 255.0) as u8]);
        }
    }
    images.add(Image::new(
        Extent3d { width: n, height: n, depth_or_array_layers: 1 },
        TextureDimension::D2,
        data,
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::RENDER_WORLD,
    ))
}

pub fn make_textures(mut commands: Commands, mut images: ResMut<Assets<Image>>) {
    let glow = tex(&mut images, |dx, dy| (1.0 - (dx * dx + dy * dy).sqrt()).max(0.0).powf(2.2));
    let shapes = Shape::ALL.iter().map(|s| (*s, tex(&mut images, |dx, dy| s.alpha(dx, dy)))).collect();
    commands.insert_resource(Textures { glow, shapes });
}

pub fn spawn_background(mut commands: Commands, tx: Res<Textures>) {
    let mut rng = Lcg::from_str("background");
    for layer in 0..3u8 {
        for _ in 0..380 {
            let base = Vec2::new(rng.next() * 3000.0 - 1500.0, rng.next() * 2200.0 - 1100.0);
            let bright = rng.next();
            commands.spawn((
                Sprite { image: tx.shape(Shape::Disc).clone(), color: Color::NONE, custom_size: Some(Vec2::splat(1.0)), ..default() },
                Transform::from_xyz(0.0, 0.0, -50.0 + layer as f32),
                BgDust { layer, base, bright },
            ));
        }
    }
}

/// Resolve a theme for every galaxy added since the last frame, before it is spawned.
pub fn resolve_themes(atlas: Res<AtlasRes>, mut themes: ResMut<Themes>, mut ui: ResMut<Ui>) {
    if themes.per_galaxy.len() < atlas.0.galaxies.len() {
        let notes = themes.catch_up(&atlas.0);
        ui.notices.extend(notes);
    }
}

pub fn spawn_galaxies(mut commands: Commands, atlas: Res<AtlasRes>, themes: Res<Themes>, fonts: Res<FontSet>, tx: Res<Textures>, mut spawned: ResMut<Spawned>) {
    let a = &atlas.0;
    for gi in spawned.0..a.galaxies.len() {
        let g = &a.galaxies[gi];
        let th = themes.of(gi);
        let (cx, cy) = g.center;
        let r = g.layout.radius;
        // soft core glow and arms
        commands.spawn((
            Sprite { image: tx.glow.clone(), color: col(th.glow.core).with_alpha(0.0), custom_size: Some(Vec2::splat(r * 3.2)), ..default() },
            Transform::from_xyz(cx, -cy, -40.0),
            GalaxyGlow { galaxy: gi, base_alpha: th.glow.core_alpha },
        ));
        for p in &g.layout.parts {
            let (tx_, ty_) = (p.x + 45.0, p.y + 10.0);
            for s in 1..=7 {
                let t = s as f32 / 8.0;
                // bend the arm a little, like a spiral
                let bend = 0.35 * (1.0 - t) * t;
                let (bx, by) = (tx_ * t - ty_ * bend, ty_ * t + tx_ * bend);
                commands.spawn((
                    Sprite { image: tx.glow.clone(), color: col(th.glow.arm).with_alpha(0.0), custom_size: Some(Vec2::splat(r * (0.75 - 0.4 * t))), ..default() },
                    Transform::from_xyz(cx + bx, -(cy + by), -39.0),
                    GalaxyGlow { galaxy: gi, base_alpha: th.glow.arm_alpha },
                ));
            }
        }
        let dust = ornament::by_name(&th.ornament).map(|f| f(&g.layout, &g.kernel.document.id)).unwrap_or_default();
        for d in &dust {
            commands.spawn((
                Sprite { image: tx.shape(Shape::Disc).clone(), color: col(th.glow.dust).with_alpha(0.0), custom_size: Some(Vec2::splat(1.0)), ..default() },
                Transform::from_xyz(cx + d[0], -(cy + d[1]), -30.0),
                ArmDust { galaxy: gi, bright: d[2] },
            ));
        }
        // text runs
        for (ri, run) in g.layout.runs.iter().enumerate() {
            let (font, weight) = match run.face {
                Face::Display => (fonts.display.clone(), FontWeight(800)),
                Face::Text => (fonts.text.clone(), FontWeight(400)),
                Face::TextSemi => (fonts.semi.clone(), FontWeight(600)),
            };
            commands.spawn((
                Text2d::new(run.text.clone()),
                TextFont { font: font.into(), font_size: FontSize::Px(12.0), weight, ..default() },
                TextColor(col(th.text.ink)),
                TextLayout::no_wrap(),
                Anchor::TOP_LEFT,
                Transform::from_xyz(cx + run.x, -(cy + run.y), 10.0 + run.level as f32 * 0.1),
                Visibility::Hidden,
                RunText { galaxy: gi, run: ri, q: 0.0 },
            ));
        }
        // stars
        let mut rng = Lcg::from_str(&g.kernel.document.id);
        for s in &g.layout.stars {
            let key = ClaimKey { galaxy: gi, claim: s.claim };
            let weight = a.support_weight(key) as f32;
            let phase = rng.next() * std::f32::consts::TAU;
            let pos = Vec3::new(cx + s.x, -(cy + s.y), 0.0);
            let input = StarInput { state: claim_state(a.claim(key)), held: a.claim(key).held };
            let layers = [
                (StarLayer::Glow, &tx.glow, 5.0),
                (StarLayer::Core, tx.shape(th.star(input).shape), 6.0),
                (StarLayer::Held, tx.shape(th.states.held.shape), 7.0),
                (StarLayer::Focus, tx.shape(Shape::Ring), 7.5),
            ];
            for (layer, img, z) in layers {
                commands.spawn((
                    Sprite { image: img.clone(), custom_size: Some(Vec2::ONE), ..default() },
                    Transform::from_translation(pos.with_z(z)),
                    Visibility::Hidden,
                    StarSprite { key, layer, phase, weight },
                ));
            }
        }
    }
    spawned.0 = a.galaxies.len();
}

fn overlaps(r: (f32, f32, f32, f32), x: f32, y: f32, w: f32, h: f32) -> bool {
    x <= r.2 && x + w >= r.0 && y <= r.3 && y + h >= r.1
}

pub fn update_text(
    atlas: Res<AtlasRes>,
    themes: Res<Themes>,
    cam: Res<Cam>,
    vp: Res<Viewport>,
    ui: Res<Ui>,
    mut stats: ResMut<TextStats>,
    mut samples: ResMut<RunSamples>,
    mut q: Query<(&mut RunText, &mut TextFont, &mut Transform, &mut TextColor, &mut Visibility, &TextLayoutInfo)>,
) {
    let a = &atlas.0;
    let k = cam.k;
    let alphas: Vec<f32> = (0..5).map(|l| zoom::alpha(l, k)).collect();
    let view = cam.view_rect(&vp);
    let margin = 40.0 / k;
    let view = (view.0 - margin, view.1 - margin, view.2 + margin, view.3 + margin);
    let mut st = TextStats::default();
    for (mut rt, mut font, mut tf, mut color, mut vis, info) in &mut q {
        let g = &a.galaxies[rt.galaxy];
        let run = &g.layout.runs[rt.run];
        let mut al = alphas[run.level as usize];
        if run.role == Role::Thesis {
            al *= smoothstep(0.3, 0.5, k);
        }
        let px = run.size * k;
        let (cx, cy) = g.center;
        // public mode never shows a killed claim, not even as dimmed words in the full text
        let killed_hidden = !ui.os
            && match run.role {
                Role::Claim(ci) | Role::Meta(ci) => g.kernel.claims[ci].glyph == Glyph::Killed,
                _ => false,
            };
        let on = !killed_hidden && a.live(rt.galaxy, ui.os) && al > 0.01 && px >= MIN_PX && overlaps(view, cx + run.x, cy + run.y, run.w, run.size * LH);
        if !on {
            vis.set_if_neq(Visibility::Hidden);
            continue;
        }
        vis.set_if_neq(Visibility::Inherited);
        st.visible += 1;
        let qz = zoom::quantize_with(px, ui.quant_step).min(MAX_RASTER);
        if (qz - rt.q).abs() > 1e-4 {
            font.font_size = FontSize::Px(qz);
            tf.scale = Vec3::new(run.size / qz, run.size / qz, 1.0);
            rt.q = qz;
            st.relayouts += 1;
        } else if info.scale_factor > 0.0 && info.size.x > 0.0 {
            // laid out last frame at this raster size: compare with the fixed layout
            let world_w = info.size.x / info.scale_factor * run.size / qz;
            st.max_drift_em = st.max_drift_em.max((world_w - run.w).abs() / run.size);
            if let Some(v) = samples.0.as_mut() {
                v.push((rt.galaxy, rt.run, qz, run.w, world_w));
            }
        }
        let th = themes.of(rt.galaxy);
        let (c, m) = match run.role {
            Role::Title => (th.text.title, 1.0),
            Role::Thesis => (th.text.thesis, 1.0),
            Role::PartTitle | Role::Heading => (th.text.heading, 1.0),
            Role::Summary => (th.text.summary, 1.0),
            Role::Prose => (th.text.prose, 0.85),
            Role::Meta(_) => (th.text.meta, 0.8),
            Role::Claim(ci) => {
                let key = ClaimKey { galaxy: rt.galaxy, claim: ci };
                if a.shown(key, ui.os) {
                    let c = a.claim(key);
                    (if ui.focus == Some(key) { th.focus } else { th.star(StarInput { state: claim_state(c), held: c.held }).color }, 1.0)
                } else {
                    (th.text.prose, 0.4)
                }
            }
        };
        let want = col(c).with_alpha(al * m);
        if color.0 != want {
            color.0 = want;
        }
    }
    *stats = st;
}

pub fn update_stars(
    atlas: Res<AtlasRes>,
    themes: Res<Themes>,
    cam: Res<Cam>,
    vp: Res<Viewport>,
    ui: Res<Ui>,
    time: Res<Time>,
    mut q: Query<(&StarSprite, &mut Sprite, &mut Visibility, &Transform)>,
) {
    let a = &atlas.0;
    let k = cam.k;
    let t = time.elapsed_secs();
    let view = cam.view_rect(&vp);
    let margin = 60.0 / k;
    let r0 = (SZ[4] * 0.36 * k).clamp(1.6, 16.0);
    for (s, mut sp, mut vis, tf) in &mut q {
        let (x, y) = (tf.translation.x, -tf.translation.y);
        let shown = a.shown(s.key, ui.os);
        let onscreen = x > view.0 - margin && x < view.2 + margin && y > view.1 - margin && y < view.3 + margin;
        let focus = ui.focus == Some(s.key);
        let public_killed = !ui.os && a.claim(s.key).glyph == Glyph::Killed;
        let want = onscreen
            && !public_killed
            && a.live(s.key.galaxy, ui.os)
            && match s.layer {
                StarLayer::Held => ui.os && a.claim(s.key).held && shown,
                StarLayer::Focus => focus,
                _ => true,
            };
        if !want {
            vis.set_if_neq(Visibility::Hidden);
            continue;
        }
        vis.set_if_neq(Visibility::Inherited);
        let c = a.claim(s.key);
        let th = themes.of(s.key.galaxy);
        let amb = th.ambient(ui.reduced_motion);
        let r = r0 * (0.85 + 0.28 * s.weight.sqrt()).min(2.6) * if focus { 1.5 } else { 1.0 };
        let tw = (1.0 - amb.twinkle) + amb.twinkle * (t / 0.7 + s.phase).sin();
        let dim = if shown { 1.0 } else { 0.12 };
        let base = col(th.star(StarInput { state: claim_state(c), held: c.held }).color).to_linear();
        let (px, col) = match s.layer {
            StarLayer::Glow => (r * 8.0, LinearRgba { alpha: 0.5 * tw * dim, ..base * 1.6 }),
            StarLayer::Core => (r * 2.0, LinearRgba { alpha: tw * dim, ..base * 2.2 }),
            StarLayer::Held => {
                let pulse = (1.0 - amb.pulse) + amb.pulse * (t / 0.3).sin();
                ((r + 5.0) * 2.4, LinearRgba { alpha: pulse, ..col(th.states.held.color).to_linear() * 1.8 })
            }
            StarLayer::Focus => ((r + 3.0) * 2.4, LinearRgba { alpha: 1.0, ..col(th.focus).to_linear() * 1.5 }),
        };
        sp.custom_size = Some(Vec2::splat(px / k));
        sp.color = Color::LinearRgba(col);
    }
}

pub fn update_glow(
    atlas: Res<AtlasRes>,
    cam: Res<Cam>,
    ui: Res<Ui>,
    mut glows: Query<(&GalaxyGlow, &mut Sprite), Without<ArmDust>>,
    mut dust: Query<(&ArmDust, &mut Sprite, &mut Visibility), Without<GalaxyGlow>>,
) {
    let a = &atlas.0;
    let k = cam.k;
    // glows fade as you zoom into the text, so they never wash out reading
    let ga = 1.0 - smoothstep(4.0, 30.0, k);
    for (g, mut sp) in &mut glows {
        let al = if a.live(g.galaxy, ui.os) { g.base_alpha * ga } else { 0.0 };
        sp.color.set_alpha(al);
    }
    let da = 1.0 - smoothstep(3.0, 8.0, k);
    for (d, mut sp, mut vis) in &mut dust {
        if da <= 0.0 || !a.live(d.galaxy, ui.os) {
            vis.set_if_neq(Visibility::Hidden);
            continue;
        }
        vis.set_if_neq(Visibility::Inherited);
        sp.custom_size = Some(Vec2::splat(1.6 / k));
        sp.color.set_alpha(da * (0.15 + d.bright * 0.35));
    }
}

pub fn update_background(cam: Res<Cam>, vp: Res<Viewport>, ui: Res<Ui>, themes: Res<Themes>, time: Res<Time>, mut q: Query<(&BgDust, &mut Sprite, &mut Transform)>) {
    let amb = themes.sky.ambient(ui.reduced_motion);
    let star = col(themes.sky.sky.star_field);
    let t = time.elapsed_secs() * amb.drift;
    let (w, h) = (vp.w.max(1.0), vp.h.max(1.0));
    for (d, mut sp, mut tf) in &mut q {
        let f = [0.05, 0.12, 0.25][d.layer as usize];
        let drift = [1.5, 3.0, 5.0][d.layer as usize];
        let (px, py) = (cam.x * f * amb.parallax, cam.y * f * amb.parallax);
        let zoomp = 1.0 + amb.zoom_parallax * (d.layer as f32 + 1.0) * cam.k.max(0.01).ln();
        let sx = (d.base.x * zoomp - px + t * drift).rem_euclid(w + 200.0) - 100.0;
        let sy = (d.base.y * zoomp - py).rem_euclid(h + 200.0) - 100.0;
        let (wx, wy) = cam.to_page(&vp, Vec2::new(sx, sy));
        tf.translation.x = wx;
        tf.translation.y = -wy;
        let size = [1.0, 1.4, 2.0][d.layer as usize];
        sp.custom_size = Some(Vec2::splat(size / cam.k));
        sp.color = star.with_alpha(0.08 + d.bright * 0.22);
    }
}

/// Support lines: faint between all shown stars, bright for the focused claim.
pub fn draw_edges(atlas: Res<AtlasRes>, themes: Res<Themes>, cam: Res<Cam>, vp: Res<Viewport>, ui: Res<Ui>, mut gizmos: Gizmos) {
    let a = &atlas.0;
    let view = cam.view_rect(&vp);
    // intra-galaxy lines show while the stars spread out, and fade before the full text is
    // readable so they never cross a paragraph being read; bridges fade too
    let intra = smoothstep(1.5, 6.0, cam.k) * (1.0 - smoothstep(10.0, 24.0, cam.k));
    let bridge_a = 0.25 * (1.0 - 0.8 * smoothstep(10.0, 24.0, cam.k));
    let curve = |p: (f32, f32), q: (f32, f32)| -> Vec<Vec2> {
        let (ax, ay, bx, by) = (p.0, p.1, q.0, q.1);
        let (mx, my) = ((ax + bx) / 2.0 + (by - ay) * 0.25, (ay + by) / 2.0 - (bx - ax) * 0.25);
        (0..=16)
            .map(|i| {
                let t = i as f32 / 16.0;
                let u = 1.0 - t;
                let x = u * u * ax + 2.0 * u * t * mx + t * t * bx;
                let y = u * u * ay + 2.0 * u * t * my + t * t * by;
                Vec2::new(x, -y)
            })
            .collect()
    };
    for (gi, per) in a.up.iter().enumerate() {
        for (ci, ups) in per.iter().enumerate() {
            let from = ClaimKey { galaxy: gi, claim: ci };
            for &to in ups {
                if !a.shown(from, ui.os) || !a.shown(to, ui.os) {
                    continue;
                }
                let (Some(p), Some(q)) = (a.star_pos(from), a.star_pos(to)) else { continue };
                if p.0.max(q.0) < view.0 || p.0.min(q.0) > view.2 || p.1.max(q.1) < view.1 || p.1.min(q.1) > view.3 {
                    continue;
                }
                let focused = ui.focus == Some(from) || ui.focus == Some(to);
                let bridge = from.galaxy != to.galaxy;
                let al = if focused { 0.9 } else if bridge { bridge_a } else { 0.14 * intra };
                if al < 0.01 {
                    continue;
                }
                let e = &themes.of(from.galaxy).edges;
                let c = if focused && ui.focus == Some(to) {
                    e.focused
                } else if focused && a.claim(to).weak {
                    e.weak
                } else {
                    e.line
                };
                gizmos.linestrip_2d(curve(p, q), col(c).with_alpha(al));
            }
        }
    }
}
