// Role: This machine, the first screen: a computer's programs and tasks as stars in levels, drawn and driven here.
//   Where each star sits and what arranging does is atlas_core::home; its two files are shelf.rs.
// Contract: left and right move along a level, up zooms in, down and Esc zoom out, Enter opens. Up never opens
//   anything. At home, typing finds a star. Arrange moves, hides and marks stars and changes how the screen looks.
//   A star that is a switch says on or off, as the launcher last found it. Refresh (F5) reads the launcher's list again. Esc at the top returns to the map, except at home, where there is none.
// Invariant: a star opens only what the launcher listed, asked for by id; the window it opens owns every prompt, and
//   a star whose task asks for a password always says so.

use crate::launch::Launcher;
use crate::shelf::Shelf;
use crate::ui::{c32, pre};
use atlas_core::home::{ARRANGE, Colours, FAVOURITES, ROOT, Sky};
use atlas_theme::Theme;
use bevy_egui::egui::{self, Align, Align2, Color32, FontId, Key, Painter, Pos2, Rect, RichText, Stroke, Ui, Vec2, pos2, vec2};
use std::f32::consts::TAU;

const ZOOM_TIME: f64 = 0.32;
/// Seconds between questions about a switch on the screen.
const WATCH: f64 = 3.0;
const END: &str = "That is the end of this level.";

#[derive(Default)]
pub struct Machine {
    sky: Option<Sky>,
    shelf: Shelf,
    /// what the last key or button did, under the card
    said: String,
    /// what a person should know about the two files, until something else is said
    finding: Option<String>,
    /// what is typed in the search box, while it is open
    words: Option<String>,
    /// the box was opened just now, so a focus it lost belongs to the search before
    opening: bool,
    /// where the star the person is on was last drawn, which is where its level comes out of
    point: Vec2,
    zoom: Option<Zoom>,
    wheel_at: f64,
    /// when the switches were last asked about, and when a person last did anything
    watched: Option<f64>,
    touched: f64,
    /// nothing lies behind this screen, so there is no way back to offer
    home: bool,
    /// what home is called; the menu entry that opened it carries the same words
    title: String,
    still: bool,
}

/// A level arriving: from small, out of the star it was in, or from large, around it.
struct Zoom {
    since: Option<f64>,
    inward: bool,
    from: Vec2,
}

/// The colours this screen uses: the theme's own, or one of two others a person can pick.
#[derive(Clone, Copy)]
struct Look {
    sky: Color32,
    panel: Color32,
    rule: Color32,
    ink: Color32,
    muted: Color32,
    accent: Color32,
    password: Color32,
    text: f32,
}

impl Look {
    fn of(t: &Theme, colours: Colours, text: u8) -> Look {
        let hex = |v: u32| Color32::from_rgb((v >> 16) as u8, (v >> 8) as u8, v as u8);
        let of = |v: [u32; 7]| Look { sky: hex(v[0]), panel: hex(v[1]), rule: hex(v[2]), ink: hex(v[3]), muted: hex(v[4]), accent: hex(v[5]), password: hex(v[6]), text: 1.0 };
        let look = match colours {
            Colours::Night => Look {
                sky: c32(t.sky.background),
                panel: pre(t.panel.fill),
                rule: c32(t.panel.rule),
                ink: c32(t.text.ink),
                muted: c32(t.text.muted),
                accent: c32(t.panel.accent),
                password: c32(t.edges.weak),
                text: 1.0,
            },
            Colours::Dusk => of([0x150b1f, 0x22132f, 0x48305c, 0xf6eefb, 0xc4b0d3, 0xffb3c7, 0xffd27a]),
            Colours::Plain => of([0x0b0b0c, 0x18181a, 0x3a3a3e, 0xf4f4f5, 0xb9b9bf, 0xffffff, 0xffd27a]),
        };
        Look { text: [1.0, 1.2, 1.4][text.min(2) as usize], ..look }
    }

