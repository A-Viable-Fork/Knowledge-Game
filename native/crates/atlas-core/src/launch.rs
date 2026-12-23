// Role: the wire to Research_OS's launcher (src/launcher.mjs there): the requests and replies shared by the palette
//   and This machine, with one socket client.
// Contract: `launcher_socket(runtime_dir)` is where the launcher listens. `LIST_LINE` asks for the allowlist;
//   `run_line(id)` asks to open one action's window. `parse_stars` keeps the four public fields, `parse_list` returns
//   the ids the launcher allows; `parse_answer(text)` returns Ok(id) for an opened window or Err(why). Both refuse any
//   other shape with a message. `ask(socket, line)` (Unix only) writes one line to the socket and reads the one-line
//   answer, with timeouts, and is the only I/O here. `STATE_LINE` asks which way each task that is a switch stands;
//   `parse_states` keeps them by id, with None where the launcher could not tell.
// Invariant: a request carries an op and an id and nothing more; nothing here starts a process. The app asks the
//   launcher, and the launcher's window shows its commands and keeps its prompts [ruling: operator, 2026-12-12].

use serde::Deserialize;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::Duration;

pub const LIST_LINE: &str = "{\"op\":\"list\"}\n";

pub const STATE_LINE: &str = "{\"op\":\"state\"}\n";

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
    let line = format!("{{\"op\":\"run\",\"id\":\"{id}\"}}\n");
    if line.len() > 1024 {
        return Err("the action id exceeds the launcher's request limit".into());
    }
    Ok(line)
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Listed {
    pub id: String,
    pub name: String,
    pub about: String,
    pub sudo: bool,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ListAnswer {
    ok: bool,
    actions: Option<Vec<Listed>>,
    why: Option<String>,
}

pub fn parse_list(text: &str) -> Result<Vec<String>, String> {
    Ok(parse_stars(text)?.into_iter().map(|a| a.id).collect())
}

pub fn parse_stars(text: &str) -> Result<Vec<Listed>, String> {
    let a: ListAnswer = serde_json::from_str(text.trim())
        .map_err(|e| format!("the launcher answered in another shape: {e}"))?;
    match (a.ok, a.actions, a.why) {
        (true, Some(list), None) => {
            let mut seen = std::collections::HashSet::new();
            for row in &list {
                run_line(&row.id)?;
                if row.name.trim().is_empty() || !seen.insert(&row.id) {
                    return Err("the launcher listed an empty name or repeated id".into());
                }
            }
            Ok(list)
        }
        (false, None, Some(why)) => Err(why),
        _ => Err("the launcher answered in another shape".into()),
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct StateAnswer {
    ok: bool,
    states: Option<HashMap<String, Option<Stands>>>,
    why: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "lowercase")]
enum Stands {
    On,
    Off,
}

pub fn parse_states(text: &str) -> Result<HashMap<String, Option<bool>>, String> {
    let a: StateAnswer = serde_json::from_str(text.trim())
        .map_err(|e| format!("the launcher answered in another shape: {e}"))?;
    match (a.ok, a.states, a.why) {
        (true, Some(states), None) => Ok(states.into_iter().map(|(id, s)| (id, s.map(|s| matches!(s, Stands::On)))).collect()),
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

#[cfg(unix)]
pub fn ask(socket: &Path, line: &str) -> Result<String, String> {
    ask_for(socket, line, Duration::from_secs(3))
}

/// `ask`, waiting as long as it says: for a question asked on a thread, where a slow desktop's late answer still counts.
#[cfg(unix)]
pub fn ask_for(socket: &Path, line: &str, wait: Duration) -> Result<String, String> {
    use std::io::{BufRead, BufReader, Read, Write};
    use std::os::unix::net::UnixStream;
    let mut s = UnixStream::connect(socket).map_err(|e| format!("no launcher at {}: {e}", socket.display()))?;
    s.set_read_timeout(Some(wait)).map_err(|e| e.to_string())?;
    s.set_write_timeout(Some(Duration::from_secs(3))).map_err(|e| e.to_string())?;
    s.write_all(line.as_bytes()).map_err(|e| e.to_string())?;
    let mut out = String::new();
    // Only requests have the 1024-byte limit. Bound a broken peer without truncating normal lists.
    BufReader::new(s.take(1024 * 1024)).read_line(&mut out).map_err(|e| e.to_string())?;
    if !out.ends_with('\n') {
        return Err("incomplete launcher answer or reply over 1 MiB".into());
    }
    Ok(out)
}

#[cfg(not(unix))]
pub fn ask_for(_socket: &Path, _line: &str, _wait: Duration) -> Result<String, String> {
    Err("launching needs a Unix desktop".into())
}

#[cfg(not(unix))]
pub fn ask(_socket: &Path, _line: &str) -> Result<String, String> {
    Err("launching needs a Unix desktop".into())
}
