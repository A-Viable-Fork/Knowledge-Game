// Role: the link ledger (links.ndjson) and the flags it raises: a link records the paragraph's prose
//   hash and the claim's version when it is made or confirmed, and a flag shows when either moves.
// Contract: readLedger(text) returns entries; linkKey(file, ref, n) names a link; activeLinks(entries)
//   returns the latest add or confirm per key not removed since; computeFlags({paper, files, entries,
//   versions}) returns [{key, kind, grade, ...}].
// Invariant: flags are computed from the manuscript, the ledger and the kernels at their pins, never
//   stored, so clearing one is a new ledger line and the history of every link stays readable.
"use strict";
import { paragraphs, proseHash, tokens } from "./manuscript.mjs";

// A link is the n-th [@ref] token (from 0) of one section file. Inserting an earlier token for the
// same claim in the same file shifts n; that case shows as one flag to confirm, never a silent pass.
export const linkKey = (file, ref, n) => `${file}#${ref}#${n}`;

export function readLedger(text) {
  return text.split("\n").filter((l) => l.trim() !== "").map((l, i) => {
    try { return JSON.parse(l); } catch { throw new Error(`links.ndjson line ${i + 1} is not JSON`); }
  });
}

export function activeLinks(entries) {
  const out = new Map();
  for (const e of entries) {
    const key = linkKey(e.span.file, e.claim.ref, e.span.occurrence);
    if (e.op === "remove") out.delete(key);
    else if (e.op === "move") {
      // a token renumbered by an insert or removal earlier in its file: the link keeps its record
      const from = linkKey(e.span.file, e.claim.ref, e.from_occurrence);
      const prev = out.get(from);
      out.delete(from);
      if (prev) out.set(key, { ...prev, span: { ...prev.span, occurrence: e.span.occurrence } });
    } else out.set(key, e);
  }
  return out;
}

// how many times a link has been confirmed since it was added: three or more is chronic
function confirmations(entries, key) {
  let n = 0;
  for (const e of entries) {
    if (linkKey(e.span.file, e.claim.ref, e.span.occurrence) !== key) continue;
    if (e.op === "add" || e.op === "remove") n = 0;
    else if (e.op === "confirm") n++;
  }
  return n;
}

// files: {path: text}; versions: {kernelName: Map(id -> version)} for the kernels a clone was given
export function computeFlags({ paper, files, entries, versions }) {
  const flags = [];
  const active = activeLinks(entries);
  const seen = new Set();
  for (const [file, text] of Object.entries(files)) {
    const paras = paragraphs(text);
    const count = new Map();
    for (const t of tokens(text)) {
      if (t.kind !== "claim") continue;
      const n = count.get(t.ref) || 0;
      count.set(t.ref, n + 1);
      const key = linkKey(file, t.ref, n);
      seen.add(key);
      const at = { key, file, ref: t.ref, occurrence: n, paragraph: t.paragraph };
      const e = active.get(key);
      if (!e) { flags.push({ ...at, kind: "unrecorded", grade: "alert", why: "a reference token with no ledger entry: confirm it or remove it" }); continue; }
      const chronic = confirmations(entries, key) >= 3;
      if (proseHash(paras[t.paragraph].text) !== e.span.hash) {
        flags.push({ ...at, kind: "passage-edited", grade: chronic ? "chronic" : "alert", why: "the paragraph's prose changed since the link was confirmed" });
      }
      const [kernel, local] = [t.ref.slice(0, t.ref.indexOf(":")), t.ref.slice(t.ref.indexOf(":") + 1)];
      const v = versions[kernel];
      if (!v) continue;
      if (!v.has(local)) flags.push({ ...at, kind: "claim-gone", grade: "interrupt", why: `${local} is not in ${kernel} at its current pin` });
      else if (e.claim.version && v.get(local) !== e.claim.version) flags.push({ ...at, kind: "upstream-changed", grade: chronic ? "chronic" : "alert", why: "the claim's text or standing changed at the current pin" });
    }
  }
  for (const [key, e] of active) {
    if (!seen.has(key) && Object.prototype.hasOwnProperty.call(files, e.span.file)) {
      flags.push({ key, file: e.span.file, ref: e.claim.ref, occurrence: e.span.occurrence, kind: "token-removed", grade: "logged", why: "the ledger holds a link whose token is no longer in the text" });
    }
  }
  const unknown = (paper.kernels || []).map((k) => k.name).filter((n) => !versions[n]);
  return { flags, upstream_unchecked: unknown };
}