    fn font(&self, size: f32) -> FontId {
        FontId::proportional(size * self.text)
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Do {
    Along(isize),
    In,
    Out,
    Open,
    Escape,
    To(usize),
    Pick(usize),
    Shift(isize),
    Favourite,
    Hide,
    Colours,
    Text,
    Motion,
    Reset,
    Arrange,
    Find,
    Refresh,
    Leave,
}

impl Machine {
    pub fn new(home: Option<String>, shelf: Shelf, still: bool) -> Machine {
        Machine { home: home.is_some(), title: home.unwrap_or_default(), shelf, still, ..Default::default() }
    }

    /// Place the launcher's rows, keeping where the person was.
    fn read(&mut self, launcher: &Launcher) {
        let (levels, note) = self.shelf.levels();
        let before = self.sky.take();
        let (arrangement, trouble) = match &before {
            Some(s) => (s.arrangement.clone(), None),
            None => self.shelf.arrangement(),
        };
        let first = arrangement.seen.is_empty();
        let mut sky = Sky::build(&launcher.stars, levels.as_ref(), arrangement);
        if let Some(b) = &before {
            sky.resume(b);
        }
        self.finding = trouble.or(note);
        self.sky = Some(sky);
        // only a list that was read says what this person has had
        if first && !launcher.stars.is_empty() {
            self.save();
        }
    }

    fn save(&mut self) {
        if let Some(sky) = &self.sky
            && let Err(e) = self.shelf.save(&sky.arrangement)
        {
            self.said = e;
        }
    }

    /// The same path for a keyboard and a pointer. True when the person leaves for the map. Never retries an open.
    fn act(&mut self, what: Do, launcher: &mut Launcher) -> bool {
        let Some(sky) = &mut self.sky else { return false };
        let arranged = sky.arrangement.clone();
        let was = sky.at;
        self.said.clear();
        self.finding = None;
        match what {
            Do::Along(step) => {
                if !sky.move_by(step) {
                    self.said = END.into();
                }
            }
            Do::Pick(star) if sky.current() != Some(star) => sky.select(star),
            Do::In | Do::Pick(_) => {
                if !sky.go_in() && sky.current().is_some() {
                    self.said = "This is as far in as it goes. Enter opens it.".into();
                }
            }
            Do::Escape if sky.arranging => sky.done(),
            Do::Out | Do::Escape => {
                if !sky.go_out() {
                    if what == Do::Escape && !self.home {
                        return true;
                    }
                    self.said = "You are at the top.".into();
                }
            }
            Do::To(level) => {
                sky.go_to(level);
            }
            Do::Open => {
                if let Some(i) = sky.current()
                    && !sky.go_in()
                {
                    let star = &sky.stars[i];
                    if let Some(id) = &star.action {
                        self.said = match launcher.open(id) {
                            Ok(_) => format!("{} opened in its own window.", star.name),
                            Err(e) => e,
                        };
                    } else if star.id == ARRANGE {
                        sky.arranging = true;
                        self.said = "Move, hide or favourite any star, on any level.".into();
                    }
                }
            }
            Do::Shift(step) => self.said = sky.shift(step).into(),
            Do::Favourite => self.said = sky.favourite(),
            Do::Hide => self.said = sky.hide().into(),
            Do::Colours => {
                sky.arrangement.colours = match sky.arrangement.colours {
                    Colours::Night => Colours::Dusk,
                    Colours::Dusk => Colours::Plain,
                    Colours::Plain => Colours::Night,
                }
            }
            Do::Text => sky.arrangement.text = (sky.arrangement.text + 1) % 3,
            Do::Motion => {
                sky.arrangement.still = !sky.arrangement.still;
                self.said = if sky.arrangement.still { "Levels change at once, without the zoom." } else { "Levels zoom in and out." }.into();
            }
            Do::Reset => self.said = sky.reset().into(),
            Do::Arrange => {
                if sky.arranging {
                    sky.done();
                } else {
                    sky.arranging = true;
                    self.said = "Shift with left or right moves a star.".into();
                }
            }
            Do::Find => {
                self.words = Some(String::new());
                self.opening = true;
            }
            Do::Leave => return true,
            Do::Refresh => {
                launcher.refresh();
                self.read(launcher);
                self.watched = None;
                return false;
            }
        }
        let looked = sky.look();
        if sky.at != was {
            let inward = sky.path().contains(&was);
            self.zoom = (!self.still && !sky.arrangement.still).then_some(Zoom { since: None, inward, from: self.point });
        }
        if looked || sky.arrangement != arranged {
            self.save();
        }
        false
    }

    fn find(&mut self, words: &str) {
        self.find_step(words, 0);
    }

    /// `step` 0 goes to the best star for `words`; 1 and -1 to the next or the one before of those it finds.
    fn find_step(&mut self, words: &str, step: isize) {
        let Some(sky) = &mut self.sky else { return };
        self.finding = None;
        let many = sky.matches(words).len();
        let got = if step == 0 { sky.find(words) } else { sky.find_next(words, step) };
        self.said = match got {
            Some(i) if sky.is_hidden(i) => "You hid this one.".into(),
            Some(_) if many > 1 => format!("{many} stars have that in their name. Tab goes to the next, Shift and Tab back."),
            None if !words.trim().is_empty() => "No star has that name.".into(),
            _ => String::new(),
        };
        if sky.look() {
            self.save();
        }
    }

    pub fn show(&mut self, ctx: &egui::Context, theme: &Theme, launcher: &mut Launcher) -> bool {
        if self.sky.is_none() {
            self.read(launcher);
        }
        self.watch(ctx, launcher);
        let box_id = egui::Id::new("machine-find");
        let (pressed, typed) = if ctx.current_pass_index() == 0 { self.keys(ctx) } else { Default::default() };
        // A focused button owns Enter; an arrow returns it to the stars.
        if pressed.iter().any(|what| matches!(what, Do::Along(_) | Do::In | Do::Out | Do::Shift(_) | Do::Escape)) {
            ctx.memory_mut(|m| {
                if let Some(id) = m.focused() {
                    m.surrender_focus(id);
                }
            });
        }
        // act on a key before drawing, so the picture is never one key behind
        let mut opened = false;
        for what in pressed {
            opened = what == Do::Open && self.sky.as_ref().is_some_and(|sky| sky.current().is_some_and(|i| !sky.holds(i)));
            if self.act(what, launcher) {
                return true;
            }
            // what was pressed after it was meant for the window that opens
            if opened {
                break;
            }
        }
        if !opened && !typed.is_empty() {
            self.find(&typed);
            self.words = Some(typed);
            self.opening = true;
        }
        let mut todo = None;
        let screen = ctx.content_rect();
        egui::Area::new("machine".into()).fixed_pos(screen.min).movable(false).order(egui::Order::Foreground).show(ctx, |ui| {
            ui.set_min_size(screen.size());
            todo = self.draw(ui, screen, theme, launcher, box_id);
        });
        match todo {
            Some(what) if ctx.current_pass_index() == 0 => {
                ctx.request_repaint();
                self.act(what, launcher)
            }
            _ => false,
        }
    }

    /// Keep the switches on this level true while someone is here: ask at the start, then every few seconds for a
    /// minute after any input, which covers the window a star opened. Left alone, the screen asks nothing.
    fn watch(&mut self, ctx: &egui::Context, launcher: &mut Launcher) {
        let (now, touched) = ctx.input(|i| (i.time, !i.events.is_empty()));
        if touched {
            self.touched = now;
        }
        if launcher.waiting() {
            // most answers come at once; for a late one the screen's resting pace is enough
            if self.watched.is_some_and(|then| now - then < 1.0) {
                ctx.request_repaint();
            }
            return;
        }
        let shown = self.sky.as_ref().is_some_and(|sky| sky.level().iter().any(|&i| sky.stars[i].action.as_ref().is_some_and(|id| launcher.states.contains_key(id))));
        if self.watched.is_none_or(|then| shown && now - then >= WATCH && now - self.touched < 60.0) {
            self.watched = Some(now);
            launcher.ask_states();
        }
    }

    /// Every key of this frame, in order: a slow picture gathers several, and dropping one would leave the next on the
    /// wrong star. Then the letters, which open the search box; a key after a letter belongs to the box.
    fn keys(&mut self, ctx: &egui::Context) -> (Vec<Do>, String) {
        // the key that closes the search box is the box's own, so ask before the box is drawn
        let finding = self.words.is_some();
        let free = ctx.memory(|m| m.focused().is_none());
        let events = ctx.input(|i| i.events.clone());
        let now = ctx.input(|i| i.time);
        let arranging = self.sky.as_ref().is_some_and(|s| s.arranging);
        let mut typed = String::new();
        let mut todo = Vec::new();
        for event in events {
            if !typed.is_empty() && !matches!(event, egui::Event::Text(_)) {
                continue;
            }
            match event {
                egui::Event::Key { key, pressed: true, repeat, modifiers, .. } if !finding && !modifiers.ctrl && !modifiers.alt && !modifiers.command => {
                    let step = if key == Key::ArrowLeft { -1 } else { 1 };
                    match key {
                        Key::ArrowLeft | Key::ArrowRight if arranging && modifiers.shift => todo.push(Do::Shift(step)),
                        Key::ArrowLeft | Key::ArrowRight => todo.push(Do::Along(step)),
                        // held down, these would run through every level at once
                        Key::ArrowUp if !repeat => todo.push(Do::In),
                        Key::ArrowDown if !repeat => todo.push(Do::Out),
                        Key::Escape if !repeat => todo.push(Do::Escape),
                        Key::Enter if !repeat && free => todo.push(Do::Open),
                        Key::F5 if !repeat => todo.push(Do::Refresh),
                        _ => {}
                    }
                }
                egui::Event::Text(t) if self.home && !finding && t.chars().all(char::is_alphanumeric) => {
                    typed.push_str(&t);
                }
                egui::Event::MouseWheel { delta, .. } if delta.y != 0.0 && now - self.wheel_at > 0.45 => {
                    self.wheel_at = now;
                    todo.push(if delta.y > 0.0 { Do::In } else { Do::Out });
                }
                _ => {}
            }
        }
        (todo, typed)
    }

    fn draw(&mut self, ui: &mut Ui, screen: Rect, theme: &Theme, launcher: &Launcher, box_id: egui::Id) -> Option<Do> {
        let sky = self.sky.as_ref()?;
        let look = Look::of(theme, sky.arrangement.colours, sky.arrangement.text);
        let mut todo = None;
        ui.painter().rect_filled(screen, 0, look.sky);
        let narrow = screen.width() < 620.0;
        let margin = if narrow { 14.0 } else { 36.0 };
        let v = ui.visuals_mut();
        v.override_text_color = Some(look.ink);
        for w in [&mut v.widgets.inactive, &mut v.widgets.hovered, &mut v.widgets.active] {
            w.weak_bg_fill = look.panel;
            w.bg_stroke = Stroke::new(1.0, look.rule);
            w.corner_radius = 8.into();
        }
        v.widgets.hovered.bg_stroke.color = look.accent;
        v.widgets.active.bg_stroke.color = look.accent;
        v.extreme_bg_color = look.panel;
        v.selection.stroke.color = look.accent;
        ui.spacing_mut().interact_size.y = 32.0;
        ui.spacing_mut().button_padding = vec2(12.0, 5.0);

        // the way here, and the screen's own buttons
        let head = Rect::from_min_max(screen.min + vec2(margin, 12.0), pos2(screen.right() - margin, screen.top() + 48.0));
        let mut bar = ui.new_child(egui::UiBuilder::new().max_rect(head).layout(egui::Layout::right_to_left(Align::Center)));
        if !self.home && bar.button("Back to map").clicked() {
            todo = Some(Do::Leave);
        }
        if bar.button(if sky.arranging { "Done" } else { "Arrange" }).clicked() {
            todo = Some(Do::Arrange);
        }
        if bar.button("Find").clicked() {
            todo = Some(Do::Find);
        }
        if bar.button(if narrow { "↻" } else { "Refresh" }).on_hover_text("Read the list again (F5)").clicked() {
            todo = Some(Do::Refresh);
        }
        let left = Rect::from_min_max(head.min, pos2(bar.min_rect().left() - 10.0, head.bottom()));
        let mut way = ui.new_child(egui::UiBuilder::new().max_rect(left).layout(egui::Layout::left_to_right(Align::Center)));
        way.set_clip_rect(left.intersect(screen));
        let size = if narrow { 17.0 } else { 22.0 };
        let path = sky.path();
        let named = |i: usize| match i {
            ROOT if self.home => self.title.as_str(),
            ROOT => "This machine",
            i => sky.stars[i].name.as_str(),
        };
        // on a narrow window only the last step back fits
        for &i in &path[if narrow { path.len().saturating_sub(2) } else { 0 }..] {
            if i == sky.at {
                way.add(egui::Label::new(RichText::new(named(i)).size(size).strong()).truncate());
            } else {
                if way.add(egui::Button::new(RichText::new(named(i)).size(size).color(look.muted)).frame(false)).on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                    todo = Some(Do::To(i));
                }
                way.label(RichText::new("/").size(size).color(look.muted));
            }
        }
        ui.painter().hline(screen.x_range(), head.bottom() + 10.0, Stroke::new(1.0, look.rule));

        let body = Rect::from_min_max(pos2(screen.left(), head.bottom() + 11.0), screen.max);
        let mut content = ui.new_child(egui::UiBuilder::new().max_rect(body));
        if launcher.stars.is_empty() {
            let (title, reason) = match &launcher.note {
                Some(reason) => ("Launcher unavailable", reason.as_str()),
                None => ("No actions available", "The launcher returned an empty list."),
            };
            egui::ScrollArea::vertical().show(&mut content, |ui| {
                ui.add_space(body.height() * 0.2);
                ui.vertical_centered(|ui| {
                    ui.heading(title);
                    ui.add_space(8.0);
                    ui.label(RichText::new(reason).color(look.muted));
                });
            });
            return todo;
        }
        // The stars get what the card leaves; on a low window the whole of it scrolls.
        let below = ui.data(|d| d.get_temp::<f32>(egui::Id::new("machine-below"))).unwrap_or(210.0);
        let height = (body.height() - below).max(170.0 * look.text);
        egui::ScrollArea::vertical().scroll_source(egui::scroll_area::ScrollSource { mouse_wheel: false, ..Default::default() }).show(&mut content, |ui| {
            let area = Rect::from_min_size(ui.cursor().min, vec2(body.width(), height));
            ui.allocate_rect(area, egui::Sense::hover());
            if let Some(t) = self.stars(ui, area, &look, launcher) {
                todo = Some(t);
            }
            let top = ui.cursor().top();
            let side = ((body.width() - 720.0) * 0.5).max(margin);
            let middle = Rect::from_min_max(pos2(body.left() + side, top), pos2(body.right() - side, f32::INFINITY));
            ui.scope_builder(egui::UiBuilder::new().max_rect(middle), |ui| {
                if let Some(t) = self.below(ui, &look, box_id) {
                    todo = Some(t);
                }
            });
            let used = ui.cursor().top() - top;
            if (used - below).abs() > 0.5 {
                ui.data_mut(|d| d.insert_temp(egui::Id::new("machine-below"), used));
                ui.ctx().request_repaint();
            }
        });
        todo
    }

    /// One level: a row of stars from left to right, so an arrow always goes the way it points.
    fn stars(&mut self, ui: &mut Ui, area: Rect, look: &Look, launcher: &Launcher) -> Option<Do> {
        let sky = self.sky.as_ref()?;
        let level = sky.level();
        let on = sky.index();
        let points = row(area, level.len(), on, look.text);
        let p = ui.painter().with_clip_rect(area.intersect(ui.clip_rect()));
        dust(&p, area, look);
        let now = ui.input(|i| i.time);
        let (mut scale, mut fade) = (1.0, 1.0);
        let mut origin = points.get(on).copied().unwrap_or(area.center());
        if let Some(z) = &mut self.zoom {
            let since = *z.since.get_or_insert(now);
            if z.inward {
                origin = area.min + z.from;
            }
            let t = ((now - since) / ZOOM_TIME).clamp(0.0, 1.0) as f32;
            let eased = 1.0 - (1.0 - t).powi(3);
            scale = if z.inward { 0.25 + 0.75 * eased } else { 2.6 - 1.6 * eased };
            fade = eased;
            if t >= 1.0 {
                self.zoom = None;
            } else {
                ui.ctx().request_repaint();
            }
        }
        let sky = self.sky.as_ref()?;
        let at = |q: Pos2| origin + (q - origin) * scale;
        let dim = |c: Color32| c.gamma_multiply(fade);
        for pair in points.windows(2) {
            p.line_segment([at(pair[0]), at(pair[1])], Stroke::new(1.0, dim(look.muted).gamma_multiply(0.4)));
        }
        if level.is_empty() {
            p.text(area.center(), Align2::CENTER_CENTER, "Every star here is hidden. Choose Arrange to see them.", look.font(16.0), look.muted);
        }
        let width = gap(area, level.len(), look.text) - 10.0;
        let mut todo = None;
        for (&i, &q) in level.iter().zip(&points) {
            let star = &sky.stars[i];
            let q = at(q);
            let hit = Rect::from_min_max(q - vec2(width * 0.5, 30.0), q + vec2(width * 0.5, 30.0 + 52.0 * look.text));
            let response = ui.interact(hit.intersect(area), ui.id().with(("star", &star.id)), egui::Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
            let here = sky.current() == Some(i);
            response.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::Button, true, here, &star.name));
            if response.clicked() {
                todo = Some(Do::Pick(i));
            }
            let hidden = sky.is_hidden(i);
            let quiet = if hidden { 0.4 } else { 1.0 };
            let color = dim(if star.sudo { look.password } else { look.accent }).gamma_multiply(quiet);
            if here {
                p.circle_stroke(q, 25.0, Stroke::new(1.6, color));
            }
            if sky.holds(i) { world(&p, q, color) } else { glint(&p, q, color, if here || response.hovered() { 14.0 } else { 11.0 }) }
            let mut job = egui::text::LayoutJob::simple(star.name.clone(), look.font(16.0), if here { color } else { dim(look.ink).gamma_multiply(quiet) }, width);
            job.halign = Align::Center;
            job.wrap.max_rows = 2;
            let text = p.layout_job(job);
            let mut y = q.y + 32.0;
            p.galley(pos2(q.x, y), text.clone(), look.ink);
            y += text.size().y + 1.0;
            let mut notes = Vec::new();
            if hidden {
                notes.push("hidden".to_string());
            }
            if let Some(on) = star.action.as_ref().and_then(|id| *launcher.states.get(id)?) {
                notes.push(if on { "on" } else { "off" }.into());
            }
            if star.sudo {
                notes.push("password".into());
            }
            if sky.is_new(i) {
                notes.push("new".into());
            }
            if sky.holds(i) {
                notes.push(format!("{} inside", sky.inside(i).len()));
            }
            p.text(pos2(q.x, y), Align2::CENTER_TOP, notes.join(" · "), look.font(13.0), dim(if star.sudo { look.password } else { look.muted }).gamma_multiply(quiet));
        }
        if self.zoom.is_none() && let Some(q) = points.get(on) {
            self.point = *q - area.min;
        }
        todo
    }

