// Role: the palette and This machine's link to Research_OS's launcher: at start it asks which actions the launcher allows, and Enter
//   on one of them asks the launcher to open that action's window.
// Contract: `connect(path)` asks the socket `--launcher` names, or the launcher's own path under XDG_RUNTIME_DIR, for
//   the allowlist, and returns a `Launcher` that is empty with a note when none answers. `can_open(id)` says whether
//   Enter opens it; `open(id)` returns Ok(id) when the window opened, or the launcher's reason.
// Invariant: the app starts no process. It sends an id to the launcher, whose window shows its commands and keeps its
//   prompts [ruling: operator, 2026-12-12]; an id the launcher did not list is never sent.

use atlas_core::launch::{LIST_LINE, Listed, ask, launcher_socket, parse_answer, parse_stars, run_line};
use bevy::prelude::*;
use std::path::{Path, PathBuf};

#[derive(Resource, Default)]
pub struct Launcher {
    socket: Option<PathBuf>,
    pub stars: Vec<Listed>,
    /// why nothing opens from the palette, shown there
    pub note: Option<String>,
}

pub fn connect(path: Option<&Path>) -> Launcher {
    let socket = path.map(Path::to_path_buf).or_else(|| std::env::var_os("XDG_RUNTIME_DIR").map(|d| launcher_socket(Path::new(&d))));
    let mut launcher = Launcher { socket, ..Default::default() };
    launcher.refresh();
    launcher
}

impl Launcher {
    pub fn refresh(&mut self) {
        self.stars.clear();
        let Some(socket) = &self.socket else {
            self.note = Some("No launcher address. XDG_RUNTIME_DIR is unset.".into());
            return;
        };
        match ask(socket, LIST_LINE).and_then(|t| parse_stars(&t)) {
            Ok(stars) => {
                self.stars = stars;
                self.note = None;
            }
            Err(e) => self.note = Some(e),
        }
    }

    pub fn can_open(&self, id: &str) -> bool {
        self.socket.is_some() && self.stars.iter().any(|row| row.id == id)
    }

    pub fn open(&self, id: &str) -> Result<String, String> {
        let socket = self.socket.as_ref().ok_or("no launcher is running")?;
        if !self.can_open(id) {
            return Err(format!("{id} is not on the launcher's allowlist"));
        }
        let opened = parse_answer(&ask(socket, &run_line(id)?)?)?;
        if opened != id {
            return Err("the launcher answered for another action".into());
        }
        Ok(opened)
    }
}
