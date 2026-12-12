// Role: holds Atlas's command table to the shared design contract's commands, so the palette and
//   every other surface's keys come from one table.
// Contract: every command listed for the "atlas" surface is in COMMANDS with the same key and name,
//   and every Atlas command is listed; no key is taken twice across all surfaces.
// Invariant: the contract is read as text; nothing is written.

use atlas_core::commands::COMMANDS;
use serde_json::Value;

const CONTRACT: &str = include_str!("../../../../design/contract.json");

fn drift(c: &Value) -> Vec<String> {
    let mut out = Vec::new();
    let listed: Vec<&Value> = c["commands"].as_array().unwrap().iter().filter(|x| x["surfaces"].as_array().is_some_and(|s| s.iter().any(|s| s == "atlas"))).collect();
    for x in &listed {
        let id = x["id"].as_str().unwrap_or("");
        match COMMANDS.iter().find(|d| d.id == id) {
            None => out.push(format!("contract command {id} is not in Atlas")),
            Some(d) => {
                if x["key"].as_str() != Some(d.key.to_string().as_str()) {
                    out.push(format!("{id}: Atlas key {} but the contract says {}", d.key, x["key"]));
                }
                if x["name"].as_str() != Some(d.name) {
                    out.push(format!("{id}: Atlas name {:?} but the contract says {}", d.name, x["name"]));
                }
            }
        }
    }
    for d in COMMANDS {
        if !listed.iter().any(|x| x["id"] == d.id) {
            out.push(format!("Atlas command {} is not in the contract", d.id));
        }
    }
    out
}

#[test]
fn atlas_commands_match_the_contract() {
    let d = drift(&serde_json::from_str(CONTRACT).unwrap());
    assert!(d.is_empty(), "{d:#?}");
}

#[test]
fn a_changed_key_is_caught() {
    let mut c: Value = serde_json::from_str(CONTRACT).unwrap();
    c["commands"][0]["key"] = Value::from("Q");
    assert_eq!(drift(&c).len(), 1);
}

#[test]
fn no_key_is_taken_twice_across_surfaces() {
    let c: Value = serde_json::from_str(CONTRACT).unwrap();
    let mut keys: Vec<String> = c["commands"].as_array().unwrap().iter().map(|x| x["key"].as_str().unwrap().to_ascii_uppercase()).collect();
    let n = keys.len();
    keys.sort();
    keys.dedup();
    assert_eq!(keys.len(), n, "a key is taken twice");
}
