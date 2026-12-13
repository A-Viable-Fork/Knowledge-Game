// Role: the map's commands as one table (U6): each command's name, its shortcut key and what it
//   does, the palette's filtering over those commands and the node's routine actions, and the
//   parser for the actions list Research_OS writes to /etc/research-os/actions.json.
// Contract: `COMMANDS` lists every command once, with a key no other command uses; `for_key(c)`
//   maps a key back to its command. `palette(query, actions)` returns the commands, then the
//   actions, whose name or about contains the case-folded query, in table order and file order.
//   `parse_actions(text)` reads the list as Research_OS writes it (id, name, about, sudo, launcher,
//   command) and refuses any other shape with a message.
// Invariant: an action is data the map shows; nothing here, and nothing in the app, runs it. The
//   list is read from the file each start, never copied into the source.

use serde::Deserialize;

/// Where Research_OS writes the node's actions list.
pub const ACTIONS_PATH: &str = "/etc/research-os/actions.json";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Command {
    Palette,
    FlyTo,
    OpenCard,
    Underground,
    SwitchTheme,
    Machine,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CommandDef {
    pub cmd: Command,
    /// the command's id in the shared design contract (`design/contract.json`)
    pub id: &'static str,
    pub name: &'static str,
    /// the shortcut, as the character on the key
    pub key: char,
    pub about: &'static str,
}

pub const COMMANDS: &[CommandDef] = &[
    CommandDef { cmd: Command::Palette, id: "palette", name: "Command palette", key: 'P', about: "open or close this list" },
    CommandDef { cmd: Command::Machine, id: "this-machine", name: "This machine", key: 'M', about: "explore actions offered by the local launcher" },
    CommandDef { cmd: Command::FlyTo, id: "fly-to", name: "Fly to a claim", key: '/', about: "search claims by id or words, then fly to one" },
    CommandDef { cmd: Command::OpenCard, id: "open-card", name: "Open card", key: 'C', about: "open the card of the claim in focus" },
    CommandDef { cmd: Command::Underground, id: "underground", name: "Support lines", key: 'U', about: "turn the underground support layer on or off" },
    CommandDef { cmd: Command::SwitchTheme, id: "switch-theme", name: "Switch theme", key: 'T', about: "move to the next theme" },
];

pub fn for_key(c: char) -> Option<Command> {
    let c = c.to_ascii_uppercase();
    COMMANDS.iter().find(|d| d.key == c).map(|d| d.cmd)
}

/// One routine action of the node, as Research_OS lists it.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Action {
    pub id: String,
    pub name: String,
    pub about: String,
    pub sudo: bool,
    pub launcher: String,
    pub command: String,
}

pub fn parse_actions(text: &str) -> Result<Vec<Action>, String> {
    let list: Vec<Action> = serde_json::from_str(text).map_err(|e| format!("the actions list is not in the shape Research_OS writes: {e}"))?;
    for a in &list {
        if a.id.is_empty() || a.name.is_empty() {
            return Err("the actions list has an action with no id or name".into());
        }
    }
    Ok(list)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Entry<'a> {
    Command(&'a CommandDef),
    Action(&'a Action),
}

fn fold(s: &str) -> String {
    s.chars().flat_map(char::to_lowercase).collect()
}

pub fn palette<'a>(query: &str, actions: &'a [Action]) -> Vec<Entry<'a>> {
    let q = fold(query.trim());
    let hit = |name: &str, about: &str| q.is_empty() || fold(name).contains(&q) || fold(about).contains(&q);
    let cmds = COMMANDS.iter().filter(|d| hit(d.name, d.about)).map(Entry::Command);
    let acts = actions.iter().filter(|a| hit(&a.name, &a.about)).map(Entry::Action);
    cmds.chain(acts).collect()
}