    /// The card for the star the person is on, and what can be done to it while arranging.
    fn below(&mut self, ui: &mut Ui, look: &Look, box_id: egui::Id) -> Option<Do> {
        let mut todo = None;
        if let Some(mut words) = self.words.take() {
            // Tab and Shift and Tab, taken before the box sees them, go through the stars the words find
            let mine = ui.memory(|m| m.has_focus(box_id));
            let next = mine && ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Tab));
            let back = mine && ui.input_mut(|i| i.consume_key(egui::Modifiers::SHIFT, egui::Key::Tab));
            let edit = ui.add(egui::TextEdit::singleline(&mut words).id(box_id).hint_text("Type a name").font(look.font(16.0)).desired_width(f32::INFINITY).margin(vec2(12.0, 8.0)));
            if edit.changed() {
                self.find(&words);
            } else if next || back {
                self.find_step(&words, if back { -1 } else { 1 });
            }
            // Enter or Esc ends the search and leaves the person on the star it found
            if std::mem::take(&mut self.opening) || !edit.lost_focus() {
                // only when it has none: asking again would drop its hold on the arrow keys
                if !edit.has_focus() {
                    edit.request_focus();
                }
                self.words = Some(words);
            }
            ui.add_space(8.0);
        }
        let sky = self.sky.as_ref()?;
        let current = sky.current();
        egui::Frame::new().corner_radius(14).fill(look.panel).stroke(Stroke::new(1.0, look.rule)).inner_margin(18).show(ui, |ui| {
            ui.set_width(ui.available_width());
            if let Some(i) = current {
                let star = &sky.stars[i];
                let label = if sky.holds(i) { "Go in" } else { "Open" };
                ui.with_layout(egui::Layout::right_to_left(Align::TOP), |ui| {
                    ui.spacing_mut().button_padding = vec2(14.0, 10.0);
                    let open = egui::Button::new(RichText::new(format!("{label}  ·  Enter")).font(look.font(16.0)).strong().color(look.sky)).fill(look.accent);
                    if ui.add(open).clicked() {
                        todo = Some(Do::Open);
                    }
                    ui.with_layout(egui::Layout::top_down(Align::LEFT), |ui| {
                        ui.add(egui::Label::new(RichText::new(&star.name).font(look.font(22.0)).strong()).wrap());
                        let password = if star.sudo { " Asks for your password in its own window." } else { "" };
                        ui.add(egui::Label::new(RichText::new(format!("{}{password}", star.about)).font(look.font(15.0)).color(look.muted)).wrap());
                    });
                });
            } else {
                ui.label(RichText::new("Nothing here").font(look.font(22.0)).strong());
            }
            let said = if self.said.is_empty() { self.finding.as_deref().unwrap_or(" ") } else { &self.said };
            ui.add(egui::Label::new(RichText::new(said).font(look.font(14.0)).color(look.accent)).wrap());
        });
        ui.add_space(8.0);
        ui.horizontal_wrapped(|ui| {
            if sky.arranging {
                let favourite = current.is_some_and(|i| i != FAVOURITES && sky.is_favourite(i));
                let hidden = current.is_some_and(|i| sky.is_hidden(i));
                for (name, what) in [
                    ("Move left", Do::Shift(-1)),
                    ("Move right", Do::Shift(1)),
                    (if favourite { "Remove favourite" } else { "Favourite" }, Do::Favourite),
                    (if hidden { "Show again" } else { "Hide" }, Do::Hide),
                    ("Change colours", Do::Colours),
                    ("Text size", Do::Text),
                    (if sky.arrangement.still { "More motion" } else { "Less motion" }, Do::Motion),
                    ("Put it all back", Do::Reset),
                ] {
                    if ui.button(RichText::new(name).size(15.0)).clicked() {
                        todo = Some(what);
                    }
                }
            } else {
                let last = if self.home { "Type to find" } else { "Esc at the top returns to the map" };
                ui.label(RichText::new(format!("Left and right along a level   ·   Up goes in   ·   Down goes out   ·   Enter opens   ·   {last}")).font(look.font(14.0)).color(look.muted));
            }
        });
        ui.add_space(12.0);
        todo
    }
}

