// Role: the palette's link to Research_OS's launcher: at start it asks which actions the launcher allows, and Enter
//   on one of them asks the launcher to open that action's window.
// Contract: `connect(path)` asks the socket `--launcher` names, or the launcher's own path under XDG_RUNTIME_DIR, for
//   the allowlist, and returns a `Launcher` that is empty with a note when none answers. `can_open(id)` says whether
//   Enter opens it; `open(id)` returns Ok(id) when the window opened, or the launcher's reason.
// Invariant: the app starts no process. It sends an id to the launcher, whose window shows its commands and keeps its
//   prompts [ruling: operator, 2026-12-12]; an id the launcher did not list is never sent.

use atlas_core::launch::{LIST_LINE, ask, launcher_socket, parse_answer, parse_list, run_line};
use bevy::prelude::*;
use std::collections::HashSet;
use std::path::{Path, PathBuf};

#[derive(Resource, Default)]
pub struct Launcher {
    socket: Option<PathBuf>,
    ids: HashSet<String>,
    /// why nothing opens from the palette, shown there
    pub note: Option<String>,
}

pub fn connect(path: Option<&Path>) -> Launcher {
    let socket = path.map(Path::to_path_buf).or_else(|| std::env::var_os("XDG_RUNTIME_DIR").map(|d| launcher_socket(Path::new(&d))));
    let Some(socket) = socket else {
        return Launcher { note: Some("No launcher on this desktop; actions run from the Research OS menu.".into()), ..Default::default() };
    };
    match ask(&socket, LIST_LINE).and_then(|t| parse_list(&t)) {
        Ok(ids) => Launcher { socket: Some(socket), ids: ids.into_iter().collect(), note: None },
        Err(e) => Launcher { note: Some(format!("{e}; actions run from the Research OS menu.")), ..Default::default() },
    }
}

impl Launcher {
    pub fn can_open(&self, id: &str) -> bool {
        self.socket.is_some() && self.ids.contains(id)
    }

    pub fn open(&self, id: &str) -> Result<String, String> {
        let socket = self.socket.as_ref().ok_or("no launcher is running")?;
        if !self.ids.contains(id) {
            return Err(format!("{id} is not on the launcher's allowlist"));
        }
        ask(socket, &run_line(id)?).and_then(|t| parse_answer(&t))
    }
}
