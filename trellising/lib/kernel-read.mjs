// Role: reads the claim ids a kernel holds at its pin, and the phrasing-bank entry ids beside them,
//   so a paper's references can be resolved without copying any claim text into the paper.
// Contract: idsFromList(text, section) returns the ids of the list items under a top-level key;
//   readAtPin(clonePath, pin, path) returns the file's text at that commit or null; resolveRefs(paper,
//   clones) returns {checked, unresolved, skipped} for every reference the paper makes.
// Invariant: a narrow reader by design. It reads only `  - id: X` items under the named top-level key,
//   the layout The_Race and A_Thermodynamic_Trap both use (read at c1555b1 and 35caa89); a file in
//   another layout yields no ids and every reference into it shows as unresolved, never as found.
"use strict";
import { execFileSync } from "node:child_process";
import { createHash } from "node:crypto";

export const DEFAULT_BANK = "phrasing/bank.yaml";

export function idsFromList(text, section) {
  const ids = new Set();
  let inside = false;
  for (const line of text.split(/\r?\n/)) {
    if (/^[A-Za-z_][A-Za-z0-9_]*:/.test(line)) { inside = line.startsWith(`${section}:`); continue; }
    if (!inside) continue;
    const m = line.match(/^ {0,4}- (?:\{\s*)?id:\s*["']?([A-Za-z0-9_.:-]+)["']?/);
    if (m) ids.add(m[1]);
  }
  return ids;
}

export function readAtPin(clonePath, pin, path) {
  try {
    return execFileSync("git", ["-C", clonePath, "show", `${pin}:${path}`], { encoding: "utf8", stdio: ["ignore", "pipe", "ignore"], maxBuffer: 64 * 1024 * 1024 });
  } catch { return null; }
}

// every reference the paper makes, with where it was found
export function referencesOf(paper) {
  const refs = [];
  const add = (ref, where, kind) => { if (typeof ref === "string") refs.push({ ref, where, kind }); };
  const d = paper.document || {};
  add(d.thesis, "document.thesis", "claim");
  (d.parts || []).forEach((p, i) => {
    ((p.summary && p.summary.compresses) || []).forEach((r, j) => add(r, `document.parts[${i}].summary.compresses[${j}]`, "claim"));
    (p.units || []).forEach((u, j) => add(u && u.claim, `document.parts[${i}].units[${j}]`, "claim"));
  });
  (paper.excluded || []).forEach((x, i) => add(x && x.claim, `excluded[${i}]`, "claim"));
  (paper.fixed || []).forEach((f, i) => add(f && f.ref, `fixed[${i}]`, "fixed"));
  return refs;
}

export function resolveRefs(paper, clones) {
  const cache = new Map();
  const idsFor = (k, kind) => {
    const key = `${k.name}:${kind}`;
    if (!cache.has(key)) {
      const path = kind === "fixed" ? (k.bank || DEFAULT_BANK) : k.entry;
      const text = clones[k.name] ? readAtPin(clones[k.name], k.pin, path) : null;
      cache.set(key, text === null ? null : idsFromList(text, kind === "fixed" ? "entries" : "claims"));
    }
    return cache.get(key);
  };
  const out = { checked: 0, unresolved: [], skipped: [] };
  for (const r of referencesOf(paper)) {
    const i = r.ref.indexOf(":");
    const name = i > 0 ? r.ref.slice(0, i) : null;
    const local = i > 0 ? r.ref.slice(i + 1) : null;
    const k = (paper.kernels || []).find((x) => x.name === name);
    if (!k) { out.unresolved.push({ ...r, why: `no kernel named ${name} in this paper` }); continue; }
    const ids = idsFor(k, r.kind);
    if (ids === null) { out.skipped.push({ ...r, why: clones[k.name] ? `cannot read ${r.kind === "fixed" ? (k.bank || DEFAULT_BANK) : k.entry} at ${k.pin}` : `no clone given for ${k.name}` }); continue; }
    out.checked++;
    if (!ids.has(local)) out.unresolved.push({ ...r, why: `${local} is not in ${k.name} at ${k.pin.slice(0, 7)}` });
  }
  return out;
}

// ---- claim versions: what a link records so an upstream change shows ----

// the raw text of each list item under a top-level key, keyed by its id
export function blocksFromList(text, section) {
  const blocks = new Map();
  let inside = false;
  let cur = null;
  let buf = [];
  const flush = () => { if (cur !== null) blocks.set(cur, buf.join("\n").replace(/\s+$/, "")); cur = null; buf = []; };
  for (const line of text.split(/\r?\n/)) {
    if (/^[A-Za-z_][A-Za-z0-9_]*:/.test(line)) { flush(); inside = line.startsWith(`${section}:`); continue; }
    if (!inside) continue;
    const m = line.match(/^ {0,4}- (?:\{\s*)?id:\s*["']?([A-Za-z0-9_.:-]+)["']?/);
    if (m) { flush(); cur = m[1]; buf = [line]; } else if (cur !== null) buf.push(line);
  }
  flush();
  return blocks;
}

// the raw text of each top-level key's block, as standing.yaml holds one per claim id
export function topLevelBlocks(text) {
  const blocks = new Map();
  let cur = null;
  let buf = [];
  const flush = () => { if (cur !== null) blocks.set(cur, buf.join("\n").replace(/\s+$/, "")); cur = null; buf = []; };
  for (const line of text.split(/\r?\n/)) {
    const m = line.match(/^([A-Za-z0-9_.-]+):/);
    if (m) { flush(); cur = m[1]; buf = [line]; } else if (cur !== null) buf.push(line);
  }
  flush();
  return blocks;
}

// A claim's version: a hash of its item in the claims file and its block in standing.yaml beside it,
// at the pin. Any edit to either, wording, standing or layout, changes it: a reformat raises a flag
// that one confirm clears, and no real change passes unseen.
export function claimVersions(clonePath, kernel) {
  const claimsText = readAtPin(clonePath, kernel.pin, kernel.entry);
  if (claimsText === null) return null;
  const dir = kernel.entry.includes("/") ? kernel.entry.slice(0, kernel.entry.lastIndexOf("/") + 1) : "";
  const standingText = readAtPin(clonePath, kernel.pin, `${dir}standing.yaml`);
  const standing = standingText === null ? new Map() : topLevelBlocks(standingText);
  const out = new Map();
  for (const [id, block] of blocksFromList(claimsText, "claims")) {
    out.set(id, createHash("sha256").update(`${block}\n--\n${standing.get(id) || ""}`).digest("hex"));
  }
  return out;
}