fn gap(area: Rect, count: usize, text: f32) -> f32 {
    let least = if area.width() < 560.0 { 122.0 } else { 156.0 } * text;
    least.max(((area.width() - 120.0) / count.max(1) as f32).min(230.0))
}

/// Where each star of a level lies: a shallow arc, centred when it fits and otherwise around the star the person is on.
fn row(area: Rect, count: usize, on: usize, text: f32) -> Vec<Pos2> {
    let gap = gap(area, count, text);
    let span = gap * count.saturating_sub(1) as f32;
    let shift = if span + gap > area.width() { on as f32 * gap } else { span * 0.5 };
    let (w, h) = (area.width(), area.height());
    (0..count)
        .map(|k| {
            let x = k as f32 * gap - shift;
            let bend = (x / (w * 0.5)).powi(2).min(1.3);
            area.min + vec2(w * 0.5 + x, h * 0.30 + bend * h * 0.14)
        })
        .collect()
}

/// A star that opens something.
fn glint(p: &Painter, at: Pos2, color: Color32, size: f32) {
    for k in 1..=6 {
        p.circle_filled(at, size * k as f32 * 0.4, color.gamma_multiply(0.05));
    }
    for angle in [0.0, TAU / 4.0, TAU / 2.0, 3.0 * TAU / 4.0] {
        let ray = vec2(angle.cos(), angle.sin()) * size;
        let wing = ray.rot90() * 0.27;
        p.add(egui::Shape::convex_polygon(vec![at + ray, at + wing, at - wing], color, Stroke::NONE));
    }
    p.circle_filled(at, size * 0.34, color);
}

