// Role: the palette and This machine's link to Research_OS's launcher: at start it asks which actions the launcher allows, and Enter
//   on one of them asks the launcher to open that action's window.
// Contract: `connect(path)` asks the socket `--launcher` names, or the launcher's own path under XDG_RUNTIME_DIR, for
//   the allowlist, and returns a `Launcher` that is empty with a note when none answers. `can_open(id)` says whether
//   Enter opens it; `open(id)` returns Ok(id) when the window opened, or the launcher's reason. `ask_states()` asks,
//   on a thread so the screen never waits, which way the switches stand; `waiting()` takes the answer into `states`.
// Invariant: the app starts no process. It sends an id to the launcher, whose window shows its commands and keeps its
//   prompts [ruling: operator, 2026-12-12]; an id the launcher did not list is never sent.

use atlas_core::launch::{LIST_LINE, Listed, STATE_LINE, ask, ask_for, launcher_socket, parse_answer, parse_stars, parse_states, run_line};
use bevy::prelude::*;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::mpsc::{Receiver, TryRecvError, channel};

/// A little longer than the launcher gives its own question to the desktop.
const STATE_WAIT: std::time::Duration = std::time::Duration::from_secs(25);

type States = HashMap<String, Option<bool>>;

#[derive(Resource, Default)]
pub struct Launcher {
    socket: Option<PathBuf>,
    pub stars: Vec<Listed>,
    /// why nothing opens from the palette, shown there
    pub note: Option<String>,
    /// which way each switch stands, by id; None where nobody could tell
    pub states: States,
    asked: Option<Mutex<Receiver<Result<States, String>>>>,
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

    pub fn ask_states(&mut self) {
        let Some(socket) = self.socket.clone().filter(|_| self.asked.is_none()) else { return };
        let (tell, hear) = channel();
        std::thread::spawn(move || tell.send(ask_for(&socket, STATE_LINE, STATE_WAIT).and_then(|t| parse_states(&t))));
        self.asked = Some(Mutex::new(hear));
    }

    /// True while a question is out. A failed answer leaves every switch unknown, never as it last was.
    pub fn waiting(&mut self) -> bool {
        let Some(asked) = &mut self.asked else { return false };
        match asked.get_mut().map_err(|_| TryRecvError::Disconnected).and_then(|hear| hear.try_recv()) {
            Err(TryRecvError::Empty) => return true,
            Ok(Ok(states)) => self.states = states,
            _ => self.states.values_mut().for_each(|s| *s = None),
        }
        self.asked = None;
        false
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
