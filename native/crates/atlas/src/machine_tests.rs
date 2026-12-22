// Role: drive the galaxy with keyboard input and an invented launcher on a private test socket.
// Contract: cargo test -p atlas. No graphical session needed.
// Invariant: the stand-in records requests and opens nothing.

use super::*;
use crate::launch::connect;
use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::UnixListener;

fn frame(ctx: &egui::Context, view: &mut Machine, launcher: &mut Launcher, key: Key, width: f32) -> bool {
    let input = egui::RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(width, 720.0))),
        events: vec![egui::Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Default::default(),
        }],
        ..Default::default()
    };
    let themes = atlas_theme::Registry::builtin();
    let mut back = false;
    let mut out = ctx.run_ui(input, |ui| back = view.show(ui.ctx(), themes.default_theme(), launcher));
    out.textures_delta.clear(); // headless input test
    back
}

#[test]
fn enter_asks_for_the_selected_star_once_and_keeps_the_refusal_visible() {
    let path = std::env::temp_dir().join(format!("atlas-machine-{}.sock", std::process::id()));
    let listener = UnixListener::bind(&path).unwrap();
    let server = std::thread::spawn(move || {
        for (request, reply) in [
            (
                r#"{"op":"list"}"#,
                r#"{"ok":true,"actions":[{"id":"one","name":"First","about":"A","sudo":false},{"id":"two","name":"Second","about":"B","sudo":true}]}"#,
            ),
            (
                r#"{"op":"run","id":"two"}"#,
                r#"{"ok":false,"why":"its window is already open"}"#,
            ),
            (r#"{"op":"list"}"#, r#"{"ok":false,"why":"offline"}"#),
        ] {
            let (mut client, _) = listener.accept().unwrap();
            let mut line = String::new();
            BufReader::new(&client).read_line(&mut line).unwrap();
            assert_eq!(line, format!("{request}\n"));
            writeln!(client, "{reply}").unwrap();
        }
    });
    let ctx = egui::Context::default();
    let mut launcher = connect(Some(&path));
    assert!(launcher.open("unlisted").is_err());
    let mut view = Machine::default();
    assert!(!frame(&ctx, &mut view, &mut launcher, Key::ArrowRight, 1200.0));
    assert_eq!(view.selected, 1);
    assert!(view.result.is_none());
    frame(&ctx, &mut view, &mut launcher, Key::Enter, 1200.0);
    assert_eq!(view.result, Some(Err("its window is already open".into())));
    frame(&ctx, &mut view, &mut launcher, Key::Enter, 1200.0); // held down
    assert_eq!(view.result, Some(Err("its window is already open".into())));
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

#[test]
fn arrows_reach_every_star_across_pages_and_wrap() {
    let mut view = Machine::default();
    for i in 0..21 {
        assert_eq!(view.selected, i);
        view.step(21, true);
    }
    assert_eq!(view.selected, 0);
    view.step(21, false);
    assert_eq!(view.selected, 20);
}

#[test]
fn home_offers_no_way_back_and_refuses_flags_that_need_a_map() {
    let ctx = egui::Context::default();
    let mut launcher = Launcher::default();
    assert!(frame(&ctx, &mut Machine::new(None), &mut launcher, Key::Escape, 1200.0));
    assert!(!frame(&ctx, &mut Machine::new(Some("Barn office".into())), &mut launcher, Key::Escape, 1200.0));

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
