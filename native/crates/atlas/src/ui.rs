// Role: the flat panels drawn with egui: title and mode switch, per-galaxy lenses, the zoom level
//   ladder, the claim card, and the load report (rejected kernels and format warnings).
// Contract: reads the atlas, camera and mode; writes lenses, mode, focus and camera flights only
//   in response to a click in a panel.
// Invariant: the card lists only claims that pass their own galaxy's lens in the current mode,
//   and says how many it left out.

use crate::input::{fly, go_to_claim, open};
use crate::state::*;
use atlas_core::commands::{COMMANDS, Entry, palette};
use atlas_core::search::search_atlas;
use atlas_core::state::{ClaimState, claim_state};
use atlas_theme::{Colour, Shape, StarInput, StateName, Theme};
use atlas_core::world::ClaimKey;
use atlas_core::zoom;
use bevy::prelude::*;
use bevy_egui::{EguiContexts, egui};

pub(crate) fn c32(c: Colour) -> egui::Color32 {
    let [r, g, b] = c.u8();
    egui::Color32::from_rgb(r, g, b)
}

pub(crate) fn pre(c: [u8; 4]) -> egui::Color32 {
    egui::Color32::from_rgba_premultiplied(c[0], c[1], c[2], c[3])
}

/// The panel colours, from the sky theme (the user's default).
#[derive(Clone, Copy)]
struct Pal {
    ink: Colour,
    muted: Colour,
    summary: Colour,
    weak: Colour,
    error: Colour,
    accent: Colour,
    on_accent: Colour,
    rule: egui::Color32,
    panel: egui::Color32,
}

impl Pal {
    fn of(t: &Theme) -> Pal {
        Pal {
            ink: t.text.ink,
            muted: t.text.muted,
            summary: t.text.summary,
            weak: t.edges.weak,
            error: t.states.killed.color,
            accent: t.panel.accent,
            on_accent: t.panel.on_accent,
            rule: c32(t.panel.rule),
            panel: pre(t.panel.fill),
        }
    }
}

/// A star's state drawn small, in the shape its theme gives it, so the card never tells two states
/// apart by colour alone.
fn dot(p: &egui::Painter, c: egui::Pos2, shape: Shape, colour: egui::Color32) {
    let st = egui::Stroke::new(1.6, colour);
    match shape {
        Shape::Disc => {
            p.circle_filled(c, 4.5, colour);
        }
        Shape::Ring => {
            p.circle_stroke(c, 4.0, st);
        }
        Shape::OuterRing => {
            p.circle_stroke(c, 5.0, egui::Stroke::new(1.0, colour));
        }
        Shape::HalfDisc => {
            p.circle_stroke(c, 4.0, st);
            let pts: Vec<egui::Pos2> = (0..=12).map(|i| {
                let a = std::f32::consts::FRAC_PI_2 + i as f32 / 12.0 * std::f32::consts::PI;
                c + egui::vec2(a.cos(), a.sin()) * 4.5
            }).collect();
            p.add(egui::Shape::convex_polygon(pts, colour, egui::Stroke::NONE));
        }
        Shape::Cross => {
            p.line_segment([c + egui::vec2(-3.5, -3.5), c + egui::vec2(3.5, 3.5)], egui::Stroke::new(2.0, colour));
            p.line_segment([c + egui::vec2(-3.5, 3.5), c + egui::vec2(3.5, -3.5)], egui::Stroke::new(2.0, colour));
        }
        Shape::Diamond => {
            let pts = vec![c + egui::vec2(0.0, -4.5), c + egui::vec2(4.5, 0.0), c + egui::vec2(0.0, 4.5), c + egui::vec2(-4.5, 0.0)];
            p.add(egui::Shape::closed_line(pts, st));
        }
    }
}

/// How many search results the panel lists before it asks for more of the query.
const SEARCH_ROWS: usize = 8;
const PALETTE_W: f32 = 460.0;
const SEARCH_KINDS: [ClaimState; 4] = [ClaimState::Read, ClaimState::Secondary, ClaimState::Conjecture, ClaimState::Killed];

trait AppendAbout {
    fn append_about(self, about: &str, pal: Pal) -> egui::WidgetText;
}

