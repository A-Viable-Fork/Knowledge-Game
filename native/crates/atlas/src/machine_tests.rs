// Role: drive the first screen with keyboard input and an invented launcher on a private test socket.
// Contract: cargo test -p atlas. No graphical session needed.
// Invariant: the stand-in records requests and opens nothing.

use super::*;
use crate::launch::connect;
use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::UnixListener;

fn key(key: Key, repeat: bool, shift: bool) -> egui::Event {
    egui::Event::Key { key, physical_key: None, pressed: true, repeat, modifiers: egui::Modifiers { shift, ..Default::default() } }
}

fn press(ctx: &egui::Context, view: &mut Machine, launcher: &mut Launcher, events: Vec<egui::Event>, width: f32) -> bool {
    let input = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(width, 720.0))), events, ..Default::default() };
    let themes = atlas_theme::Registry::builtin();
    let mut back = false;
    let mut out = ctx.run_ui(input, |ui| back = view.show(ui.ctx(), themes.default_theme(), launcher));
    out.textures_delta.clear(); // headless input test
    back
}

fn frame(ctx: &egui::Context, view: &mut Machine, launcher: &mut Launcher, k: Key, width: f32) -> bool {
    press(ctx, view, launcher, vec![key(k, false, false)], width)
}

fn on(view: &Machine) -> &str {
    let sky = view.sky.as_ref().unwrap();
    &sky.stars[sky.current().unwrap()].name
}

fn place(view: &Machine) -> Vec<&str> {
    let sky = view.sky.as_ref().unwrap();
    sky.path().into_iter().skip(1).chain(sky.current()).map(|i| sky.stars[i].name.as_str()).collect()
}

#[test]
fn enter_asks_for_the_selected_star_once_and_keeps_the_refusal_visible() {
    let path = std::env::temp_dir().join(format!("atlas-machine-{}.sock", std::process::id()));
    let listener = UnixListener::bind(&path).unwrap();
    let server = std::thread::spawn(move || {
        let mut replies = [
            (
                r#"{"op":"list"}"#,
                r#"{"ok":true,"actions":[{"id":"one","name":"First","about":"A","sudo":false},{"id":"two","name":"Second","about":"B","sudo":true}]}"#,
            ),
            (
                r#"{"op":"run","id":"two"}"#,
                r#"{"ok":false,"why":"its window is already open"}"#,
            ),
            (r#"{"op":"list"}"#, r#"{"ok":false,"why":"offline"}"#),
        ]
        .into_iter();
        while replies.len() > 0 {
            let (mut client, _) = listener.accept().unwrap();
            let mut line = String::new();
            BufReader::new(&client).read_line(&mut line).unwrap();
            // asked on a thread of its own, so at any point; this launcher is too old to know
            if line.contains("state") {
                writeln!(client, "{}", r#"{"ok":false,"why":"the op must be list or run"}"#).unwrap();
                continue;
            }
            let (request, reply) = replies.next().unwrap();
            assert_eq!(line, format!("{request}\n"));
            writeln!(client, "{reply}").unwrap();
        }
    });
    let ctx = egui::Context::default();
    let mut launcher = connect(Some(&path));
    assert!(launcher.open("unlisted").is_err());
    let mut view = Machine::default();
    assert!(!frame(&ctx, &mut view, &mut launcher, Key::ArrowRight, 1200.0));
    assert_eq!((on(&view), view.said.as_str()), ("Second", ""));
    // zooming in never opens anything: the stand-in would refuse the extra request
    frame(&ctx, &mut view, &mut launcher, Key::ArrowUp, 1200.0);
    assert!(view.said.contains("Enter opens it"));
    frame(&ctx, &mut view, &mut launcher, Key::Enter, 1200.0);
    assert!(view.said.contains("its window is already open"));
    press(&ctx, &mut view, &mut launcher, vec![key(Key::Enter, true, false)], 1200.0); // held down
    assert!(view.said.contains("its window is already open"));
    assert!(frame(&ctx, &mut view, &mut launcher, Key::Escape, 1200.0));
    launcher.refresh();
    assert_eq!(launcher.note.as_deref(), Some("offline"));
    assert!(!launcher.can_open("two"));
    server.join().unwrap();
    std::fs::remove_file(&path).unwrap();
    launcher.refresh();
    assert!(launcher.note.as_ref().unwrap().contains("no launcher"));
    assert!(!frame(
        &ctx,
        &mut Machine::default(),
        &mut launcher,
        Key::ArrowLeft,
        360.0
    ));
}

const LEVELS: &str = r#"{"schema":"levels/1","areas":[
  {"id":"work","name":"Work","items":[{"id":"barn","action":"barn"}]},
  {"id":"care","name":"Care","items":[{"id":"health","action":"health"},{"id":"undo","action":"undo"}]},
  {"id":"desk","name":"Desktop","items":[{"id":"arrange","name":"This screen"}]}]}"#;

