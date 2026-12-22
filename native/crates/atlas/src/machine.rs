// Role: This machine, Atlas's local galaxy of actions, separate from the essay and claim index.
// Contract: one star per launcher row, in order. A click selects, arrows move, Enter or Open window
//   asks for the selected id. Esc returns to the same map, except at home, where there is none. Refresh replaces the whole list.
// Invariant: only the launcher's public fields appear here. The action window owns every prompt.

use crate::launch::Launcher;
use crate::ui::{c32, pre};
use atlas_core::launch::Listed;
use atlas_theme::Theme;
use bevy_egui::egui::{self, Align2, Color32, FontId, Key, Painter, Pos2, Rect, RichText, Stroke, Ui, pos2, vec2};
use std::f32::consts::TAU;

#[derive(Default)]
pub struct Machine {
    selected: usize,
    result: Option<Result<String, String>>,
    /// nothing lies behind this galaxy, so there is no way back to offer
    home: bool,
    /// what home is called; the menu entry that opened it carries the same words
    title: String,
}

impl Machine {
    pub fn new(home: Option<String>) -> Machine {
        Machine { home: home.is_some(), title: home.unwrap_or_default(), ..Default::default() }
    }

    fn select(&mut self, index: usize) {
        self.selected = index;
        self.result = None;
    }

    fn step(&mut self, count: usize, forward: bool) {
        if count > 0 {
            self.select((self.selected + if forward { 1 } else { count - 1 }) % count);
        }
    }

    // The same path for a keyboard and a pointer. Never retry a run automatically.
    fn open(&mut self, launcher: &Launcher) {
        if let Some(row) = launcher.stars.get(self.selected) {
            self.result = Some(launcher.open(&row.id));
        }
    }