impl AppendAbout for egui::RichText {
    /// A palette row: the name on one line, what it does under it in the muted colour.
    fn append_about(self, about: &str, pal: Pal) -> egui::WidgetText {
        let mut job = egui::text::LayoutJob::default();
        let style = egui::Style::default();
        self.append_to(&mut job, &style, egui::FontSelection::Default, egui::Align::LEFT);
        egui::RichText::new(about).size(12.0).color(c32(pal.muted)).append_to(&mut job, &style, egui::FontSelection::Default, egui::Align::LEFT);
        job.into()
    }
}

fn frame(p: Pal) -> egui::Frame {
    egui::Frame::new().fill(p.panel).stroke(egui::Stroke::new(1.0, p.rule)).corner_radius(10).inner_margin(12)
}

pub fn setup_fonts(mut contexts: EguiContexts, mut done: Local<bool>) {
    if *done {
        return;
    }
    let Ok(ctx) = contexts.ctx_mut() else { return };
    ctx.add_font(egui::epaint::text::FontInsert::new(
        "RedHatText",
        egui::FontData::from_static(include_bytes!("../../../assets/fonts/RedHatText-Regular.ttf")),
        vec![egui::epaint::text::InsertFontFamily { family: egui::FontFamily::Proportional, priority: egui::epaint::text::FontPriority::Highest }],
    ));
    // panels open and close at once; a bottom-anchored area that animates its height draws a stale copy
    ctx.all_styles_mut(|s| s.animation_time = 0.0);
    *done = true;
}

/// Panel colours from the default theme, set again whenever the theme switches. A light sky
/// takes egui's light visuals underneath, so any colour the theme leaves unset still reads.
pub fn apply_visuals(mut contexts: EguiContexts, themes: Res<Themes>, mut seen: Local<Option<u32>>) {
    if *seen == Some(themes.epoch) {
        return;
    }
    let Ok(ctx) = contexts.ctx_mut() else { return };
    let t = &themes.sky;
    let mut v = if atlas_theme::conformance::is_light(t) { egui::Visuals::light() } else { egui::Visuals::dark() };
    // Text colour through the widget strokes, so a RichText colour (the ladder's dark label) wins.
    v.widgets.noninteractive.fg_stroke.color = c32(t.text.ink);
    v.widgets.inactive.fg_stroke.color = c32(t.text.ink);
    v.panel_fill = pre(t.panel.fill);
    v.window_fill = pre(t.panel.fill);
    // A selected chip keeps its text readable on the selection fill; the contrast check holds it.
    v.selection.bg_fill = c32(t.panel.selection);
    v.selection.stroke = egui::Stroke::new(1.0, c32(t.text.ink));
    v.widgets.inactive.weak_bg_fill = pre(t.panel.chip);
    ctx.set_visuals(v);
    *seen = Some(themes.epoch);
}