/// Home with three invented areas, and no launcher behind it: nothing here may ask for one.
fn at_home(name: &str) -> (std::path::PathBuf, Machine, Launcher) {
    let dir = std::env::temp_dir().join(format!("atlas-home-{name}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("levels.json"), LEVELS).unwrap();
    let mut launcher = Launcher::default();
    launcher.stars = [("barn", "Barn book"), ("health", "Check health"), ("undo", "Undo last apply")]
        .map(|(id, name)| atlas_core::launch::Listed { id: id.into(), name: name.into(), about: "Invented".into(), sudo: id == "undo" })
        .to_vec();
    let shelf = Shelf::new(Some(dir.join("levels.json")), Some(dir.join("mine.json")));
    (dir, Machine::new(Some("Barn office".into()), shelf, false), launcher)
}

#[test]
fn arrows_go_along_in_and_out_at_every_width() {
    let (dir, _, mut launcher) = at_home("arrows");
    for width in [320.0, 700.0, 1200.0, 3000.0] {
        let shelf = Shelf::new(Some(dir.join("levels.json")), Some(dir.join("mine.json")));
        let (ctx, mut v) = (egui::Context::default(), Machine::new(Some("Barn office".into()), shelf, false));
        for (k, want) in [
            (Key::ArrowLeft, &["Work"][..]),
            (Key::ArrowRight, &["Care"]),
            (Key::ArrowUp, &["Care", "Check health"]),
            (Key::ArrowRight, &["Care", "Undo last apply"]),
            (Key::ArrowRight, &["Care", "Undo last apply"]),
            (Key::ArrowUp, &["Care", "Undo last apply"]),
            (Key::ArrowDown, &["Care"]),
            (Key::ArrowDown, &["Care"]),
            (Key::Enter, &["Care", "Undo last apply"]),
            (Key::Escape, &["Care"]),
        ] {
            assert!(!frame(&ctx, &mut v, &mut launcher, k, width));
            assert_eq!(place(&v), want, "{k:?} at {width}");
        }
        // held down, up and down move one level only
        press(&ctx, &mut v, &mut launcher, vec![key(Key::ArrowUp, true, false)], width);
        assert_eq!(place(&v), ["Care"]);
    }
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn a_row_runs_left_to_right_and_keeps_the_chosen_star_in_view() {
    for (width, count) in [(320.0, 1), (320.0, 30), (1200.0, 4), (1200.0, 30), (3000.0, 9)] {
        let area = Rect::from_min_size(Pos2::ZERO, vec2(width, 400.0));
        for on in 0..count {
            let row = row(area, count, on, 1.4);
            assert!(row.windows(2).all(|p| p[1].x - p[0].x > 120.0));
            assert!(area.contains(row[on]) && row[on].y < 200.0, "{on} of {count} at {width}: {:?}", row[on]);
        }
    }
}

#[test]
fn typing_finds_and_the_key_that_ends_it_does_nothing_else() {
    let (dir, mut v, mut launcher) = at_home("find");
    let ctx = egui::Context::default();
    let text = |t: &str| egui::Event::Text(t.into());
    // two letters in the first frame, the third in the box
    press(&ctx, &mut v, &mut launcher, vec![text("u"), text("n")], 1200.0);
    press(&ctx, &mut v, &mut launcher, vec![text("d")], 1200.0);
    assert_eq!((place(&v), v.words.as_deref()), (vec!["Care", "Undo last apply"], Some("und")));
    // an arrow belongs to the box while it is open, and the key that closes it neither opens nor leaves
    frame(&ctx, &mut v, &mut launcher, Key::ArrowLeft, 1200.0);
    assert_eq!(place(&v), ["Care", "Undo last apply"]);
    for end in [Key::Enter, Key::Escape] {
        frame(&ctx, &mut v, &mut launcher, end, 1200.0);
        assert_eq!((place(&v), &v.words, v.said.as_str()), (vec!["Care", "Undo last apply"], &None, ""), "{end:?}");
        press(&ctx, &mut v, &mut launcher, vec![text("u")], 1200.0);
        press(&ctx, &mut v, &mut launcher, vec![], 1200.0);
    }
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn arranging_is_kept_for_the_next_start() {
    let (dir, mut v, mut launcher) = at_home("arrange");
    let ctx = egui::Context::default();
    frame(&ctx, &mut v, &mut launcher, Key::F24, 1200.0);
    v.act(Do::Arrange, &mut launcher);
    press(&ctx, &mut v, &mut launcher, vec![key(Key::ArrowRight, false, true)], 1200.0);
    v.act(Do::Colours, &mut launcher);
    v.act(Do::Text, &mut launcher);
    v.act(Do::Motion, &mut launcher);
    frame(&ctx, &mut v, &mut launcher, Key::Escape, 1200.0);
    assert!(!v.sky.as_ref().unwrap().arranging, "Esc ends arranging first");
    let shelf = Shelf::new(Some(dir.join("levels.json")), Some(dir.join("mine.json")));
    let mut again = Machine::new(Some("Barn office".into()), shelf, false);
    frame(&ctx, &mut again, &mut launcher, Key::ArrowLeft, 1200.0);
    let sky = again.sky.as_ref().unwrap();
    assert_eq!(sky.level().iter().map(|&i| sky.stars[i].name.as_str()).collect::<Vec<_>>(), ["Care", "Work", "Desktop"]);
    assert_eq!((sky.arrangement.colours, sky.arrangement.text, sky.arrangement.still), (Colours::Dusk, 1, true));
    // a folder that cannot be written is said, and nothing is lost on screen
    again.shelf.arrangement = Some(dir.join("levels.json/x"));
    again.act(Do::Text, &mut launcher);
    assert!(again.said.contains("could not be saved"));
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn every_choice_of_colours_can_be_read() {
    let light = |c: Color32| {
        let part = |v: u8| { let v = v as f32 / 255.0; if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) } };
        0.2126 * part(c.r()) + 0.7152 * part(c.g()) + 0.0722 * part(c.b())
    };
    let themes = atlas_theme::Registry::builtin();
    for colours in [Colours::Night, Colours::Dusk, Colours::Plain] {
        let l = Look::of(themes.default_theme(), colours, 0);
        for (front, back) in [(l.ink, l.sky), (l.muted, l.sky), (l.accent, l.sky), (l.password, l.sky), (l.ink, l.panel), (l.muted, l.panel), (l.accent, l.panel), (l.sky, l.accent)] {
            let (a, b) = (light(front).max(light(back)), light(front).min(light(back)));
            assert!((a + 0.05) / (b + 0.05) >= 4.5, "{colours:?}: {front:?} on {back:?}");
        }
    }
}

#[test]
fn home_offers_no_way_back_and_refuses_flags_that_need_a_map() {
    let ctx = egui::Context::default();
    let mut launcher = Launcher::default();
    assert!(frame(&ctx, &mut Machine::new(None, Shelf::default(), false), &mut launcher, Key::Escape, 1200.0));
    assert!(!frame(&ctx, &mut Machine::new(Some("Barn office".into()), Shelf::default(), false), &mut launcher, Key::Escape, 1200.0));

    let parse = |flags: &[&str]| crate::args::Args::parse(["atlas"].iter().chain(flags).map(|s| s.to_string()));
    assert!(parse(&["--home"]).unwrap().home);
    assert!(parse(&["--home", "--launcher", "x", "--theme", "galaxy", "--size", "800x600"]).is_ok());
    for flags in [&["--home", "--kernels", "x"][..], &["--home", "--claim", "x"], &["--home", "--os"], &["--home", "--support"], &["--home", "--palette"], &["--home", "--search", "x"], &["--home", "--sweep", "x"]] {
        assert!(parse(flags).unwrap_err().starts_with("--home has no map"), "{flags:?}");
    }
    let named = parse(&["--home", "--title", "Barn office", "--software"]).unwrap();
    assert_eq!((named.title.as_deref(), named.software), (Some("Barn office"), true));
    for flags in [&["--title", "x"][..], &["--software"], &["--machine", "--software"]] {
        assert!(parse(flags).unwrap_err().contains("belong to --home"), "{flags:?}");
    }
}

/// Every word on the screen, one frame at `time`.
fn words_at(ctx: &egui::Context, view: &mut Machine, launcher: &mut Launcher, time: f64, events: Vec<egui::Event>) -> Vec<String> {
    let input = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1200.0, 720.0))), events, time: Some(time), ..Default::default() };
    let themes = atlas_theme::Registry::builtin();
    let mut out = ctx.run_ui(input, |ui| {
        view.show(ui.ctx(), themes.default_theme(), launcher);
    });
    out.textures_delta.clear();
    out.shapes.iter().filter_map(|s| if let egui::Shape::Text(t) = &s.shape { Some(t.galley.text().to_string()) } else { None }).collect()
}

