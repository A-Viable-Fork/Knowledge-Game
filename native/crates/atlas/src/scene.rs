// Role: puts each galaxy on screen and keeps it current every frame: text runs rasterized at their
//   quantized on-screen size, claim stars sized by what rests on them, galaxy glow and arm dust,
//   the background dust field, and support lines.
// Contract: `spawn_galaxies` spawns entities for galaxies added to the atlas since its last run;
//   the update systems read the camera, mode, lenses and focus and write only visual state
//   (visibility, colour, raster size, transform scale).
// Invariant: no system here moves a node: a run or star's page position is set once at spawn from
//   the layout and only its scale changes afterwards.

use crate::state::*;
use atlas_core::state::claim_state;
use atlas_theme::glow::{self, GlowKind};
use atlas_theme::support::{self, Strand};
use atlas_theme::conformance::{lin, over};
use atlas_theme::islands::{Islands, islands, province_colours};
use atlas_theme::land_mesh::{land_mesh, strips};
use atlas_theme::{Shape, StarInput, marks, ornament};
use std::collections::BTreeMap;
use atlas_core::layout::{Face, LH, Lcg, Role};
use atlas_core::world::ClaimKey;
use atlas_core::zoom::{self, smoothstep};
use bevy::asset::RenderAssetUsages;
use bevy::camera::visibility::NoFrustumCulling;
use bevy::mesh::{Indices, PrimitiveTopology};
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
    let glow = tex(&mut images, glow::falloff);
    let shapes = Shape::ALL.iter().map(|s| (*s, tex(&mut images, |dx, dy| s.alpha(dx, dy)))).collect();
    commands.insert_resource(Textures { glow, shapes });
}

/// The underground support layer's one mesh, rebuilt each frame it shows.
#[derive(Component)]
pub struct SupportMesh;

/// The strands of every loaded galaxy, recomputed when a galaxy is added, with the support
/// weights of each strand's two end stars.
#[derive(Resource, Default)]
pub struct SupportLayer {
    pub galaxies: usize,
    pub strands: Vec<Strand>,
    pub ends: Vec<(f32, f32)>,
}

/// Each galaxy's islands, when its theme is drawn as islands, so support strands can tell land
/// from sea; set again whenever galaxies are drawn.
#[derive(Resource, Default)]
pub struct LandIndex(pub Vec<Option<Islands>>);

/// Length of each ferry dash and of the gap after it, in screen pixels.
const FERRY_DASH_PX: f32 = 6.0;

pub fn spawn_support(mut commands: Commands, mut meshes: ResMut<Assets<Mesh>>, mut mats: ResMut<Assets<ColorMaterial>>) {
    let mesh = Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::default())
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, Vec::<[f32; 3]>::new())
        .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, Vec::<[f32; 4]>::new())
        .with_inserted_indices(Indices::U32(Vec::new()));
    // above the galaxy glows, beneath dust, stars and text
    commands.spawn((
        Mesh2d(meshes.add(mesh)),
        MeshMaterial2d(mats.add(ColorMaterial::default())),
        Transform::from_xyz(0.0, 0.0, -35.0),
        Visibility::Hidden,
        NoFrustumCulling,
        SupportMesh,
    ));
}

