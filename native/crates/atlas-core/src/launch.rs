// Role: the wire to Research_OS's launcher (src/launcher.mjs there): the lines the palette sends and the answers it
//   reads, as pure functions with no I/O.
// Contract: `launcher_socket(runtime_dir)` is where the launcher listens. `LIST_LINE` asks for the allowlist;
//   `run_line(id)` asks to open one action's window and refuses any id outside [a-z0-9-]+. `parse_list(text)` returns
//   the ids the launcher allows; `parse_answer(text)` returns Ok(id) for an opened window or Err(why). Both refuse any
//   other shape with a message.
// Invariant: a request carries an op and an id and nothing more; nothing here starts a process. The app asks the
//   launcher, and the launcher's window shows its commands and keeps its prompts [ruling: operator, 2026-12-12].

use serde::Deserialize;
use std::path::{Path, PathBuf};

pub const LIST_LINE: &str = "{\"op\":\"list\"}\n";

pub fn launcher_socket(runtime_dir: &Path) -> PathBuf {
    runtime_dir.join("research-os").join("launcher.sock")
}

fn valid_id(id: &str) -> bool {
    !id.is_empty()
        && id
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

pub fn run_line(id: &str) -> Result<String, String> {
    if !valid_id(id) {
        return Err(format!("{id:?} is not an action id (a-z, 0-9 and -)"));
    }
    Ok(format!("{{\"op\":\"run\",\"id\":\"{id}\"}}\n"))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Listed {
    id: String,
    #[allow(dead_code)]
    name: String,
    #[allow(dead_code)]
    about: String,
    #[allow(dead_code)]
    sudo: bool,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ListAnswer {
    ok: bool,
    actions: Option<Vec<Listed>>,
    why: Option<String>,
}

pub fn parse_list(text: &str) -> Result<Vec<String>, String> {
    let a: ListAnswer = serde_json::from_str(text.trim())
        .map_err(|e| format!("the launcher answered in another shape: {e}"))?;
    match (a.ok, a.actions, a.why) {
        (true, Some(list), None) => {
            let ids: Vec<String> = list.into_iter().map(|l| l.id).collect();
            if ids.iter().all(|i| valid_id(i)) {
                Ok(ids)
            } else {
                Err("the launcher listed an id outside a-z, 0-9 and -".into())
            }
        }
        (false, None, Some(why)) => Err(why),
        _ => Err("the launcher answered in another shape".into()),
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RunAnswer {
    ok: bool,
    id: Option<String>,
    why: Option<String>,
}

pub fn parse_answer(text: &str) -> Result<String, String> {
    let a: RunAnswer = serde_json::from_str(text.trim())
        .map_err(|e| format!("the launcher answered in another shape: {e}"))?;
    match (a.ok, a.id, a.why) {
        (true, Some(id), None) => Ok(id),
        (false, None, Some(why)) => Err(why),
        _ => Err("the launcher answered in another shape".into()),
    }
}