    pub fn show(&mut self, ctx: &egui::Context, theme: &Theme, launcher: &mut Launcher) -> bool {
        let screen = ctx.content_rect();
        let count = launcher.stars.len();
        let key = |k| ctx.input(|i| i.key_pressed(k));
        if key(Key::Escape) && !self.home {
            return true;
        }
        let mut back = false;
        let mut refresh = false;
        let mut open = false;
        let mut moved = false;
        if ctx.current_pass_index() == 0 {
            if key(Key::ArrowRight) || key(Key::ArrowDown) {
                self.step(count, true);
                moved = true;
            } else if key(Key::ArrowLeft) || key(Key::ArrowUp) {
                self.step(count, false);
                moved = true;
            }
            // A focused navigation button owns Enter. Arrow selection returns it to the card.
            if moved {
                ctx.memory_mut(|m| {
                    if let Some(id) = m.focused() {
                        m.surrender_focus(id);
                    }
                });
            }
            open = !moved
                && ctx.memory(|m| m.focused().is_none())
                && ctx.input(|i| {
                    i.events.iter().any(|e| {
                        matches!(
                            e,
                            egui::Event::Key {
                                key: Key::Enter,
                                pressed: true,
                                repeat: false,
                                ..
                            }
                        )
                    })
                });
        }

        egui::Area::new("machine".into())
            .fixed_pos(screen.min)
            .movable(false)
            .order(egui::Order::Foreground)
            .show(ctx, |ui| {
                ui.set_min_size(screen.size());
                let p = ui.painter().clone();
                p.rect_filled(screen, 0, c32(theme.sky.background));
                let compact = screen.width() < 980.0 || screen.height() < 600.0;
                let margin = if compact { 14.0 } else { 36.0 };
                let bounds = screen.shrink(margin);
                let narrow = bounds.width() < 525.0;
                let title = if self.home {
                    self.title.as_str()
                } else if narrow {
                    "This machine"
                } else {
                    "Atlas    /    This machine"
                };
                p.text(
                    bounds.left_top(),
                    Align2::LEFT_TOP,
                    title,
                    FontId::proportional(if narrow { 20.0 } else { 26.0 }),
                    c32(theme.text.ink),
                );
                let y = bounds.top() + if narrow { 34.0 } else { 0.0 };
                let nav = Rect::from_min_max(pos2(bounds.left(), y), pos2(bounds.right(), y + 32.0));
                let mut header = ui.new_child(
                    egui::UiBuilder::new()
                        .max_rect(nav)
                        .layout(egui::Layout::right_to_left(egui::Align::Center)),
                );
                header.spacing_mut().interact_size = vec2(if narrow { 60.0 } else { 82.0 }, 30.0);
                back = !self.home
                    && header
                    .button(if narrow { "Back" } else { "Back to map   Esc" })
                    .clicked();
                refresh = header.button("Refresh").clicked();
                let mut body = bounds;
                body.min.y = nav.bottom() + 16.0;
                p.hline(
                    bounds.x_range(),
                    body.top() - 8.0,
                    Stroke::new(1.0, c32(theme.panel.rule)),
                );
                let mut content = ui.new_child(egui::UiBuilder::new().max_rect(body));
                if count == 0 {
                    let (title, reason) = match &launcher.note {
                        Some(reason) => ("Launcher unavailable", reason.as_str()),
                        None => ("No actions available", "The launcher returned an empty list."),
                    };
                    egui::ScrollArea::vertical().show(&mut content, |ui| {
                        ui.add_space(body.height().max(0.0) * 0.2);
                        ui.vertical_centered(|ui| {
                            ui.heading(title);
                            ui.add_space(8.0);
                            ui.label(RichText::new(reason).color(c32(theme.text.muted)));
                        });
                    });
                    return;
                }
                if compact {
                    egui::ScrollArea::vertical().show(&mut content, |ui| {
                        ui.set_width(ui.available_width());
                        let top = Rect::from_min_size(ui.cursor().min, egui::Vec2::ZERO);
                        open |= self.card(ui, theme, &launcher.stars);
                        ui.add_space(10.0);
                        ui.spacing_mut().interact_size.y = 30.0;
                        for (i, row) in launcher.stars.iter().enumerate() {
                            let suffix = if row.sudo { "   ·   password" } else { "" };
                            let label = RichText::new(format!("      {}{suffix}", row.name)).size(15.0);
                            let entry = ui.selectable_label(self.selected == i, label);
                            let color = if row.sudo { theme.edges.weak } else { theme.panel.accent };
                            star(
                                ui.painter(),
                                entry.rect.left_center() + vec2(12.0, 0.0),
                                c32(color),
                                6.0,
                            );
                            if entry.clicked() {
                                self.select(i);
                                moved = true;
                            }
                        }
                        if moved {
                            ui.scroll_to_rect(top, Some(egui::Align::TOP));
                        }
                    });
                } else {
                    let width = (bounds.width() * 0.28).clamp(292.0, 390.0);
                    let (mut sky, mut detail) = body.split_left_right_at_x(body.right() - width);
                    sky.max.x -= 20.0;
                    sky.max.y -= 34.0;
                    self.galaxy(ui, sky, theme, &launcher.stars);
                    p.text(
                        body.left_bottom(),
                        Align2::LEFT_BOTTOM,
                        if self.home { "Arrow keys to select    ·    Enter to open" } else { "Arrow keys to select    ·    Enter to open    ·    Esc to return" },
                        FontId::proportional(14.0),
                        c32(theme.text.muted),
                    );
                    detail.min.y += ((detail.height() - 380.0) * 0.5).max(0.0);
                    let mut side = ui.new_child(egui::UiBuilder::new().max_rect(detail));
                    egui::ScrollArea::vertical().show(&mut side, |ui| {
                        open |= self.card(ui, theme, &launcher.stars);
                    });
                }
            });
        if refresh {
            launcher.refresh();
            self.select(0);
        } else if open && !back && ctx.current_pass_index() == 0 {
            self.open(launcher);
        }
        back
    }