/// Draw the support layer when it is on (U, or the panel's switch): each declared rests-on link
/// as a strand as thick as the load it carries, stopping at the edge of each star's glow, fading
/// as text becomes readable, with the theme's slow flow along it.
#[allow(clippy::too_many_arguments)]
pub fn update_support(
    atlas: Res<AtlasRes>,
    themes: Res<Themes>,
    cam: Res<Cam>,
    vp: Res<Viewport>,
    time: Res<Time>,
    ui: Res<Ui>,
    land_index: Res<LandIndex>,
    mut layer: ResMut<SupportLayer>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut q: Query<(&Mesh2d, &mut Visibility), With<SupportMesh>>,
) {
    let Ok((handle, mut vis)) = q.single_mut() else { return };
    if !ui.underground {
        *vis = Visibility::Hidden;
        return;
    }
    *vis = Visibility::Visible;
    let a = &atlas.0;
    if layer.galaxies != a.galaxies.len() {
        let strands = support::support_layer(a);
        layer.ends = strands.iter().map(|s| (a.support_weight(s.from) as f32, a.support_weight(s.to) as f32)).collect();
        layer.strands = strands;
        layer.galaxies = a.galaxies.len();
    }
    let k = cam.k;
    let view = cam.view_rect(&vp);
    let fade = support::strand_fade(k);
    let t = time.elapsed_secs();
    let (mut pos, mut colour, mut idx) = (Vec::new(), Vec::new(), Vec::new());
    for (i, s) in layer.strands.iter().enumerate() {
        if !a.shown(s.from, ui.os) || !a.shown(s.to, ui.os) {
            continue;
        }
        let (x0, x1) = s.points.iter().fold((f32::INFINITY, f32::NEG_INFINITY), |m, p| (m.0.min(p.0), m.1.max(p.0)));
        let (y0, y1) = s.points.iter().fold((f32::INFINITY, f32::NEG_INFINITY), |m, p| (m.0.min(p.1), m.1.max(p.1)));
        if x1 < view.0 || x0 > view.2 || y1 < view.1 || y0 > view.3 {
            continue;
        }
        let th = themes.of(s.from.galaxy);
        let amb = th.ambient(ui.reduced_motion);
        let flow = marks::wave(amb.flow, t / 2.5 + i as f32 * 0.7);
        let alpha = th.edges.strand_alpha * fade * flow;
        if alpha < 0.005 {
            continue;
        }
        let c = col(th.edges.strand).to_linear();
        let rgba = [c.red, c.green, c.blue, alpha];
        let half = support::strand_px(s.carried) / k / 2.0;
        let (w0, w1) = layer.ends[i];
        let line = support::trim(&s.points, support::gap(k, w0), support::gap(k, w1));
        // over an islands theme: roads on land, a ferry's dashes over the sea
        let ends = [s.from.galaxy, s.to.galaxy].map(|g| land_index.0.get(g).and_then(|o| o.as_ref()).map(|is| (is, a.galaxies[g].center)));
        let pieces: Vec<[(f32, f32); 2]> = if ends.iter().any(|e| e.is_some()) {
            let on_land = |x: f32, y: f32| ends.iter().flatten().any(|(is, (cx, cy))| is.land_contains(x - cx, y - cy));
            support::roads_and_ferries(&line, &on_land, FERRY_DASH_PX / k)
        } else {
            line.windows(2).map(|w| [w[0], w[1]]).collect()
        };
        for w in &pieces {
            let ((ax, ay), (bx, by)) = (w[0], w[1]);
            let (dx, dy) = (bx - ax, by - ay);
            let len = (dx * dx + dy * dy).sqrt();
            if len <= 0.0 {
                continue;
            }
            let (nx, ny) = (-dy / len * half, dx / len * half);
            let base = pos.len() as u32;
            for (x, y) in [(ax + nx, ay + ny), (ax - nx, ay - ny), (bx + nx, by + ny), (bx - nx, by - ny)] {
                pos.push([x, -y, 0.0]);
                colour.push(rgba);
            }
            idx.extend([base, base + 1, base + 2, base + 1, base + 3, base + 2]);
        }
    }
    if let Some(mut m) = meshes.get_mut(&handle.0) {
        m.insert_attribute(Mesh::ATTRIBUTE_POSITION, pos);
        m.insert_attribute(Mesh::ATTRIBUTE_COLOR, colour);
        m.insert_indices(Indices::U32(idx));
    }
}

