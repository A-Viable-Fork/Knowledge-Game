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
  "paper.init", "paper.check", "paper.show", "claim.list", "kernel.add", "kernel.remove", "kernel.swap", "kernel.pin",
  "pack.make", "pack.use", "pack.pin",
  "claim.select", "claim.order", "claim.role", "section.add", "section.move",
  "link.add", "link.remove", "link.confirm", "link.audit", "fixed.place", "fixed.remove",
  "flag.list", "flag.clear", "view.set", "lens.set",
  "prose.write", "prose.classify", "compile", "export.list", "export.check", "disclose", "permissions.set",
  "note.add", "note.list",
];
export const ACTORS = ["author", "collaborator", "model"];
export const CELLS = ["allow", "allow-with-reason", "deny"];

// An empty cell is allow for the author and deny for collaborators and models, so a human alone can
// do everything and agents do nothing until a cell opens [ruling: operator, 2026-12-12, Q4-1 of
// epistack docs/inbound/2026-12-12-trellising-formats.md, TF-4].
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
    rule: set ? "table" : "empty cell: author allow, others deny (Q4-1, ruled 2026-12-12)",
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