    fn card(&self, ui: &mut Ui, t: &Theme, rows: &[Listed]) -> bool {
        let row = &rows[self.selected];
        let muted = c32(t.text.muted);
        let accent = c32(t.panel.accent);
        let frame = egui::Frame::new()
            .corner_radius(16)
            .fill(pre(t.panel.fill))
            .stroke(Stroke::new(1.0, c32(t.panel.rule)))
            .inner_margin(22);
        frame
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(format!("ACTION  {:02}  /  {:02}", self.selected + 1, rows.len()))
                            .size(12.0)
                            .color(accent)
                            .strong(),
                    );
                    if row.sudo {
                        ui.label(RichText::new("  ·  PASSWORD").color(c32(t.edges.weak)).size(12.0).strong());
                    }
                });
                ui.add_space(15.0);
                ui.label(RichText::new(&row.name).size(25.0).strong());
                ui.add_space(6.0);
                ui.label(RichText::new(&row.about).color(c32(t.text.summary)).size(16.0));
                ui.add_space(18.0);
                ui.separator();
                ui.add_space(10.0);
                let note = if row.sudo {
                    "It shows its commands first. Enter your password only in the window it opens."
                } else {
                    "It opens in its own window."
                };
                ui.label(RichText::new(note).color(muted).size(14.0));
                ui.add_space(15.0);
                let clicked = ui
                    .add_sized(
                        [ui.available_width(), 42.0],
                        egui::Button::new(
                            RichText::new("Open window    ·    Enter")
                                .size(16.0)
                                .strong()
                                .color(c32(t.panel.on_accent)),
                        )
                        .fill(accent)
                        .corner_radius(8),
                    )
                    .clicked();
                let repeated = ui.input(|i| {
                    i.events.iter().any(|e| {
                        matches!(
                            e,
                            egui::Event::Key {
                                key: Key::Enter | Key::Space,
                                repeat: true,
                                ..
                            }
                        )
                    })
                });
                if let Some(result) = &self.result {
                    ui.add_space(10.0);
                    match result {
                        Ok(_) => ui.label(RichText::new("Window opened").color(accent)),
                        Err(e) => ui.label(RichText::new(format!("Window did not open\n{e}")).color(c32(t.text.ink))),
                    };
                }
                clicked && !repeated
            })
            .inner
    }

    fn galaxy(&mut self, ui: &mut Ui, sky: Rect, t: &Theme, rows: &[Listed]) {
        // Keep long allowlists reachable without packing more labels into the same orbit.
        const PAGE: usize = 9;
        let start = self.selected / PAGE * PAGE;
        let group = &rows[start..rows.len().min(start + PAGE)];
        let center = sky.center() - vec2(0.0, 12.0);
        let radius = vec2(sky.width() * 0.5 - 104.0, sky.height() * 0.5 - 50.0);
        let p = ui.painter().with_clip_rect(sky);
        let accent = c32(t.panel.accent);
        let ink = c32(t.text.ink);
        let muted = c32(t.text.muted);
        dust(&p, sky, center, t);
        p.add(egui::Shape::ellipse_stroke(
            center,
            radius,
            Stroke::new(1.0, muted.gamma_multiply(0.32)),
        ));
        let width = (radius.x * 0.64).clamp(100.0, 200.0);
        for (slot, row) in group.iter().enumerate() {
            let i = start + slot;
            let angle = TAU * slot as f32 / group.len() as f32;
            let point = center + vec2(angle.sin(), -angle.cos()) * radius;
            let hit = Rect::from_center_size(point + vec2(0.0, 15.0), vec2(width, 76.0));
            let response = ui
                .interact(hit, ui.id().with(&row.id), egui::Sense::click())
                .on_hover_cursor(egui::CursorIcon::PointingHand);
            if response.clicked() {
                self.select(i);
            }
            let selected = self.selected == i;
            let color = if row.sudo { c32(t.edges.weak) } else { accent };
            if selected {
                p.line_segment([center, point], Stroke::new(1.2, color.gamma_multiply(0.45)));
                p.circle_stroke(point, 19.0, Stroke::new(1.5, color));
            }
            star(
                &p,
                point,
                color,
                if selected || response.hovered() { 13.0 } else { 9.0 },
            );
            let label = point + vec2(0.0, 35.0);
            let mut job = egui::text::LayoutJob::simple_singleline(
                row.name.clone(),
                FontId::proportional(if width < 198.0 { 14.0 } else { 16.0 }),
                if selected { color } else { ink },
            );
            job.wrap = egui::text::TextWrapping::truncate_at_width(width - 6.0);
            let text = p.layout_job(job);
            let rect = Rect::from_center_size(label, text.size());
            p.rect_filled(rect.expand2(vec2(4.0, 2.0)), 5, c32(t.sky.background));
            p.galley(rect.min, text, ink);
            if row.sudo {
                p.text(
                    label + vec2(0.0, 19.0),
                    Align2::CENTER_CENTER,
                    "PASSWORD",
                    FontId::proportional(11.0),
                    color,
                );
            }
        }
        p.circle_filled(center, 62.0, c32(t.sky.background));
        p.circle_stroke(center, 62.0, Stroke::new(1.0, accent.gamma_multiply(0.42)));
        let monitor = Rect::from_center_size(center - vec2(0.0, 13.0), vec2(30.0, 20.0));
        p.rect_stroke(monitor, 3, Stroke::new(2.0, accent), egui::StrokeKind::Inside);
        p.line_segment(
            [center - vec2(0.0, 3.0), center + vec2(0.0, 2.0)],
            Stroke::new(2.0, accent),
        );
        p.hline(
            center.x - 8.0..=center.x + 8.0,
            center.y + 2.0,
            Stroke::new(2.0, accent),
        );
        let count = if rows.len() == 1 {
            "1 action".into()
        } else {
            format!("{} actions", rows.len())
        };
        p.text(
            center + vec2(0.0, 22.0),
            Align2::CENTER_CENTER,
            count,
            FontId::proportional(15.0),
            ink,
        );
        if rows.len() > PAGE {
            let pager = Rect::from_center_size(center + vec2(0.0, 87.0), vec2(132.0, 28.0));
            let mut nav = ui.new_child(egui::UiBuilder::new().max_rect(pager));
            nav.horizontal(|ui| {
                if ui.button(" < ").clicked() {
                    self.select(if start > 0 {
                        start - PAGE
                    } else {
                        (rows.len() - 1) / PAGE * PAGE
                    });
                }
                ui.label(format!("{} / {}", start / PAGE + 1, rows.len().div_ceil(PAGE)));
                if ui.button(" > ").clicked() {
                    self.select(if start + PAGE < rows.len() { start + PAGE } else { 0 });
                }
            });
        }
    }
}

