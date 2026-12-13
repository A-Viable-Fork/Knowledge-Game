// Role: reads the node's routine actions for the command palette (U6), from the list Research_OS
//   writes at `ACTIONS_PATH`, or from the file `--actions` names.
// Contract: `load(path)` returns the list, or an empty list with a note that says why (no list on
//   this machine, or a list in another shape). It never fails the app.
// Invariant: the list is read each start, never copied into the source, and nothing here runs an
//   action: opening one goes through the launcher (launch.rs), never a process of this app.

use atlas_core::commands::{ACTIONS_PATH, Action, parse_actions};
use bevy::prelude::*;
use std::path::Path;

#[derive(Resource, Default)]
pub struct Actions {
    pub list: Vec<Action>,
    /// why the list is empty, shown in the palette
    pub note: Option<String>,
}

pub fn load(path: Option<&Path>) -> Actions {
    let p = path.unwrap_or(Path::new(ACTIONS_PATH));
    match std::fs::read_to_string(p) {
        Ok(text) => match parse_actions(&text) {
            Ok(list) => Actions { list, note: None },
            Err(e) => Actions { list: Vec::new(), note: Some(format!("{}: {e}", p.display())) },
        },
        Err(_) => Actions { list: Vec::new(), note: Some(format!("No actions list at {}; Research_OS writes one there.", p.display())) },
    }
}
