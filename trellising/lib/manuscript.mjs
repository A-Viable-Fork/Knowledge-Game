// Role: the manuscript as text: one Pandoc Markdown file per section, split into paragraphs, with the
//   two scaffold tokens told apart from prose. [@race:QN6] is a claim reference (Pandoc citation
//   syntax); {{race:PB-001}} is a fixed statement, a phrasing-bank line placed verbatim.
// Contract: paragraphs(text) returns [{index, start, end, text}]; prose(text) strips both tokens and
//   normalizes whitespace; proseHash(text) hashes that; tokens(text) lists references in reading order;
//   classify(before, after) says whether a change touched prose, scaffold, or both.
// Invariant: prose is every character that is not a scaffold token. Adding, moving or removing a
//   token never changes prose(text), so a link is never a prose write and a paragraph's hash survives
//   relinking; any other edit changes it.
"use strict";
import { createHash } from "node:crypto";

export const REF_TOKEN = /\[@([a-z][a-z0-9-]{0,31}:[A-Za-z0-9_.:-]+)\]/g;
export const FIXED_TOKEN = /\{\{([a-z][a-z0-9-]{0,31}:[A-Za-z0-9_.:-]+)\}\}/g;

export function paragraphs(text) {
  const out = [];
  const re = /(?:^|\n)((?:[^\n]*\S[^\n]*(?:\n|$))+)/g;
  let m;
  while ((m = re.exec(text)) !== null) {
    const start = m.index + (m[0].startsWith("\n") ? 1 : 0);
    const body = m[1].replace(/\n$/, "");
    out.push({ index: out.length, start, end: start + body.length, text: body });
  }
  return out;
}

export function prose(text) {
  return text.replace(REF_TOKEN, " ").replace(FIXED_TOKEN, " ").replace(/\s+/g, " ").replace(/\s+([.,;:!?)])/g, "$1").trim();
}

export const proseHash = (text) => createHash("sha256").update(prose(text)).digest("hex");

export function tokens(text) {
  const out = [];
  for (const p of paragraphs(text)) {
    for (const [re, kind] of [[REF_TOKEN, "claim"], [FIXED_TOKEN, "fixed"]]) {
      re.lastIndex = 0;
      let m;
      while ((m = re.exec(p.text)) !== null) out.push({ ref: m[1], kind, paragraph: p.index, offset: p.start + m.index, length: m[0].length });
    }
  }
  return out.sort((a, b) => a.offset - b.offset);
}

export function classify(before, after) {
  const pb = prose(before);
  const pa = prose(after);
  const sb = JSON.stringify(tokens(before).map((t) => [t.kind, t.ref]));
  const sa = JSON.stringify(tokens(after).map((t) => [t.kind, t.ref]));
  // a character-level estimate of how much prose moved: common prefix and suffix trimmed away
  let i = 0;
  while (i < pb.length && i < pa.length && pb[i] === pa[i]) i++;
  let j = 0;
  while (j < pb.length - i && j < pa.length - i && pb[pb.length - 1 - j] === pa[pa.length - 1 - j]) j++;
  return {
    prose_changed: pb !== pa,
    scaffold_changed: sb !== sa,
    prose_removed: pb.length - i - j,
    prose_added: pa.length - i - j,
  };
}

// the n-th occurrence (from 0) of a claim reference in reading order
export function occurrence(text, ref, n = 0) {
  return tokens(text).filter((t) => t.kind === "claim" && t.ref === ref)[n] || null;
}