/// Keep each coast at its width in screen pixels: rebuilt only when the zoom has moved.
pub fn update_coast(cam: Res<Cam>, mut meshes: ResMut<Assets<Mesh>>, mut q: Query<(&mut Coast, &Mesh2d)>) {
    let k = cam.k;
    for (mut c, handle) in &mut q {
        if c.drawn_at_k > 0.0 && ((k - c.drawn_at_k) / c.drawn_at_k).abs() < 0.02 {
            continue;
        }
        let (pts, idx) = strips(&c.edges, c.width_px / k / 2.0);
        let (cx, cy) = c.center;
        let pos: Vec<[f32; 3]> = pts.iter().map(|p| [cx + p[0], -(cy + p[1]), 0.0]).collect();
        if let Some(mut m) = meshes.get_mut(&handle.0) {
            m.insert_attribute(Mesh::ATTRIBUTE_POSITION, pos);
            m.insert_indices(Indices::U32(idx));
        }
        c.drawn_at_k = k;
    }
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

/// A galaxy's land, for a theme drawn as islands: each province filled with its tint over the land
/// colour, composited in linear light as the contrast check composites it.
#[derive(Component)]
pub struct LandFill;

/// A galaxy's coast, as strips kept at the theme's width in screen pixels whatever the zoom.
#[derive(Component)]
pub struct Coast {
    pub edges: Vec<[[f32; 2]; 2]>,
    pub center: (f32, f32),
    pub width_px: f32,
    pub drawn_at_k: f32,
}

/// Everything drawn in a galaxy's theme, despawned and drawn again when the theme switches.
type DrawnByTheme = Or<(With<GalaxyGlow>, With<ArmDust>, With<RunText>, With<StarSprite>, With<LandFill>, With<Coast>)>;

/// Switch the default theme, from the panels or the T key: every galaxy is drawn again in it,
/// except those a domain or kernel setting gives a theme of their own.
#[allow(clippy::too_many_arguments)]
pub fn switch_theme(
    mut commands: Commands,
    mut themes: ResMut<Themes>,
    mut ui: ResMut<Ui>,
    mut spawned: ResMut<Spawned>,
    mut clear: ResMut<ClearColor>,
    drawn: Query<Entity, DrawnByTheme>,
) {
    let want = ui.switch_theme.take().or_else(|| std::mem::take(&mut ui.next_theme).then(|| themes.next_name()));
    let Some(name) = want else { return };
    if name == themes.sky.name {
        return;
    }
    if let Err(e) = themes.switch_to(&name) {
        ui.notices.push(e);
        return;
    }
    for e in &drawn {
        commands.entity(e).despawn();
    }
    spawned.0 = 0;
    clear.0 = col(themes.sky.sky.background);
}

/// Resolve a theme for every galaxy added since the last frame, before it is spawned.
pub fn resolve_themes(atlas: Res<AtlasRes>, mut themes: ResMut<Themes>, mut ui: ResMut<Ui>) {
    if themes.per_galaxy.len() < atlas.0.galaxies.len() {
        let notes = themes.catch_up(&atlas.0);
        ui.notices.extend(notes);
    }
}

#[allow(clippy::too_many_arguments)]
pub fn spawn_galaxies(
    mut commands: Commands,
    atlas: Res<AtlasRes>,
    themes: Res<Themes>,
    fonts: Res<FontSet>,
    tx: Res<Textures>,
    mut spawned: ResMut<Spawned>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut mats: ResMut<Assets<ColorMaterial>>,
    mut land_index: ResMut<LandIndex>,
) {
    let a = &atlas.0;
    land_index.0.resize(a.galaxies.len(), None);
    for gi in spawned.0..a.galaxies.len() {
        land_index.0[gi] = None;
        let g = &a.galaxies[gi];
        let th = themes.of(gi);
        let (cx, cy) = g.center;
        // the land, beneath the glows; the sea is the sky's own colour
        if let Some(land) = &th.land {
            let is = islands(&g.layout, &g.kernel.document.id);
            let lm = land_mesh(&is);
            let tint = province_colours(&is, land.provinces.len());
            let of_part: BTreeMap<usize, usize> = is.provinces.iter().enumerate().map(|(pi, p)| (p.part, tint[pi])).collect();
            let fill = lin(land.fill);
            let colour: Vec<[f32; 4]> = lm
                .part_of_vertex
                .iter()
                .map(|part| {
                    let c = of_part.get(part).map_or(fill, |&t| over(fill, lin(land.provinces[t % land.provinces.len()]), land.tint_alpha));
                    [c[0], c[1], c[2], 1.0]
                })
                .collect();
            let pos: Vec<[f32; 3]> = lm.positions.iter().map(|p| [cx + p[0], -(cy + p[1]), 0.0]).collect();
            let mesh = Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::default())
                .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, pos)
                .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, colour)
                .with_inserted_indices(Indices::U32(lm.indices));
            commands.spawn((Mesh2d(meshes.add(mesh)), MeshMaterial2d(mats.add(ColorMaterial::default())), Transform::from_xyz(0.0, 0.0, -45.0), LandFill));
            let empty = Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::default())
                .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, Vec::<[f32; 3]>::new())
                .with_inserted_indices(Indices::U32(Vec::new()));
            commands.spawn((
                Mesh2d(meshes.add(empty)),
                MeshMaterial2d(mats.add(ColorMaterial::from_color(col(land.coast)))),
                Transform::from_xyz(0.0, 0.0, -44.0),
                NoFrustumCulling,
                Coast { edges: is.coast.clone(), center: (cx, cy), width_px: land.coast_width, drawn_at_k: 0.0 },
            ));
            land_index.0[gi] = Some(is);
        }
        // soft core glow and arms, as the contrast check composites them
        for s in glow::glow_sprites(&g.layout) {
            let (c, base, z) = match s.kind {
                GlowKind::Core => (th.glow.core, th.glow.core_alpha, -40.0),
                GlowKind::Arm => (th.glow.arm, th.glow.arm_alpha, -39.0),
            };
            commands.spawn((
                Sprite { image: tx.glow.clone(), color: col(c).with_alpha(0.0), custom_size: Some(Vec2::splat(s.diameter)), ..default() },
                Transform::from_xyz(cx + s.x, -(cy + s.y), z),
                GalaxyGlow { galaxy: gi, base_alpha: base },
            ));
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
            al *= zoom::thesis_fade(k);
        }
        let px = run.size * k;
        let (cx, cy) = g.center;
        let on = a.live(rt.galaxy, ui.os) && al > 0.01 && px >= MIN_PX && overlaps(view, cx + run.x, cy + run.y, run.w, run.size * LH);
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
            Role::Prose => (th.text.prose, th.text_alpha.prose),
            Role::Meta(_) => (th.text.meta, th.text_alpha.meta),
            Role::Claim(ci) => {
                let key = ClaimKey { galaxy: rt.galaxy, claim: ci };
                if a.shown(key, ui.os) {
                    let c = a.claim(key);
                    (if ui.focus == Some(key) { th.focus } else { th.star(StarInput { state: claim_state(c), held: c.held }).color }, 1.0)
                } else {
                    (th.text.prose, th.text_alpha.inactive)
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
    for (s, mut sp, mut vis, tf) in &mut q {
        let (x, y) = (tf.translation.x, -tf.translation.y);
        let shown = a.shown(s.key, ui.os);
        let onscreen = x > view.0 - margin && x < view.2 + margin && y > view.1 - margin && y < view.3 + margin;
        let focus = ui.focus == Some(s.key);
        let want = onscreen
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
        let r = marks::star_r(k, s.weight, focus);
        let tw = marks::wave(amb.twinkle, t / 0.7 + s.phase);
        let input = StarInput { state: claim_state(c), held: c.held };
        let m = match s.layer {
            StarLayer::Glow => marks::halo(th, input, r, tw, shown),
            StarLayer::Core => marks::core(th, input, r, tw, shown),
            StarLayer::Held => marks::held(th, r, marks::wave(amb.pulse, t / 0.3)),
            StarLayer::Focus => marks::focus(th, r),
        };
        sp.custom_size = Some(Vec2::splat(m.px / k));
        sp.color = Color::LinearRgba(LinearRgba::new(m.rgb[0], m.rgb[1], m.rgb[2], m.alpha));
    }
}

pub fn update_glow(
    atlas: Res<AtlasRes>,
    themes: Res<Themes>,
    cam: Res<Cam>,
    ui: Res<Ui>,
    mut glows: Query<(&GalaxyGlow, &mut Sprite), Without<ArmDust>>,
    mut dust: Query<(&ArmDust, &mut Sprite, &mut Visibility), Without<GalaxyGlow>>,
) {
    let a = &atlas.0;
    let k = cam.k;
    // glows fade as you zoom into the text, so they never wash out reading
    let ga = glow::glow_fade(k);
    for (g, mut sp) in &mut glows {
        let al = if a.live(g.galaxy, ui.os) { g.base_alpha * ga } else { 0.0 };
        sp.color.set_alpha(al);
    }
    let da = glow::dust_fade(k);
    for (d, mut sp, mut vis) in &mut dust {
        if da <= 0.0 || !a.live(d.galaxy, ui.os) {
            vis.set_if_neq(Visibility::Hidden);
            continue;
        }
        vis.set_if_neq(Visibility::Inherited);
        sp.custom_size = Some(Vec2::splat(glow::DUST_PX / k));
        sp.color.set_alpha(da * themes.of(d.galaxy).dust_alpha(d.bright));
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
        sp.color = star.with_alpha(themes.sky.sky_star_alpha(d.bright));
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
    let curve = |p: (f32, f32), q: (f32, f32)| -> Vec<Vec2> { support::curve(p, q).into_iter().map(|(x, y)| Vec2::new(x, -y)).collect() };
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
                // with the underground layer on, it carries every link; the surface keeps the focus
                if ui.underground && !focused {
                    continue;
                }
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