/// A star that holds others: a body with a ring around it.
fn world(p: &Painter, at: Pos2, color: Color32) {
    for k in 1..=5 {
        p.circle_filled(at, 5.0 * k as f32, color.gamma_multiply(0.05));
    }
    p.circle_filled(at, 6.0, color);
    let tilt = egui::emath::Rot2::from_angle(-0.42);
    let ring = (0..40).map(|k| {
        let a = TAU * k as f32 / 40.0;
        at + tilt * vec2(a.cos() * 17.0, a.sin() * 6.0)
    });
    p.add(egui::Shape::closed_line(ring.collect(), Stroke::new(1.8, color)));
}

// A fixed field with one slanting band. No motion or picking, and no dependency on the essay layout.
fn dust(p: &Painter, area: Rect, look: &Look) {
    let mut seed = 37u32;
    let mut sample = || {
        seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
        seed as f32 / u32::MAX as f32
    };
    for _ in 0..450 {
        let at = area.min + area.size() * vec2(sample(), sample());
        p.circle_filled(at, 0.4 + 0.8 * sample(), look.muted.gamma_multiply(0.1 + 0.45 * sample()));
    }
    for _ in 0..1500 {
        let x = sample();
        let y = 0.62 - 0.3 * x + (sample() + sample() + sample() - 1.5) * 0.24;
        p.circle_filled(area.min + area.size() * vec2(x, y), 0.4 + sample(), look.accent.gamma_multiply(0.04 + 0.2 * sample()));
    }
}

#[cfg(all(test, unix))]
#[path = "machine_tests.rs"]
mod tests;
