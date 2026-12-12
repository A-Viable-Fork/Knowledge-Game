// Role: the paper's permission table: every Trellising function, the three actor classes, and the
//   one decision every command passes through before it touches a file.
// Contract: FUNCTIONS, ACTORS, CELLS; decide(permissions, fn, actor) returns
//   {allowed, needs_reason, cell, rule}; tableHash(permissions) returns a sha256 hex string.
// Invariant: the decision reads only the table it is given; there is no default preset and no hidden
//   state. A paper starts with an empty table [ruling: operator, 2026-12-11].
"use strict";
import { createHash } from "node:crypto";

// Function ids match the CLI's command names (area.verb), the form TF-4 proposes to epistack.
export const FUNCTIONS = [
  "paper.init", "kernel.add", "kernel.remove", "kernel.swap", "kernel.pin",
  "pack.make", "pack.use", "pack.pin",
  "claim.select", "claim.order", "claim.role", "section.add", "section.move",
  "link.add", "link.remove", "link.confirm", "link.audit",
  "flag.clear", "view.set", "lens.set",
  "prose.write", "compile", "disclose", "permissions.set",
];
export const ACTORS = ["author", "collaborator", "model"];
export const CELLS = ["allow", "allow-with-reason", "deny"];

// SORRY: SK-33. What an empty cell means is the operator's open question Q4-1 (epistack
// docs/inbound/2026-12-12-trellising-formats.md, TF-4). This reads it the way the proposal
// recommends, reading (a): empty is allow for the author and deny for everyone else, so a human
// alone can do everything and agents do nothing until a cell opens. Provisional until ruled.
const EMPTY_CELL = { author: "allow", collaborator: "deny", model: "deny" };

export function decide(permissions, fn, actor) {
  if (!FUNCTIONS.includes(fn)) throw new Error(`unknown function: ${fn}`);
  if (!ACTORS.includes(actor)) throw new Error(`unknown actor class: ${actor} (one of ${ACTORS.join(", ")})`);
  const set = permissions && permissions.cells && permissions.cells[fn] && permissions.cells[fn][actor];
  const cell = set || EMPTY_CELL[actor];
  return {
    allowed: cell !== "deny",
    needs_reason: cell === "allow-with-reason",
    cell,
    rule: set ? "table" : "empty cell, provisional reading (a), Q4-1 open",
  };
}

// canonical JSON: keys sorted at every level, so the hash names the table and not its layout
function canonical(v) {
  if (Array.isArray(v)) return `[${v.map(canonical).join(",")}]`;
  if (v !== null && typeof v === "object") return `{${Object.keys(v).sort().map((k) => `${JSON.stringify(k)}:${canonical(v[k])}`).join(",")}}`;
  return JSON.stringify(v);
}
export const canonicalJson = canonical;

export function tableHash(permissions) {
  return createHash("sha256").update(canonical(permissions || {})).digest("hex");
}
