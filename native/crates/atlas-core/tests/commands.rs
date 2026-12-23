// Role: checks the map's command table and the actions list it reads from Research_OS (U6).
// Contract: `cargo test -p atlas-core`; the actions list here is invented (named so) in the shape
//   Research_OS's buttons.nix writes; the app's own actions reader is read as text to pin that it
//   neither copies the list nor runs anything. The search for a started program reads every source file as text, so it
//   is a tripwire against a slip, not proof against someone who means to hide one.
// Invariant: every command keeps one shortcut and one palette entry; an action is shown, never run.

use atlas_core::commands::*;
use std::collections::HashSet;

const INVENTED: &str = r#"[
  {"id":"invented-apply","name":"Invented apply","about":"An invented action that would need sudo.","sudo":true,"launcher":"research-os-invented-apply.desktop","command":"ros-invented-apply"},
  {"id":"invented-gate","name":"Invented gate","about":"An invented check.","sudo":false,"launcher":"research-os-invented-gate.desktop","command":"ros-invented-gate"}
]"#;

const APP_ACTIONS: &str = include_str!("../../atlas/src/actions.rs");
const APP_LAUNCH: &str = include_str!("../../atlas/src/launch.rs");
const CORE_LAUNCH: &str = include_str!("../src/launch.rs");

#[test]
fn every_command_has_one_key_and_one_palette_entry() {
    let keys: HashSet<char> = COMMANDS.iter().map(|d| d.key).collect();
    assert_eq!(keys.len(), COMMANDS.len(), "two commands share a key");
    let cmds: HashSet<Command> = COMMANDS.iter().map(|d| d.cmd).collect();
    assert_eq!(cmds.len(), COMMANDS.len(), "a command is listed twice");
    let all = palette("", &[]);
    assert_eq!(all.len(), COMMANDS.len());
    for d in COMMANDS {
        assert_eq!(for_key(d.key), Some(d.cmd), "{}", d.name);
        assert_eq!(for_key(d.key.to_ascii_lowercase()), Some(d.cmd), "{} in lower case", d.name);
        assert!(all.contains(&Entry::Command(d)), "{} has no palette entry", d.name);
        assert_eq!(palette(d.name, &[]).first(), Some(&Entry::Command(d)), "{} is found by its name", d.name);
    }
}

#[test]
fn the_palette_holds_the_map_commands_and_this_machine() {
    assert_eq!(for_key('M'), Some(Command::Machine));
    for c in [Command::FlyTo, Command::OpenCard, Command::Underground, Command::SwitchTheme] {
        assert!(COMMANDS.iter().any(|d| d.cmd == c), "{c:?}");
    }
}

#[test]
fn the_actions_list_is_read_in_research_os_shape() {
    let list = parse_actions(INVENTED).unwrap();
    assert_eq!(list.iter().map(|a| a.id.as_str()).collect::<Vec<_>>(), ["invented-apply", "invented-gate"]);
    assert!(list[0].sudo && !list[1].sudo);
    let found = palette("gate", &list);
    assert_eq!(found, vec![Entry::Action(&list[1])]);
    let every = palette("", &list);
    assert_eq!(every.len(), COMMANDS.len() + 2, "commands first, then every action in file order");
    assert_eq!(every[COMMANDS.len()], Entry::Action(&list[0]));
}

#[test]
fn a_list_in_another_shape_is_refused() {
    assert!(parse_actions(r#"[{"id":"x","name":"X","about":"","sudo":false,"launcher":"l","command":"c","run":"rm -rf /"}]"#).is_err(), "a shell line is never accepted");
    assert!(parse_actions(r#"{"id":"x"}"#).is_err());
    assert!(parse_actions(r#"[{"id":"","name":"X","about":"","sudo":false,"launcher":"l","command":"c"}]"#).is_err());
    assert_eq!(parse_actions("[]").unwrap(), vec![]);
}

/// What gives away a started program: the module, however it is imported, or a call on a command. Leaving the app with
/// `std::process::exit` and naming it by `std::process::id` start nothing.
fn starts_a_program(text: &str) -> Option<&'static str> {
    let text: String = text.split_whitespace().collect::<Vec<_>>().join("");
    let text = text.replace("std::process::exit(", "").replace("std::process::id()", "").replace("post_process::", "");
    ["process::", "std::process", "{process", ",process", ".status()", ".output()", "Command::new", "CommandExt", "libc::", "extern\"C\""].into_iter().find(|b| text.contains(b))
}

#[test]
fn the_search_for_a_started_program_finds_the_ways_to_write_one() {
    for planted in [
        "use std::{process::Command as Cmd}; Cmd::new(\"true\").status()",
        "std::process::Command::new(\"true\")",
        "use std::{fs, process}; process::Command::new(\"true\").spawn()",
        "use std :: process :: Command as C;",
        "use std::{\n    fs,\n    process as p,\n};",
        "fn f(mut c: X) { c.output() }",
    ] {
        assert!(starts_a_program(planted).is_some(), "{planted}");
    }
    assert_eq!(starts_a_program("std::process::exit(3); std::process::id(); use bevy::post_process::bloom::Bloom; commands.spawn(x)"), None);
}

#[test]
fn the_app_reads_the_list_and_starts_no_process() {
    assert!(APP_ACTIONS.contains("ACTIONS_PATH"), "the app reads the list from Research_OS's path");
    let galaxy = include_str!("../../atlas/src/machine.rs");
    assert!(!galaxy.contains("UnixStream") && !galaxy.contains("actions.json") && !galaxy.contains("crate::actions"));
    for (file, text) in [("atlas/src/machine.rs", galaxy), ("atlas/src/actions.rs", APP_ACTIONS), ("atlas/src/launch.rs", APP_LAUNCH), ("atlas-core/src/launch.rs", CORE_LAUNCH)] {
        // a thread, written out in full, is no process; every other spawn is refused
        let text = text.replace("std::thread::spawn(", "");
        for banned in ["std::process", "Command::new", "spawn(", "ros-", ".desktop"] {
            assert!(!text.contains(banned), "{file} must not contain {banned:?}");
        }
    }
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut read = 0;
    for folder in ["src", "../atlas/src"] {
        for file in std::fs::read_dir(root.join(folder)).unwrap().map(|f| f.unwrap().path()) {
            assert!(file.is_file(), "{} is a folder this check does not look into", file.display());
            if file.ends_with("machine_tests.rs") {
                continue;
            }
            let text = std::fs::read_to_string(&file).unwrap();
            // a file's own tests come last and may start stand-ins
            let shipped = text.split("#[cfg(test)]\nmod tests {").next().unwrap();
            let found = starts_a_program(shipped);
            assert!(found.is_none(), "{} must not contain {found:?}", file.display());
            read += 1;
        }
    }
    assert!(read > 20, "it found only {read} files");
    assert!(!APP_ACTIONS.contains("UnixStream") && !APP_LAUNCH.contains("UnixStream"), "the socket is opened in atlas-core's launch.rs alone");
    assert!(APP_LAUNCH.contains("open_window(socket, id)") && CORE_LAUNCH.contains("let line = run_line(id)"), "a run request is built by the checked run_line");
}
