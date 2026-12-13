// Role: checks the generated standing inputs beside the Atlas kernels (SK-31 ruling, 2026-12-11):
//   each kernel in native/assets/kernels has one, each matches what build/emit-atlas-standing.mjs
//   writes now, and the generator refuses what the ruling cannot carry.
// Contract: `node build/check-atlas-standing.mjs` exits non-zero naming each failure; the refusal
//   cases use invented kernels built here (named so), never real data.
// Invariant: a standing file is generated, never authored, so a hand edit or a stale file fails
//   here, as does a kernel without one or a standing file without its kernel.
"use strict";
import { existsSync, readFileSync, readdirSync } from "node:fs";
import { join } from "node:path";
import { DEFAULT_DIR, SUFFIX, expected, kernelFiles, standingFor } from "./emit-atlas-standing.mjs";

let failed = 0;
const ok = (cond, label) => {
  console.log(`${cond ? "  ok  " : " FAIL "} ${label}`);
  if (!cond) failed++;
};

const kernels = kernelFiles(DEFAULT_DIR);
ok(kernels.length > 0, `native/assets/kernels holds kernels (${kernels.join(", ")})`);
for (const { out, body } of expected(DEFAULT_DIR)) {
  const path = join(DEFAULT_DIR, out);
  ok(existsSync(path), `${out} exists beside its kernel`);
  if (existsSync(path)) {
    ok(readFileSync(path, "utf8") === body, `${out} matches the generator's output (run node build/emit-atlas-standing.mjs)`);
    ok(JSON.parse(readFileSync(path, "utf8")).generated === true, `${out} says generated: true`);
  }
}
for (const f of readdirSync(DEFAULT_DIR).filter((f) => f.endsWith(SUFFIX))) {
  const kernel = f.slice(0, -SUFFIX.length) + ".json";
  ok(kernels.includes(kernel), `${f} has its kernel ${kernel}`);
}

const invented = (claims) => ({ document: { id: "invented-standing" }, parts: [{ id: "p", title: "Invented" }], claims });
const claim = (id, mark, glyph) => ({ id, text: `Invented ${id}.`, kind: "truth", mark, glyph });
const refuses = (k, needle, label) => {
  let msg = null;
  try {
    standingFor(k, "invented.json", JSON.stringify(k));
  } catch (e) {
    msg = e.message;
  }
  ok(msg !== null && msg.includes(needle), `${label}${msg ? ` (${msg})` : " (nothing was refused)"}`);
};
const got = standingFor(invented([claim("A", "read", "read"), claim("B", "inferred", "conjecture"), claim("C", "unknown", "killed"), claim("D", "secondary", "secondary")]), "invented.json", "x").standing;
ok(JSON.stringify(got) === JSON.stringify({ B: "conjecture", C: "killed" }), `conjecture and killed become standing; read and secondary on their own mark do not (got ${JSON.stringify(got)})`);
refuses(invented([claim("E", "read", "secondary")]), "claim E stores glyph secondary on mark read", "a secondary glyph on a read mark is refused");
refuses(invented([claim("F", "inferred", "read")]), "claim F stores glyph read on mark inferred", "a read glyph on an inferred mark is refused");
refuses(invented([claim("G", "read", "shiny")]), "unknown glyph", "an unknown glyph is refused");

console.log(failed ? `\nFAIL: check-atlas-standing (${failed})` : "\nPASS: check-atlas-standing");
process.exit(failed ? 1 : 0);
