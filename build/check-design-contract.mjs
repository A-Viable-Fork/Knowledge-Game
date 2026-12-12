// Role: verifies the shared design contract on the web side: api/design-contract.js carries exactly
//   design/contract.json, the contract is sound (each state its own shape with geometry, the killed
//   rule, the contrast floors, one key per command across every surface), and every mark draws.
//   The Atlas starfield holds itself to the same JSON in its cargo tests.
// Contract: `node build/check-design-contract.mjs` exits non-zero naming each divergence. Each rule
//   is also run against a broken copy of the contract, which it must refuse.
"use strict";
import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { dirname, join, resolve } from "node:path";
import { isDeepStrictEqual } from "node:util";

const ROOT = resolve(dirname(fileURLToPath(import.meta.url)), "..");
let fails = 0;
const ok = (c, m) => { console.log(`${c ? "  ok  " : " FAIL "} ${m}`); if (!c) fails++; };
const H = "=".repeat(80);
console.log(H); console.log("CHECK-DESIGN-CONTRACT: one contract for marks, floors and keys"); console.log(H);

const json = JSON.parse(readFileSync(join(ROOT, "design", "contract.json"), "utf8"));
const { DESIGN, shapeFor, markSvg, contractProblems } = await import(join(ROOT, "api", "design-contract.js"));

ok(isDeepStrictEqual(JSON.parse(JSON.stringify(DESIGN)), json), "api/design-contract.js carries design/contract.json (run node build/emit-design-contract.mjs if not)");
const problems = contractProblems(json);
ok(problems.length === 0, `the contract is sound${problems.length ? ": " + problems.join("; ") : ""}`);

const clone = () => JSON.parse(JSON.stringify(json));
const broken = [
  ["two states share a shape", (c) => { c.marks.states.conjecture.shape = c.marks.states.read.shape; }],
  ["a shape with no geometry", (c) => { c.marks.states.question.shape = "star"; }],
  ["killed claims hidden in public", (c) => { c.marks.killed.hidden_in_public = true; }],
  ["a text floor below 4.5:1", (c) => { c.contrast.text = 4.0; }],
  ["a key taken twice", (c) => { c.commands.push({ id: "other", key: c.commands[0].key.toLowerCase(), name: "x", about: "x", surfaces: ["trellising"] }); }],
  ["a command with no surface", (c) => { c.commands[0].surfaces = []; }],
];
for (const [what, breakIt] of broken) {
  const c = clone();
  breakIt(c);
  ok(contractProblems(c).length > 0, `refuses ${what}`);
}

for (const state of [...Object.keys(json.marks.states), "held"]) {
  const shape = shapeFor(state);
  let svg = "";
  try { svg = markSvg(shape, { title: state }); } catch (e) { svg = ""; }
  ok(svg.startsWith("<svg") && /<(circle|path)\b/.test(svg) && svg.includes(`<title>${state}</title>`), `${state} draws as ${shape}`);
}
ok(shapeFor("not-a-state") === null, "an unknown state has no shape");
let threw = false;
try { markSvg("not-a-shape"); } catch { threw = true; }
ok(threw, "an unknown shape is refused");
ok(!markSvg("disc", { color: '"/><script>' }).includes("<script>"), "a colour cannot inject markup");
const svgs = new Set(Object.keys(json.marks.shapes).map((s) => markSvg(s)));
ok(svgs.size === Object.keys(json.marks.shapes).length, "every shape draws differently");

console.log(fails ? `\n${fails} failure(s)` : "\nall pass");
process.exit(fails ? 1 : 0);