#[test]
fn a_switch_says_which_way_it_stands_and_is_asked_only_while_someone_is_here() {
    let path = std::env::temp_dir().join(format!("atlas-switch-{}.sock", std::process::id()));
    let listener = UnixListener::bind(&path).unwrap();
    let (tell, asked) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let mut states = ["\"off\"", "\"on\"", "null", "\"on\"", "7"].into_iter();
        while let Ok((mut client, _)) = listener.accept() {
            let mut line = String::new();
            BufReader::new(&client).read_line(&mut line).unwrap();
            if line.contains("list") {
                writeln!(client, "{}", r#"{"ok":true,"actions":[{"id":"snap","name":"Snapping","about":"A","sudo":false},{"id":"two","name":"Second","about":"B","sudo":false}]}"#).unwrap();
            } else {
                assert_eq!(line, "{\"op\":\"state\"}\n");
                writeln!(client, "{{\"ok\":true,\"states\":{{\"snap\":{}}}}}", states.next().unwrap()).unwrap();
                tell.send(()).unwrap();
            }
        }
    });
    let ctx = egui::Context::default();
    let mut launcher = connect(Some(&path));
    let mut view = Machine::default();
    let touch = || vec![egui::Event::PointerMoved(pos2(5.0, 5.0))];
    let settle = |launcher: &mut Launcher| {
        while launcher.waiting() {
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
    };
    let mut time = 0.0;
    for want in [Some("off"), Some("on"), None, Some("on"), None] {
        words_at(&ctx, &mut view, &mut launcher, time, touch());
        asked.recv_timeout(std::time::Duration::from_secs(10)).expect("it asks");
        settle(&mut launcher);
        let words = words_at(&ctx, &mut view, &mut launcher, time + 1.0, vec![]);
        assert!(words.iter().any(|w| w == "Snapping"), "{words:?}");
        let said: Vec<&str> = words.iter().map(String::as_str).filter(|w| ["on", "off"].contains(w)).collect();
        assert_eq!(said, want.into_iter().collect::<Vec<_>>());
        time += WATCH;
    }
    // nobody has touched it for over a minute, so it rests
    words_at(&ctx, &mut view, &mut launcher, time + 100.0, vec![]);
    assert!(!launcher.waiting() && asked.try_recv().is_err());
    std::fs::remove_file(&path).unwrap();
}