fn star(p: &Painter, at: Pos2, color: Color32, size: f32) {
    for k in 1..=6 {
        p.circle_filled(at, size * k as f32 * 0.45, color.gamma_multiply(0.055));
    }
    for angle in [0.0, TAU / 4.0, TAU / 2.0, 3.0 * TAU / 4.0] {
        let ray = vec2(angle.cos(), angle.sin()) * size;
        let wing = ray.rot90() * 0.27;
        p.add(egui::Shape::convex_polygon(
            vec![at + ray, at + wing, at - wing],
            color,
            Stroke::NONE,
        ));
    }
    p.circle_filled(at, size * 0.34, color);
}

// Two fixed arms of dust. No motion or picking, and no dependency on the essay layout.
fn dust(p: &Painter, sky: Rect, center: Pos2, t: &Theme) {
    let mut seed = 37u32;
    let mut sample = || {
        seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
        seed as f32 / u32::MAX as f32
    };
    for _ in 0..650 {
        let pt = sky.min + sky.size() * vec2(sample(), sample());
        p.circle_filled(
            pt,
            0.4 + sample(),
            c32(t.text.muted).gamma_multiply(0.12 + 0.45 * sample()),
        );
    }
    for i in 0..2500 {
        let r = sample().sqrt();
        let a = (i % 2) as f32 * TAU * 0.5 + 6.0 * r + (sample() + sample() - 1.0) * 0.85;
        let pt = center + sky.size() * vec2(a.cos(), a.sin()) * (r * 0.46);
        let hue = if i % 3 == 0 { t.panel.accent } else { t.text.heading };
        p.circle_filled(pt, 0.5 + sample() * 1.2, c32(hue).gamma_multiply((1.0 - r) * 0.45));
    }
}

#[cfg(all(test, unix))]
#[path = "machine_tests.rs"]
mod tests;