#[allow(clippy::too_many_arguments)]
pub fn panels(
    mut contexts: EguiContexts,
    mut atlas: ResMut<AtlasRes>,
    themes: Res<Themes>,
    mut ui_state: ResMut<Ui>,
    mut cam: ResMut<Cam>,
    mut flight: ResMut<Flight>,
    vp: Res<Viewport>,
    time: Res<Time>,
    actions: Res<crate::actions::Actions>,
    mut launcher: ResMut<crate::launch::Launcher>,
) {
    let Ok(ctx) = contexts.ctx_mut() else { return };
    let ctx = ctx.clone();
    let u = &mut *ui_state;
    if let Some(machine) = &mut u.machine {
        if machine.show(&ctx, &themes.sky, &mut launcher) {
            u.machine = None;
        }
        return;
    }
    let pal = Pal::of(&themes.sky);
    let state_col = |gi: usize, st: ClaimState| themes.of(gi).style(StateName::of(st)).color;

    // which galaxy the lens panel edits
    let (vx, vy) = (cam.x, cam.y);
    u.current = if cam.k > 0.9 {
        (0..atlas.0.galaxies.len()).filter(|&g| atlas.0.live(g, u.os)).min_by(|&i, &j| {
            let d = |g: usize| (atlas.0.galaxies[g].center.0 - vx).powi(2) + (atlas.0.galaxies[g].center.1 - vy).powi(2);
            d(i).total_cmp(&d(j))
        })
    } else {
        None
    };

    let mut go: Option<Cam> = None;
    let mut open_key: Option<ClaimKey> = None;

    // title, mode, lenses
    egui::Area::new(egui::Id::new("hud")).anchor(egui::Align2::LEFT_TOP, [16.0, 14.0]).show(&ctx, |ui| {
        ui.set_max_width(LEFT_W - 20.0);
        ui.label(egui::RichText::new("Atlas").size(26.0).strong());
        let a = &atlas.0;
        let live: Vec<usize> = (0..a.galaxies.len()).filter(|&g| a.live(g, u.os)).collect();
        // killed claims show in both views, dimmed (D5), so both counts include them
        let claims: usize = live.iter().map(|&g| a.galaxies[g].kernel.claims.len()).sum();
        let killed: usize = live.iter().map(|&g| a.galaxies[g].kernel.claims.iter().filter(|c| claim_state(c) == ClaimState::Killed).count()).sum();
        let snap = if u.os {
            let held: usize = live.iter().map(|&g| a.galaxies[g].kernel.claims.iter().filter(|c| c.held).count()).sum();
            format!("Full record \u{b7} {} essays \u{b7} {claims} claims \u{b7} {killed} killed \u{b7} {held} held", live.len())
        } else {
            format!("Public snapshot \u{b7} {} essays \u{b7} {claims} claims \u{b7} {killed} killed", live.len())
        };
        ui.label(egui::RichText::new(snap).size(13.0).color(c32(pal.muted)));
        ui.horizontal(|ui| {
            if ui.selectable_label(!u.os, "Public").clicked() {
                u.os = false;
            }
            if ui.selectable_label(u.os, "OS mode").clicked() {
                u.os = true;
            }
            if ui.button("This machine  ·  M").clicked() {
                run(u, atlas_core::commands::Command::Machine);
            }
        });
        if let Some(f) = u.focus {
            if !atlas.0.shown(f, u.os) {
                u.focus = None;
                u.card_open = false;
            }
        }
        ui.add_space(6.0);
        frame(pal).show(ui, |ui| {
            ui.set_width(LEFT_W - 46.0);
            egui::CollapsingHeader::new("Lenses: each galaxy filtered on its own").default_open(true).show(ui, |ui| {
                for gi in live.clone() {
                    let cur = u.current == Some(gi);
                    let title = atlas.0.galaxies[gi].kernel.document.title.clone();
                    let t = egui::RichText::new(&title).size(13.0).strong().color(if cur { c32(pal.accent) } else { c32(pal.ink) });
                    if ui.add(egui::Label::new(t).sense(egui::Sense::click())).clicked() {
                        go = Some(view_for(&atlas.0, gi, 0, 1, &vp, u.card_open));
                    }
                    let lens = &mut atlas.0.galaxies[gi].lens;
                    if cur {
                        ui.horizontal_wrapped(|ui| {
                            for st in [ClaimState::Read, ClaimState::Secondary, ClaimState::Conjecture] {
                                if let Some(on) = lens.state_mut(st) {
                                    chip(ui, pal, on, st.name(), state_col(gi, st));
                                }
                            }
                            chip(ui, pal, &mut lens.weak_only, "weakest links", pal.ink);
                            chip(ui, pal, &mut lens.killed, "killed", state_col(gi, ClaimState::Killed));
                            if u.os {
                                chip(ui, pal, &mut lens.held_only, "held only", themes.of(gi).states.held.color);
                            }
                        });
                    } else {
                        let mut on: Vec<&str> = ClaimState::CLAIM.iter().filter(|st| lens.state(**st)).map(|st| st.name()).collect();
                        if lens.weak_only {
                            on.push("weakest links only");
                        }
                        if u.os && lens.held_only {
                            on.push("held only");
                        }
                        let s = if on.is_empty() { "everything hidden".to_string() } else { on.join(" \u{b7} ") };
                        ui.label(egui::RichText::new(s).size(12.0).color(c32(pal.muted)));
                    }
                    ui.add_space(4.0);
                }
                if u.current.is_none() {
                    ui.label(egui::RichText::new("Zoom into a galaxy to change its lens. Each keeps its own.").size(12.0).color(c32(pal.muted)));
                }
            });
        });
        // search every galaxy this view shows (U5); killed claims are listed dimmed, never dropped (D5)
        ui.add_space(6.0);
        frame(pal).show(ui, |ui| {
            ui.set_width(LEFT_W - 46.0);
            let te = ui.add(egui::TextEdit::singleline(&mut u.search).hint_text("Search claims by id or words (/)").desired_width(f32::INFINITY));
            if std::mem::take(&mut u.focus_search) {
                te.request_focus();
            }
            let enter = te.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            ui.horizontal_wrapped(|ui| {
                for st in SEARCH_KINDS {
                    let mut on = !u.search_off.contains(&st);
                    chip(ui, pal, &mut on, st.name(), themes.sky.style(StateName::of(st)).color);
                    u.search_off.retain(|x| *x != st);
                    if !on {
                        u.search_off.push(st);
                    }
                }
            });
            if u.search.trim().is_empty() {
                return;
            }
            let kinds: Vec<ClaimState> = SEARCH_KINDS.into_iter().filter(|k| !u.search_off.contains(k)).collect();
            let hits = search_atlas(&atlas.0, &u.search, u.os, &kinds);
            let shown: Vec<_> = hits.iter().filter(|h| h.shown).collect();
            if enter && let Some(h) = shown.first() {
                open_key = Some(h.key);
            }
            if shown.is_empty() {
                ui.label(egui::RichText::new("No claim matches in this view").size(12.0).color(c32(pal.muted)));
            }
            for h in shown.iter().take(SEARCH_ROWS) {
                let c = atlas.0.claim(h.key);
                let style = themes.of(h.key.galaxy).star(StarInput { state: claim_state(c), held: c.held });
                let excerpt: String = c.text.chars().take(44).collect();
                let more = if c.text.chars().count() > 44 { "\u{2026}" } else { "" };
                let (ink, dot_alpha, tag) = if h.hit.killed { (pal.muted, 110, " \u{b7} killed") } else { (pal.ink, 255, "") };
                ui.horizontal(|ui| {
                    let (r, p) = ui.allocate_painter(egui::vec2(10.0, 14.0), egui::Sense::hover());
                    let [cr, cg, cb] = style.color.u8();
                    dot(&p, r.rect.center(), style.shape, egui::Color32::from_rgba_unmultiplied(cr, cg, cb, dot_alpha));
                    let t = egui::RichText::new(format!("{}{tag}\n{excerpt}{more}", c.id)).size(12.0).color(c32(ink));
                    if ui.add(egui::Label::new(t).sense(egui::Sense::click()).wrap()).clicked() {
                        open_key = Some(h.key);
                    }
                });
            }
            let extra = shown.len().saturating_sub(SEARCH_ROWS);
            let hidden = hits.len() - shown.len();
            let mut tail = Vec::new();
            if extra > 0 {
                tail.push(format!("{extra} more: type more of the id or words"));
            }
            if hidden > 0 {
                tail.push(format!("{hidden} hidden by a lens"));
            }
            if !tail.is_empty() {
                ui.label(egui::RichText::new(tail.join(" \u{b7} ")).size(12.0).color(c32(pal.muted)));
            }
        });
    });

    // level ladder
    egui::Area::new(egui::Id::new("ladder")).anchor(egui::Align2::RIGHT_TOP, [-16.0, 14.0]).show(&ctx, |ui| {
        let d = zoom::depth(cam.k);
        for (i, name) in ["Galaxies", "Parts", "Summary", "Text", "Claims"].iter().enumerate() {
            let t = egui::RichText::new(*name).size(13.0).strong();
            let b = egui::Button::new(if i == d { t.color(c32(pal.on_accent)) } else { t.color(c32(pal.muted)) })
                .fill(if i == d { c32(pal.accent) } else { pal.panel })
                .min_size(egui::vec2(96.0, 26.0));
            if ui.add(b).clicked() {
                go = Some(if i == 0 {
                    overview(&atlas.0, u.os, &vp)
                } else {
                    let near = match (u.focus, i > 1) {
                        (Some(f), true) => atlas.0.part_of(f).map(|p| (f.galaxy, p)),
                        _ => None,
                    };
                    let (gi, pi) = near.or_else(|| atlas_core::camera::nearest_part(&atlas.0, u.os, cam.x, cam.y)).unwrap_or((0, 0));
                    view_for(&atlas.0, gi, pi, i, &vp, u.card_open)
                });
            }
        }
        ui.add_space(8.0);
        // the default theme; T does the same from the keyboard
        let t = egui::RichText::new(format!("Theme: {}", themes.sky.name)).size(12.0).color(c32(pal.muted));
        if ui.add(egui::Button::new(t).wrap_mode(egui::TextWrapMode::Extend).fill(pal.panel).min_size(egui::vec2(96.0, 22.0))).on_hover_text("Next theme (T)").clicked() {
            u.switch_theme = Some(themes.next_name());
        }
        // the underground support layer; U does the same from the keyboard
        let t = egui::RichText::new(if u.underground { "Support lines: on" } else { "Support lines: off" }).size(12.0).color(c32(pal.muted));
        if ui.add(egui::Button::new(t).wrap_mode(egui::TextWrapMode::Extend).fill(pal.panel).min_size(egui::vec2(96.0, 22.0))).on_hover_text("Show every support link beneath the stars (U)").clicked() {
            u.underground = !u.underground;
        }
    });

    let sheet = if u.card_open && u.focus.is_some() && !atlas_core::camera::is_wide(&vp) { atlas_core::camera::sheet_h(&vp) } else { 0.0 };
    // where am I: every essay, then the essay, part and claim in view; each step flies where the
    // level ladder would (`atlas_core::camera::trail`)
    let steps = atlas_core::camera::trail(&atlas.0, u.os, &cam, u.focus, &vp, u.card_open);
    let trail_at = if atlas_core::camera::is_wide(&vp) {
        egui::Area::new(egui::Id::new("trail")).anchor(egui::Align2::CENTER_TOP, [0.0, 14.0])
    } else {
        egui::Area::new(egui::Id::new("trail")).anchor(egui::Align2::LEFT_BOTTOM, [16.0, -58.0 - sheet])
    };
    trail_at.show(&ctx, |ui| {
        // a fixed width, as for the load report: a width that follows the text makes a centred area's
        // position alternate between frames
        ui.set_width(if atlas_core::camera::is_wide(&vp) { (vp.w - 2.0 * LEFT_W - 160.0).clamp(240.0, 760.0) } else { vp.w - 32.0 });
        ui.horizontal_wrapped(|ui| {
            for (i, st) in steps.iter().enumerate() {
                if i > 0 {
                    ui.label(egui::RichText::new("\u{203a}").size(13.0).color(c32(pal.muted)));
                }
                let last = i + 1 == steps.len();
                let t = egui::RichText::new(&st.label).size(13.0).color(if last { c32(pal.ink) } else { c32(pal.muted) });
                if ui.add(egui::Label::new(t).sense(egui::Sense::click()).truncate()).on_hover_text("Fly here").clicked() {
                    go = Some(Cam(st.cam));
                }
            }
        });
    });

    // nothing in view: an arrow on the edge pointing to the nearest claim, and a ladder button to
    // fly there
    let mut nearest: Option<ClaimKey> = None;
    if let Some((key, _, (dx, dy))) = atlas_core::camera::nearest_content(&atlas.0, u.os, &cam, &vp) {
        let (cx, cy) = (vp.w / 2.0, vp.h / 2.0);
        // the furthest point along the direction that stays 70 pixels inside the window
        let reach = ((cx - 70.0) / dx.abs().max(1e-3)).min((cy - 70.0) / dy.abs().max(1e-3));
        let tip = egui::pos2(cx + dx * reach, cy + dy * reach);
        let dir = egui::vec2(dx, dy);
        let painter = ctx.layer_painter(egui::LayerId::new(egui::Order::Foreground, egui::Id::new("nearest-arrow")));
        painter.arrow(tip - dir * 28.0, dir * 28.0, egui::Stroke::new(3.0, c32(pal.accent)));
        let at = tip - dir * 46.0;
        painter.text(at, egui::Align2::CENTER_CENTER, "Nearest claim", egui::FontId::proportional(12.0), c32(pal.ink));
        nearest = Some(key);
    }

    if let Some(key) = nearest {
        egui::Area::new(egui::Id::new("nearest")).anchor(egui::Align2::RIGHT_TOP, [-16.0, 236.0]).show(&ctx, |ui| {
            let b = egui::Button::new(egui::RichText::new("Fly to nearest claim").size(12.0).color(c32(pal.ink))).wrap_mode(egui::TextWrapMode::Extend).fill(pal.panel).min_size(egui::vec2(96.0, 22.0));
            if ui.add(b).on_hover_text(atlas.0.claim(key).text.clone()).clicked() {
                let level = zoom::depth(cam.k).max(3);
                go = go_to_claim(&atlas, u, &vp, key, level).or(go);
            }
        });
    }

    // claim card
    if let (true, Some(key)) = (u.card_open, u.focus) {
        let a = &atlas.0;
        let c = a.claim(key);
        let g = &a.galaxies[key.galaxy];
        // a column on the right of a wide window, a sheet along the bottom of a narrow one; the
        // camera keeps the focused claim out of this rect (`atlas_core::camera::view_for_claim`)
        let cr = atlas_core::camera::card_rect(&vp);
        let wide = atlas_core::camera::is_wide(&vp);
        let area = if wide {
            egui::Area::new(egui::Id::new("card")).anchor(egui::Align2::RIGHT_TOP, [-16.0, atlas_core::camera::CARD_TOP])
        } else {
            egui::Area::new(egui::Id::new("card")).fixed_pos(egui::pos2(cr.x0, cr.y0)).constrain(false)
        };
        let (width, max_h) = if wide { (CARD_W - 26.0, (vp.h - atlas_core::camera::CARD_TOP - 50.0).max(120.0)) } else { (cr.w() - 26.0, cr.h() - 26.0) };
        area.show(&ctx, |ui| {
            frame(pal).show(ui, |ui| {
                ui.set_width(width);
                if !wide {
                    ui.set_min_height(max_h);
                }
                egui::ScrollArea::vertical().max_height(max_h).show(ui, |ui| {
                    ui.horizontal(|ui| {
                        if u.arrived {
                            ui.label(egui::RichText::new("Arrived from a link").size(12.0).color(c32(pal.muted)));
                        }
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui.small_button("\u{d7}").on_hover_text("Close (Esc)").clicked() {
                                u.card_open = false;
                                u.focus = None;
                            }
                        });
                    });
                    ui.horizontal_wrapped(|ui| {
                        meta(ui, pal, "Kind", c.kind.name(), pal.ink);
                        meta(ui, pal, "Mark", c.mark.name(), pal.ink);
                        meta(ui, pal, "State", claim_state(c).name(), state_col(key.galaxy, claim_state(c)));
                        meta(ui, pal, "id", &c.id, pal.ink);
                    });
                    let part = a.part_of(key).map(|p| g.kernel.parts[p].title.clone()).unwrap_or_default();
                    ui.label(egui::RichText::new(format!("{} \u{203a} {}", g.kernel.document.title, part)).size(12.0).color(c32(pal.muted)));
                    ui.add_space(4.0);
                    ui.label(egui::RichText::new(&c.text).size(19.0).strong());
                    if c.weak {
                        ui.label(egui::RichText::new("Weakest link").size(12.0).color(c32(pal.weak)));
                    }
                    ui.add_space(4.0);
                    section(ui, pal, "Receipt");
                    match &c.receipt {
                        Some(r) => {
                            let short: String = r.commit.chars().take(7).collect();
                            ui.label(egui::RichText::new(format!("{}@{short}", r.path)).size(13.0).monospace());
                            ui.label(egui::RichText::new(format!("\u{201c}{}\u{201d}", r.quote)).size(13.0).italics().color(c32(pal.summary)));
                        }
                        None => {
                            ui.label(egui::RichText::new("None recorded").size(13.0).color(c32(pal.muted)));
                        }
                    }
                    let lists: [(&str, Vec<ClaimKey>); 4] = [
                        ("Rests on", a.up[key.galaxy][key.claim].clone()),
                        ("Rests on this", a.down[key.galaxy][key.claim].clone()),
                        ("Part of", a.parents(key)),
                        ("Consists of", a.subclaims(key)),
                    ];
                    for (title, keys) in lists {
                        section(ui, pal, title);
                        let shown: Vec<ClaimKey> = keys.iter().copied().filter(|k| a.shown(*k, u.os)).collect();
                        if shown.is_empty() {
                            ui.label(egui::RichText::new("Nothing recorded").size(13.0).color(c32(pal.muted)));
                        }
                        for k in &shown {
                            let o = a.claim(*k);
                            let mut text = o.text.clone();
                            if o.weak {
                                text.push_str(" \u{b7} weakest link");
                            }
                            if k.galaxy != key.galaxy {
                                text.push_str(&format!(" (in \u{201c}{}\u{201d})", a.galaxies[k.galaxy].kernel.document.title));
                            }
                            ui.horizontal(|ui| {
                                let (r, p) = ui.allocate_painter(egui::vec2(10.0, 14.0), egui::Sense::hover());
                                let ctr = r.rect.center();
                                let style = themes.of(k.galaxy).star(StarInput { state: claim_state(o), held: o.held });
                                dot(&p, ctr, style.shape, c32(style.color));
                                let col = if o.weak { c32(pal.weak) } else { c32(pal.ink) };
                                if ui.add(egui::Label::new(egui::RichText::new(text).size(13.0).color(col)).sense(egui::Sense::click()).wrap()).clicked() {
                                    open_key = Some(*k);
                                }
                            });
                        }
                        let hidden = keys.len() - shown.len();
                        if hidden > 0 {
                            ui.label(egui::RichText::new(format!("{hidden} filtered out by a lens or the mode")).size(12.0).color(c32(pal.muted)));
                        }
                    }
                    if u.os && c.held {
                        ui.add_space(8.0);
                        let held = c32(themes.of(key.galaxy).states.held.color);
                        egui::Frame::new().stroke(egui::Stroke::new(1.0, held)).corner_radius(8).inner_margin(8).show(ui, |ui| {
                            ui.label(egui::RichText::new("Held: this claim is held from release.").size(13.0).color(held));
                        });
                    }
                });
            });
        });
    }

    // hint and load report
    egui::Area::new(egui::Id::new("report")).anchor(egui::Align2::LEFT_BOTTOM, [16.0, -32.0 - sheet]).constrain(false).show(&ctx, |ui| {
        // a fixed width: wrapped lines under a free width make the area's size, and so its anchored
        // position, alternate between frames
        ui.set_width(560.0);
        let a = &atlas.0;
        let warns: usize = a.galaxies.iter().map(|g| g.warnings.len()).sum();
        if !a.rejected.is_empty() || warns > 0 || !a.dangling.is_empty() || !u.notices.is_empty() {
            frame(pal).show(ui, |ui| {
                // the latest notice (a missing --claim, a dropped file) stays readable with the report closed
                if let Some(n) = u.notices.last() {
                    ui.label(egui::RichText::new(n).size(13.0).color(c32(pal.weak)));
                }
                egui::CollapsingHeader::new(format!(
                    "Load report: {} loaded, {} skipped, {warns} warnings, {} unresolved edges",
                    a.galaxies.len(),
                    a.rejected.len(),
                    a.dangling.len()
                ))
                .default_open(!a.rejected.is_empty())
                .show(ui, |ui| {
                    // a capped list, not a scroll area: under a bottom anchor egui sizes a scroll area from the
                    // previous frame and clips its last line
                    let mut lines: Vec<(String, Colour)> = Vec::new();
                    lines.extend(a.rejected.iter().map(|(name, e)| (format!("Skipped {name}: {e}"), pal.error)));
                    lines.extend(u.notices.iter().map(|n| (n.clone(), pal.muted)));
                    for g in &a.galaxies {
                        lines.extend(g.warnings.iter().map(|w| (format!("{}: {w}", g.source), pal.weak)));
                    }
                    lines.extend(a.dangling.iter().map(|(f, t)| (format!("edge {f} rests on {t}: one end is not loaded"), pal.muted)));
                    const SHOWN: usize = 10;
                    for (text, col) in lines.iter().take(SHOWN) {
                        ui.label(egui::RichText::new(text).size(12.0).color(c32(*col)));
                    }
                    if lines.len() > SHOWN {
                        ui.label(egui::RichText::new(format!("and {} more", lines.len() - SHOWN)).size(12.0).color(c32(pal.muted)));
                    }
                });
            });
        }
    });
    // the command palette (U6): the map's commands from the one table, then the node's actions,
    // which it lists and never runs
    if u.palette {
        egui::Area::new(egui::Id::new("palette")).anchor(egui::Align2::CENTER_TOP, [0.0, 72.0]).order(egui::Order::Foreground).show(&ctx, |ui| {
            frame(pal).show(ui, |ui| {
                ui.set_width(PALETTE_W.min(vp.w - 40.0));
                let te = ui.add(egui::TextEdit::singleline(&mut u.palette_query).hint_text("Type a command or an action").desired_width(f32::INFINITY));
                te.request_focus();
                let enter = ui.input(|i| i.key_pressed(egui::Key::Enter));
                // the box has the keyboard, so Esc is read here; the map's own Esc never sees it
                if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                    u.palette = false;
                }
                let entries = palette(&u.palette_query, &actions.list);
                let mut chosen: Option<Entry> = if enter { entries.first().copied() } else { None };
                for e in &entries {
                    let (name, about, key) = match e {
                        Entry::Command(d) => (d.name.to_string(), d.about.to_string(), Some(d.key)),
                        Entry::Action(a) => {
                            let about = if a.sudo { format!("{} (asks for your password)", a.about) } else { a.about.clone() };
                            let about = if launcher.can_open(&a.id) { format!("{about} \u{b7} Enter opens its window") } else { about };
                            (a.name.clone(), about, None)
                        }
                    };
                    ui.horizontal(|ui| {
                        let t = egui::RichText::new(format!("{name}\n")).size(13.0).strong().color(c32(pal.ink));
                        let r = ui.add(egui::Label::new(t.append_about(&about, pal)).sense(egui::Sense::click()).wrap());
                        if let Some(k) = key {
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::TOP), |ui| {
                                ui.label(egui::RichText::new(k.to_string()).size(12.0).strong().color(c32(pal.muted)));
                            });
                        }
                        if r.clicked() {
                            chosen = Some(*e);
                        }
                    });
                }
                if entries.is_empty() {
                    ui.label(egui::RichText::new("Nothing matches").size(12.0).color(c32(pal.muted)));
                }
                if let Some(n) = &actions.note {
                    ui.label(egui::RichText::new(n).size(11.0).color(c32(pal.muted)));
                } else if let (Some(n), false) = (&launcher.note, actions.list.is_empty()) {
                    ui.label(egui::RichText::new(n).size(11.0).color(c32(pal.muted)));
                }
                ui.label(egui::RichText::new(format!("{} commands \u{b7} Enter runs the first \u{b7} Esc closes", COMMANDS.len())).size(11.0).color(c32(pal.muted)));
                match chosen {
                    Some(Entry::Command(d)) => run(u, d.cmd),
                    Some(Entry::Action(a)) => {
                        u.palette = false;
                        if launcher.can_open(&a.id) {
                            match launcher.open(&a.id) {
                                Ok(_) => u.notices.push(format!("Opened {}; its window shows what it runs.", a.name)),
                                Err(e) => u.notices.push(format!("{} did not open: {e}", a.name)),
                            }
                        } else {
                            u.notices.push(format!("{} runs from the Research OS menu; the launcher does not offer it here.", a.name));
                        }
                    }
                    None => {}
                }
            });
        });
    }
    egui::Area::new(egui::Id::new("hint")).anchor(egui::Align2::LEFT_BOTTOM, [16.0, -10.0 - sheet]).show(&ctx, |ui| {
        ui.label(egui::RichText::new("Scroll or pinch to zoom \u{b7} drag to pan \u{b7} click a claim for its card \u{b7} drop a kernel file to add a galaxy").size(12.0).color(c32(pal.muted)));
    });

    if let Some(k) = open_key {
        open(u, k);
        let level = zoom::depth(cam.k).max(3);
        go = go_to_claim(&atlas, u, &vp, k, level).or(go);
    }
    if let Some(to) = go {
        fly(&mut flight, &mut cam, u, &time, to, 1.2);
    }
}

fn chip(ui: &mut egui::Ui, pal: Pal, on: &mut bool, label: &str, col: Colour) {
    let t = egui::RichText::new(label).size(12.0).strong();
    let b = egui::Button::new(if *on { t.color(c32(pal.on_accent)) } else { t.color(c32(pal.muted)) })
        .fill(if *on { c32(col) } else { egui::Color32::TRANSPARENT })
        .stroke(egui::Stroke::new(1.0, pal.rule))
        .corner_radius(12);
    if ui.add(b).clicked() {
        *on = !*on;
    }
}

fn meta(ui: &mut egui::Ui, pal: Pal, k: &str, v: &str, col: Colour) {
    ui.label(egui::RichText::new(k).size(12.0).color(c32(pal.muted)));
    ui.label(egui::RichText::new(v).size(12.0).strong().color(c32(col)));
}

fn section(ui: &mut egui::Ui, pal: Pal, t: &str) {
    ui.add_space(6.0);
    ui.label(egui::RichText::new(t).size(13.0).strong().color(c32(pal.muted)));
    ui.separator();
}