#[test]
fn keys_that_share_a_slow_frame_all_count_and_in_order() {
    let (dir, mut v, mut launcher) = at_home("batch");
    let ctx = egui::Context::default();
    // pressed and let go, as egui calls a second press without a release a key held down
    let taps = |keys: &[Key]| -> Vec<egui::Event> {
        let up = |k| egui::Event::Key { key: k, physical_key: None, pressed: false, repeat: false, modifiers: Default::default() };
        keys.iter().flat_map(|&k| [key(k, false, false), up(k)]).collect()
    };
    press(&ctx, &mut v, &mut launcher, taps(&[Key::ArrowRight, Key::ArrowUp, Key::ArrowRight]), 1200.0);
    assert_eq!(place(&v), ["Care", "Undo last apply"]);
    // the key after an open was meant for the window that opens; here none does, and the star stays
    press(&ctx, &mut v, &mut launcher, taps(&[Key::Enter, Key::ArrowLeft]), 1200.0);
    assert_eq!(place(&v), ["Care", "Undo last apply"]);
    assert!(v.said.contains("did not open"), "{}", v.said);
    // going in is no open, so the next key still counts
    press(&ctx, &mut v, &mut launcher, taps(&[Key::ArrowDown, Key::Enter, Key::ArrowLeft]), 1200.0);
    assert_eq!(place(&v), ["Care", "Check health"]);
    let ba = ["b", "a"].map(|c| egui::Event::Text(c.into())).to_vec();
    // letters after a move open the box, and an arrow after them is the box's own
    press(&ctx, &mut v, &mut launcher, [taps(&[Key::ArrowDown]), ba, taps(&[Key::ArrowRight])].concat(), 1200.0);
    assert_eq!((place(&v), v.words.as_deref()), (vec!["Work", "Barn book"], Some("ba")));
    std::fs::remove_dir_all(dir).unwrap();
}
