// Role: tests of the launcher wire (atlas-core launch.rs) against the shapes Research_OS's launcher writes.
// Contract: `cargo test -p atlas-core --test launch`.
// Invariant: every id here is invented or one of the module's built-in ids; the one socket is a stand-in in the
//   system temp directory.

use atlas_core::launch::{LIST_LINE, ask, launcher_socket, parse_answer, parse_list, run_line};
use std::path::Path;

#[test]
fn the_socket_is_the_launchers_own_path() {
    assert_eq!(
        launcher_socket(Path::new("/run/user/1000")),
        Path::new("/run/user/1000/research-os/launcher.sock")
    );
}

#[test]
fn a_request_carries_an_op_and_an_id_and_nothing_more() {
    assert_eq!(LIST_LINE, "{\"op\":\"list\"}\n");
    assert_eq!(
        run_line("gate").unwrap(),
        "{\"op\":\"run\",\"id\":\"gate\"}\n"
    );
    for bad in [
        "",
        "Gate",
        "gate;rm -rf ~",
        "gate\",\"args\":[\"x",
        "../gate",
        "gate\n",
    ] {
        assert!(run_line(bad).is_err(), "{bad:?} must be refused");
    }
}

#[test]
fn the_list_gives_ids_and_refuses_another_shape() {
    let ok = r#"{"ok":true,"actions":[{"id":"gate","name":"Run the gate","about":"Runs checks","sudo":false},{"id":"apply","name":"Apply","about":"Rebuilds","sudo":true}]}"#;
    assert_eq!(
        parse_list(ok).unwrap(),
        vec!["gate".to_string(), "apply".to_string()]
    );
    assert_eq!(
        parse_list(r#"{"ok":false,"why":"list takes no other field"}"#).unwrap_err(),
        "list takes no other field"
    );
    assert!(parse_list(r#"{"ok":true,"actions":[{"id":"gate","name":"G","about":"","sudo":false,"window":"/nix/store/x"}]}"#).is_err(), "a path is never accepted");
    assert!(
        parse_list(r#"{"ok":true,"actions":[{"id":"Gate;x","name":"G","about":"","sudo":false}]}"#)
            .is_err()
    );
    assert!(parse_list(r#"{"ok":true}"#).is_err());
    assert!(parse_list("not json").is_err());
}

#[test]
fn a_run_answer_is_an_opened_id_or_a_reason() {
    assert_eq!(
        parse_answer("{\"ok\":true,\"id\":\"gate\"}\n").unwrap(),
        "gate"
    );
    assert_eq!(
        parse_answer(r#"{"ok":false,"why":"its window is already open"}"#).unwrap_err(),
        "its window is already open"
    );
    assert!(parse_answer(r#"{"ok":true,"id":"gate","run":"sh"}"#).is_err());
    assert!(parse_answer(r#"{"ok":true}"#).is_err());
}

#[cfg(unix)]
#[test]
fn ask_sends_one_line_and_reads_the_answer() {
    use std::io::{BufRead, BufReader, Write};
    use std::os::unix::net::UnixListener;
    let dir = std::env::temp_dir().join(format!("atlas-launch-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let sock = dir.join("launcher.sock");
    let _ = std::fs::remove_file(&sock);
    let listener = UnixListener::bind(&sock).unwrap();
    let stand_in = std::thread::spawn(move || {
        let (s, _) = listener.accept().unwrap();
        let mut line = String::new();
        BufReader::new(&s).read_line(&mut line).unwrap();
        (&s).write_all(b"{\"ok\":true,\"id\":\"gate\"}\n").unwrap();
        line
    });
    let got = ask(&sock, &run_line("gate").unwrap()).and_then(|t| parse_answer(&t));
    assert_eq!(got.unwrap(), "gate");
    assert_eq!(stand_in.join().unwrap(), "{\"op\":\"run\",\"id\":\"gate\"}\n");
    assert!(ask(&dir.join("absent.sock"), LIST_LINE).unwrap_err().starts_with("no launcher at"));
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn action_stars_keep_the_launchers_order_labels_and_password_flag() {
    use atlas_core::launch::parse_stars;
    let row = r#"{"id":"invented","name":"Invented star","about":"A test only","sudo":true}"#;
    let list = |rows: &str| format!(r#"{{"ok":true,"actions":[{rows}]}}"#);
    let stars = parse_stars(&list(&format!("{row},{}", row.replace("invented", "second")))).unwrap();
    assert_eq!(stars[0].name, "Invented star");
    assert_eq!(stars[0].about, "A test only");
    assert!(stars[0].sudo);
    assert_eq!(stars[1].id, "second");
    assert!(parse_stars(&list("")).unwrap().is_empty());
    for bad in [
        format!("{row},{row}"),
        row.replace("invented", "../x"),
        row.replace("Invented star", " "),
        row.replace("true", r#"true,"command":"invented""#),
        row.replace("true", "1"),
    ] {
        assert!(parse_stars(&list(&bad)).is_err(), "{bad}");
    }
    assert_eq!(parse_stars(r#"{"ok":false,"why":"unavailable"}"#).unwrap_err(), "unavailable");
    assert!(run_line(&"x".repeat(1024)).is_err());
}

#[cfg(unix)]
#[test]
fn the_socket_reads_a_full_list_and_rejects_truncated_answers() {
    use std::io::{BufRead, BufReader, Write};
    use std::os::unix::net::UnixListener;
    use atlas_core::launch::parse_stars;
    let dir = std::env::temp_dir().join(format!("atlas-stars-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let sock = dir.join("stand-in.sock");
    let listener = UnixListener::bind(&sock).unwrap();
    let server = std::thread::spawn(move || {
        for reply in [
            format!("{{\"ok\":true,\"actions\":[{{\"id\":\"test\",\"name\":\"Test\",\"about\":\"{}\",\"sudo\":false}}]}}\n", "a".repeat(6000)),
            "{\"ok\":true,\"actions\":[]}".to_string(),
        ] {
            let (mut s, _) = listener.accept().unwrap();
            let mut line = String::new();
            BufReader::new(&s).read_line(&mut line).unwrap();
            assert_eq!(line, "{\"op\":\"list\"}\n");
            s.write_all(reply.as_bytes()).unwrap();
        }
    });
    assert_eq!(parse_stars(&ask(&sock, LIST_LINE).unwrap()).unwrap()[0].about.len(), 6000);
    assert!(ask(&sock, LIST_LINE).is_err());
    server.join().unwrap();
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn a_switch_is_on_off_or_unknown_and_nothing_else() {
    use atlas_core::launch::parse_states;
    let states = parse_states(r#"{"ok":true,"states":{"a":"on","b":"off","c":null}}"#).unwrap();
    assert_eq!((states["a"], states["b"], states["c"]), (Some(true), Some(false), None));
    for bad in [r#"{"ok":true,"states":{"a":"maybe"}}"#, r#"{"ok":true}"#, r#"{"ok":true,"states":{},"run":"x"}"#, "on"] {
        assert!(parse_states(bad).is_err(), "{bad}");
    }
    assert_eq!(parse_states(r#"{"ok":false,"why":"the op must be list or run"}"#).unwrap_err(), "the op must be list or run");
}

#[cfg(unix)]
#[test]
fn it_says_a_window_did_not_open_only_when_that_is_known() {
    use atlas_core::launch::open_window;
    use std::io::{BufRead, BufReader, Write};
    let dir = std::env::temp_dir().join(format!("atlas-open-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let sock = dir.join("launcher.sock");
    let listener = std::os::unix::net::UnixListener::bind(&sock).unwrap();
    // None hangs up after the request, as a launcher that is restarted would; the last one answers too late
    let replies = [
        Some(r#"{"ok":true,"id":"gate"}"#),
        Some(r#"{"ok":false,"why":"gate is not on the allowlist"}"#),
        Some(r#"{"ok":false,"why":"its window is already open"}"#),
        Some(r#"{"ok":false,"why":"the desktop did not answer in time, so its window may still open"}"#),
        Some(r#"{"ok":true,"id":"other"}"#),
        Some("nonsense"),
        None,
        Some("late"),
    ];
    let server = std::thread::spawn(move || {
        for reply in replies {
            let (mut c, _) = listener.accept().unwrap();
            BufReader::new(&c).read_line(&mut String::new()).unwrap();
            match reply {
                Some("late") => std::thread::sleep(std::time::Duration::from_secs(4)),
                Some(text) => writeln!(c, "{text}").unwrap(),
                None => {}
            }
        }
    });
    assert_eq!(open_window(&sock, "gate"), Ok(()));
    assert_eq!(open_window(&sock, "gate").unwrap_err(), "Its window did not open: gate is not on the allowlist");
    assert_eq!(open_window(&sock, "gate").unwrap_err(), "Its window is already open.");
    for case in ["the desktop was silent", "another id", "nonsense", "hung up", "too late"] {
        let said = open_window(&sock, "gate").unwrap_err();
        assert!(said.contains("may still open") && !said.contains("did not open"), "{case}: {said}");
    }
    server.join().unwrap();
    assert!(open_window(&dir.join("absent.sock"), "gate").unwrap_err().starts_with("Its window did not open: no launcher at"));
    std::fs::remove_dir_all(&dir).unwrap();
}
