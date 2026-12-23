// Role: checks the map's command table and the actions list it reads from Research_OS (U6).
// Contract: `cargo test -p atlas-core`; the actions list here is invented (named so) in the shape
//   Research_OS's buttons.nix writes; the app's own actions reader is read as text to pin that it
//   neither copies the list nor runs anything.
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
    assert!(!APP_ACTIONS.contains("UnixStream") && !APP_LAUNCH.contains("UnixStream"), "the socket is opened in atlas-core's launch.rs alone");
    assert!(APP_LAUNCH.contains("open_window(socket, id)") && CORE_LAUNCH.contains("let line = run_line(id)"), "a run request is built by the checked run_line");
}
