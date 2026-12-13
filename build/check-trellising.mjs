// Role: the Trellising oracle. Drives trellising/cli.mjs end to end in a temporary paper, the way an
//   agent or a person would, and checks the permission table, the JSON contract, the YAML subset and
//   the agreement between trellising/lib/paper.mjs and trellising/schema/paper.schema.json.
// Contract: `node build/check-trellising.mjs` exits non-zero naming each failed property.
// Invariant: runs offline in a fresh temporary directory it removes afterwards; reads no file of a
//   real paper and calls git only for the local pin check against this repository itself and the
//   invented kernels it makes. It starts the desk server on 127.0.0.1 at a free port and closes it.
"use strict";
import { readFileSync, writeFileSync, mkdtempSync, rmSync, existsSync } from "node:fs";
import { execFileSync } from "node:child_process";
import { createHash } from "node:crypto";
import { tmpdir } from "node:os";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import { emit, parse } from "../trellising/lib/yaml-subset.mjs";
import { FUNCTIONS, ACTORS, CELLS, decide, tableHash } from "../trellising/lib/permissions.mjs";
import { REQUIRED, SHAPES, JOINS, validate } from "../trellising/lib/paper.mjs";
import { COMMANDS } from "../trellising/cli.mjs";
import { idsFromList } from "../trellising/lib/kernel-read.mjs";
import { prose, classify } from "../trellising/lib/manuscript.mjs";
import { SIGNS, markOf, scalarFields, checkProfile } from "../trellising/lib/compile.mjs";

const ROOT = resolve(dirname(fileURLToPath(import.meta.url)), "..");
const CLI = join(ROOT, "trellising", "cli.mjs");
let fails = 0;
const ok = (c, m) => { console.log(`${c ? "  ok  " : " FAIL "} ${m}`); if (!c) fails++; };
const H = "=".repeat(80);
console.log(H); console.log("CHECK-TRELLISING: one command set, gated by the paper's permission table"); console.log(H);

// ---- the YAML subset ----
const sample = { a: "x: y # not a comment", b: [1, -2.5, true, null, "", "- dash"], c: { d: [], e: {}, f: [{ g: "h", i: ["j"] }, {}] }, "odd key": "\"quoted\"\n" };
ok(JSON.stringify(parse(emit(sample))) === JSON.stringify(sample), "yaml-subset: parse(emit(v)) round-trips strings, numbers, booleans, null, empty forms and nested lists of maps");
ok(JSON.stringify(parse("k: plain words # trailing\nl:\n- a\n- b\n")) === JSON.stringify({ k: "plain words", l: ["a", "b"] }), "yaml-subset: hand-written plain words and comments parse");
const refuses = (t) => { try { parse(t); return false; } catch { return true; } };
ok(refuses("a: &x 1\n") && refuses("a:\n\t- b\n") && refuses("a: |\n  text\n") && refuses("a: 1\na: 2\n") && refuses("a: [1, 2]\n"), "yaml-subset: anchors, tabs, block scalars, duplicate keys and flow lists are refused");

// ---- the schema and the validator agree ----
const schema = JSON.parse(readFileSync(join(ROOT, "trellising", "schema", "paper.schema.json"), "utf8"));
ok(JSON.stringify([...schema.required].sort()) === JSON.stringify([...REQUIRED].sort()), "schema: required fields match paper.mjs REQUIRED");
ok(JSON.stringify(schema.properties.kernels.items.properties.shape.enum) === JSON.stringify(SHAPES), "schema: kernel shapes match paper.mjs SHAPES");
ok(JSON.stringify(schema.properties.packs.items.properties.join.enum) === JSON.stringify(JOINS), "schema: pack joins match paper.mjs JOINS");
const cellsSchema = schema.properties.permissions.properties.cells.additionalProperties;
ok(JSON.stringify(cellsSchema.additionalProperties.enum) === JSON.stringify(CELLS) && JSON.stringify(cellsSchema.propertyNames.enum) === JSON.stringify(ACTORS), "schema: permission cells and actors match permissions.mjs");
ok(!JSON.stringify(schema).includes("\"glyph\""), "schema: no glyph field is stored (SK-31: derived from gate result and mark)");

// ---- the command table ----
ok(Object.keys(COMMANDS).every((c) => FUNCTIONS.includes(c)), "commands: every CLI command is a function the permission table governs");

// ---- the empty table: no preset ----
ok(decide({ cells: {} }, "prose.write", "author").allowed && !decide({ cells: {} }, "prose.write", "model").allowed && !decide({ cells: {} }, "kernel.add", "collaborator").allowed, "permissions: an empty table lets the author do everything and no one else (Q4-1, ruled 2026-12-12)");
ok(!decide({ cells: { "prose.write": { author: "deny" } } }, "prose.write", "author").allowed, "permissions: a set cell wins over the empty-cell reading, the author included");
ok(tableHash({ actors: ["a"], cells: { x: { y: "z" } } }) === tableHash({ cells: { x: { y: "z" } }, actors: ["a"] }), "permissions: the table hash ignores key order");

// ---- end to end through the CLI ----
const dir = mkdtempSync(join(tmpdir(), "trellising-check-"));
const paper = join(dir, "paper");
const cli = (args, env = {}) => {
  try {
    const out = execFileSync(process.execPath, [CLI, ...args, "--paper", paper], { encoding: "utf8", env: { ...process.env, TRELLISING_ACTOR: "", ...env } });
    return { code: 0, out: JSON.parse(out) };
  } catch (e) {
    let out = null;
    try { out = JSON.parse(e.stdout); } catch { /* not JSON: the check below fails */ }
    return { code: e.status, out };
  }
};
const head = execFileSync("git", ["-C", ROOT, "rev-parse", "HEAD"], { encoding: "utf8" }).trim();
try {
  let r = cli(["paper", "init", "--actor", "model", "--id", "demo", "--title", "Invented paper"]);
  ok(r.code === 1 && r.out && r.out.ok === false && /denied/.test(r.out.error) && !existsSync(join(paper, "paper.yaml")), "cli: a model cannot start a paper under an empty table, and nothing is written");
  r = cli(["paper", "init", "--id", "demo", "--title", "Invented paper"]);
  ok(r.code === 2 && r.out && /--actor is required/.test(r.out.error), "cli: the actor is always named; there is no default actor");
  r = cli(["paper", "init", "--actor", "author", "--id", "demo", "--title", "Invented paper"]);
  ok(r.code === 0 && r.out.ok && r.out.result.permissions === "empty: no preset", "cli: the author starts a paper with an empty permission table");
  const p0 = parse(readFileSync(join(paper, "paper.yaml"), "utf8"));
  ok(validate(p0).length === 0 && Object.keys(p0.permissions.cells).length === 0, "paper.yaml: valid on init, with no cells set");
  r = cli(["kernel", "add", "--actor", "author", "--name", "kg", "--repo", "A-Viable-Fork/Knowledge-Game", "--pin", head, "--entry", "README.md", "--clone", ROOT]);
  ok(r.code === 0 && r.out.result.pin_verified === true, "cli: kernel add checks the pin and entry against a local clone");
  r = cli(["kernel", "add", "--actor", "author", "--name", "bad", "--repo", "A-Viable-Fork/Knowledge-Game", "--pin", head, "--entry", "no-such-file.yaml", "--clone", ROOT]);
  ok(r.code === 1 && /does not exist/.test(r.out.error), "cli: kernel add refuses an entry the pin does not hold");
  r = cli(["kernel", "add", "--actor", "model", "--json", JSON.stringify({ name: "other", repo: "o/r", pin: "a".repeat(40) })]);
  ok(r.code === 1 && /denied/.test(r.out.error), "cli: a model is denied kernel add until a cell opens");
  // the author opens one cell for models, by hand-editing the table (permissions.set is a later command)
  const p1 = parse(readFileSync(join(paper, "paper.yaml"), "utf8"));
  p1.permissions.cells["kernel.add"] = { model: "allow-with-reason" };
  writeFileSync(join(paper, "paper.yaml"), emit(p1));
  r = cli(["kernel", "add", "--actor", "model", "--actor-id", "agent-1", "--json", JSON.stringify({ name: "other", repo: "o/r", pin: "a".repeat(40) })]);
  ok(r.code === 1 && /needs --reason/.test(r.out.error), "cli: allow-with-reason refuses without a reason");
  r = cli(["kernel", "add", "--actor", "model", "--actor-id", "agent-1", "--reason", "the paper cites it", "--json", JSON.stringify({ name: "other", repo: "o/r", pin: "a".repeat(40) })]);
  ok(r.code === 0 && r.out.permission.cell === "allow-with-reason" && r.out.permission.rule === "table", "cli: the same command through JSON succeeds for a model once the table allows it, with a reason");
  r = cli(["pack", "make", "--actor", "author", "--id", "both", "--members", "kg,other", "--out", join(dir, "pack.yaml")]);
  ok(r.code === 0 && r.out.result.pack.join === "federation" && parse(readFileSync(join(dir, "pack.yaml"), "utf8")).kernel_pack.kernels.length === 2, "cli: pack make joins by federation by default and exports a reusable pack");
  r = cli(["pack", "make", "--actor", "author", "--id", "c", "--members", "kg,other", "--join", "compose"]);
  ok(r.code === 1 && /host/.test(r.out.error), "cli: compose needs a host, since every other member floors to ungraded");
  r = cli(["pack", "make", "--actor", "author", "--id", "c", "--members", "kg,nope"]);
  ok(r.code === 1 && /no kernel named nope/.test(r.out.error), "cli: a pack names only kernels already in the paper");
  r = cli(["pack", "make", "--actor", "author", "--id", "c", "--members", "kg", "--colour", "red"]);
  ok(r.code === 2 && /takes no --colour/.test(r.out.error), "cli: an unknown flag is a usage error, never ignored");
  const before = readFileSync(join(paper, "paper.yaml"), "utf8");
  writeFileSync(join(paper, "paper.yaml"), before.replace("trellising: 1", "trellising: 1\nglyph: \"read\""));
  r = cli(["pack", "make", "--actor", "author", "--id", "d", "--members", "kg"]);
  ok(r.code === 1 && /unknown field glyph/.test(r.out.error), "cli: a paper.yaml with an unknown field is refused, not rewritten");
  writeFileSync(join(paper, "paper.yaml"), before);
  r = cli(["commands"]);
  ok(r.code === 0 && r.out.ok && Object.keys(r.out.result).length === Object.keys(COMMANDS).length, "cli: commands lists the command set as JSON for agents");
  const log = readFileSync(join(paper, "trellising.log.ndjson"), "utf8").trim().split("\n").map((l) => JSON.parse(l));
  ok(log.length === 11 && log.every((e) => e.command && e.actor && e.outcome && /^[0-9a-f]{64}$/.test(e.table)), "log: every command run against an existing paper is one line with its actor, outcome and table hash");
  ok(log.filter((e) => e.outcome === "done" && e.actor.class === "model").length === 1 && log.some((e) => e.reason === "the paper cites it"), "log: the model's one allowed action carries its reason");
  // ---- resolving references at a pin, against an invented kernel in the layout the paper repositories use ----
  const k = join(dir, "kernel");
  const g = (...a) => execFileSync("git", ["-C", k, ...a], { encoding: "utf8" }).trim();
  execFileSync("git", ["init", "-q", k]);
  const claimsV1 = "# invented kernel\nparts:\n  - {id: one, title: \"One\"}\nclaims:\n  - id: X1\n    claim: \"An invented claim.\"\n  - id: X2\n    claim: \"Another.\"\n";
  writeFileSync(join(k, "claims.yaml"), claimsV1);
  writeFileSync(join(k, "bank.yaml"), "entries:\n  - id: PB-001\n    text: \"An invented line.\"\n");
  g("add", "-A"); g("-c", "user.name=check", "-c", "user.email=check@invalid", "commit", "-qm", "v1");
  const pin1 = g("rev-parse", "HEAD");
  writeFileSync(join(k, "claims.yaml"), claimsV1.replace(/  - id: X2\n.*\n/, ""));
  g("add", "-A"); g("-c", "user.name=check", "-c", "user.email=check@invalid", "commit", "-qm", "v2");
  ok(JSON.stringify([...idsFromList(claimsV1, "claims")]) === JSON.stringify(["X1", "X2"]), "kernel-read: reads list ids under claims and skips the parts above it");
  ok(idsFromList("claims: [{id: X1}]\n", "claims").size === 0, "kernel-read: a file in another layout yields no ids, so its references show unresolved, never found");
  const p2 = parse(readFileSync(join(paper, "paper.yaml"), "utf8"));
  p2.kernels.push({ name: "inv", repo: "invented/kernel", pin: pin1, entry: "claims.yaml", shape: "single", bank: "bank.yaml" });
  p2.document.parts.push({ part_id: "p1", title: "Invented", units: [{ claim: "inv:X1" }, { claim: "inv:X2" }] });
  p2.fixed.push({ ref: "inv:PB-001" });
  writeFileSync(join(paper, "paper.yaml"), emit(p2));
  r = cli(["paper", "check", "--actor", "author", "--clones", `inv=${k}`]);
  ok(r.code === 0 && r.out.result.checked === 3 && r.out.result.unresolved.length === 0, "paper check: claims and fixed statements resolve at the pin");
  r = cli(["paper", "check", "--actor", "model", "--clones", `inv=${k}`]);
  ok(r.code === 1 && /denied/.test(r.out.error), "paper check: a model is denied under an empty table, like every function");
  p2.kernels[p2.kernels.length - 1].pin = g("rev-parse", "HEAD");
  writeFileSync(join(paper, "paper.yaml"), emit(p2));
  r = cli(["paper", "check", "--actor", "author", "--json", JSON.stringify({ clones: { inv: k } })]);
  ok(r.code === 1 && r.out.result.unresolved.length === 1 && r.out.result.unresolved[0].ref === "inv:X2", "paper check: moving the pin past a removed claim shows exactly that reference unresolved");
  r = cli(["paper", "check", "--actor", "author", "--clones", "other=/nonexistent"]);
  ok(r.code === 1 && r.out.result.skipped.length === 3, "paper check: a reference it cannot read is reported unchecked and fails, never passed");
  // ---- the scaffold: sections and the order of claims in them ----
  const parts = () => parse(readFileSync(join(paper, "paper.yaml"), "utf8")).document.parts;
  const n0 = parts().length;
  r = cli(["section", "add", "--actor", "author", "--id", "s-b", "--title", "Second"]);
  r = cli(["section", "add", "--actor", "author", "--id", "s-a", "--title", "First", "--to", "0"]);
  ok(r.code === 0 && parts()[0].part_id === "s-a" && parts().length === n0 + 2, "section add: places a section where --to says, appending otherwise");
  for (const c of ["inv:X1", "inv:X2"]) cli(["claim", "select", "--actor", "author", "--section", "s-a", "--claim", c]);
  r = cli(["claim", "select", "--actor", "author", "--section", "s-a", "--claim", "inv:X1"]);
  ok(r.code === 1 && /already in section/.test(r.out.error), "claim select: a claim appears once per section");
  r = cli(["claim", "select", "--actor", "author", "--section", "s-a", "--claim", "ghost:X1"]);
  ok(r.code === 1 && /no kernel named ghost/.test(r.out.error), "claim select: a reference names a kernel in the paper");
  r = cli(["claim", "order", "--actor", "author", "--section", "s-a", "--claim", "inv:X2", "--to", "0"]);
  ok(r.code === 0 && parts()[0].units.map((u) => u.claim).join() === "inv:X2,inv:X1", "claim order: moves a claim within its section");
  r = cli(["claim", "order", "--actor", "author", "--section", "s-a", "--claim", "inv:X1", "--to", "end", "--into", "s-b"]);
  ok(r.code === 0 && parts()[0].units.length === 1 && parts().find((p) => p.part_id === "s-b").units[0].claim === "inv:X1", "claim order: moves a claim into another section with --into");
  r = cli(["claim", "order", "--actor", "author", "--section", "s-a", "--claim", "inv:X2", "--to", "5"]);
  ok(r.code === 1 && /--to must be an index/.test(r.out.error), "claim order: an out-of-range position is refused, never clamped");
  r = cli(["claim", "role", "--actor", "author", "--section", "s-a", "--claim", "inv:X2", "--role", "premise"]);
  ok(r.code === 0 && parts()[0].units[0].role === "premise", "claim role: sets a role");
  r = cli(["claim", "role", "--actor", "author", "--section", "s-a", "--claim", "inv:X2", "--role", "none"]);
  ok(r.code === 0 && !("role" in parts()[0].units[0]), "claim role: none clears it");
  r = cli(["section", "move", "--actor", "author", "--id", "s-a", "--to", "end"]);
  ok(r.code === 0 && parts()[parts().length - 1].part_id === "s-a", "section move: moves a section");
  r = cli(["claim", "order", "--actor", "model", "--section", "s-a", "--claim", "inv:X2", "--to", "0"]);
  ok(r.code === 1 && /denied/.test(r.out.error), "claim order: a model is denied ordering under an empty table");
  // ---- links, flags and the prose classifier ----
  ok(prose("A claim [@inv:X1], then {{inv:PB-001}} more.") === "A claim, then more." && !classify("A b [@inv:X1].", "A b.").prose_changed && classify("A b.", "A c.").prose_changed, "classifier: reference and fixed-statement tokens are scaffold; every other character is prose");
  // a third kernel commit rewords X1, so a link made at the first pin sees an upstream change
  writeFileSync(join(k, "claims.yaml"), claimsV1.replace("An invented claim.", "An invented claim, reworded."));
  g("add", "-A"); g("-c", "user.name=check", "-c", "user.email=check@invalid", "commit", "-qm", "v3");
  const pin3 = g("rev-parse", "HEAD");
  const p3 = parse(readFileSync(join(paper, "paper.yaml"), "utf8"));
  p3.kernels.find((x) => x.name === "inv").pin = pin1;
  writeFileSync(join(paper, "paper.yaml"), emit(p3));
  const ms = join(paper, "manuscript", "s-a.md");
  execFileSync("mkdir", ["-p", join(paper, "manuscript")]);
  writeFileSync(ms, "# First\n\nAn invented sentence. Another one.\n\nA second paragraph.\n");
  const clones = ["--clones", `inv=${k}`];
  r = cli(["link", "add", "--actor", "author", "--section", "s-a", "--paragraph", "1", "--claim", "inv:X1", ...clones]);
  ok(r.code === 0 && readFileSync(ms, "utf8").includes("Another one [@inv:X1].") && r.out.result.version_recorded, "link add: inserts the token before the closing stop and records hash and claim version");
  r = cli(["link", "add", "--actor", "author", "--section", "s-a", "--paragraph", "2", "--claim", "inv:X1", ...clones]);
  r = cli(["link", "add", "--actor", "author", "--section", "s-a", "--paragraph", "0", "--claim", "inv:X1", ...clones]);
  r = cli(["flag", "list", "--actor", "author", ...clones]);
  ok(r.code === 0 && r.out.result.flags.length === 0, "link add: inserting a token ahead of two others renumbers their links, and nothing is flagged");
  r = cli(["link", "add", "--actor", "author", "--section", "s-a", "--paragraph", "1", "--claim", "inv:NOPE", ...clones]);
  ok(r.code === 1 && /not in inv/.test(r.out.error), "link add: a claim the kernel lacks at its pin is refused");
  writeFileSync(ms, readFileSync(ms, "utf8").replace("A second paragraph", "A second, edited paragraph"));
  r = cli(["flag", "list", "--actor", "author", ...clones]);
  const fl = r.out.result.flags;
  ok(fl.length === 1 && fl[0].kind === "passage-edited" && fl[0].paragraph === 2 && fl[0].grade === "alert", "flag list: editing a linked paragraph's prose raises one passage-edited alert on that link only");
  writeFileSync(ms, readFileSync(ms, "utf8").replace("edited paragraph [@inv:X1].", "edited paragraph[@inv:X1]."));
  r = cli(["flag", "clear", "--actor", "author", "--section", "s-a", "--claim", "inv:X1", "--occurrence", "2", "--keep", "yes", ...clones]);
  r = cli(["flag", "list", "--actor", "author", ...clones]);
  ok(r.code === 0 && r.out.result.flags.length === 0, "flag clear: --keep yes re-confirms the link and the flag is gone; moving a token within its paragraph raises nothing");
  const p4 = parse(readFileSync(join(paper, "paper.yaml"), "utf8"));
  p4.kernels.find((x) => x.name === "inv").pin = pin3;
  writeFileSync(join(paper, "paper.yaml"), emit(p4));
  r = cli(["flag", "list", "--actor", "author", ...clones]);
  ok(r.out.result.flags.length === 3 && r.out.result.flags.every((f) => f.kind === "upstream-changed"), "flag list: moving the pin past a reworded claim flags every link to it as upstream-changed");
  r = cli(["flag", "list", "--actor", "author"]);
  ok(r.out.result.flags.length === 0 && r.out.result.upstream_unchecked.includes("inv"), "flag list: without a clone, upstream changes go unchecked and the result says so");
  const before3 = readFileSync(ms, "utf8");
  r = cli(["flag", "clear", "--actor", "author", "--section", "s-a", "--claim", "inv:X1", "--occurrence", "0", "--keep", "no"]);
  ok(r.code === 0 && prose(readFileSync(ms, "utf8")) === prose(before3) && (readFileSync(ms, "utf8").match(/\[@inv:X1\]/g) || []).length === 2, "flag clear: --keep no removes the token and its link and leaves the prose as it was");
  for (const n of ["0", "1"]) cli(["link", "confirm", "--actor", "author", "--section", "s-a", "--claim", "inv:X1", "--occurrence", n, ...clones]);
  r = cli(["flag", "list", "--actor", "author", ...clones]);
  ok(r.out.result.flags.length === 0, "link confirm: confirming at the new pin clears upstream flags, and the removal renumbered the rest");
  writeFileSync(ms, readFileSync(ms, "utf8").replace("A second", "A typed [@inv:X2] second"));
  r = cli(["flag", "list", "--actor", "author", ...clones]);
  ok(r.out.result.flags.some((f) => f.kind === "unrecorded"), "flag list: a token typed by hand with no ledger entry is flagged unrecorded");
  // ---- the permission table, changed through its own command and journaled ----
  r = cli(["permissions", "set", "--actor", "model", "--function", "link.add", "--for", "model", "--cell", "allow"]);
  ok(r.code === 1 && /denied/.test(r.out.error), "permissions set: a model cannot open the table under an empty table");
  r = cli(["permissions", "set", "--actor", "author", "--function", "claim.order", "--for", "model", "--cell", "allow-with-reason"]);
  ok(r.code === 0 && r.out.result.changes.length === 1, "permissions set: the author sets one cell");
  const presetFile = join(dir, "preset.yaml");
  writeFileSync(presetFile, emit({ cells: { "link.add": { model: "allow" }, "prose.write": { model: "deny", collaborator: "deny" } } }));
  r = cli(["permissions", "set", "--actor", "author", "--preset", presetFile]);
  ok(r.code === 0 && r.out.result.changes.length === 3, "permissions set: a preset file imports several cells at once");
  const jl = readFileSync(join(paper, "permissions.journal.ndjson"), "utf8").trim().split("\n").map((l) => JSON.parse(l));
  const lines = readFileSync(join(paper, "permissions.journal.ndjson"), "utf8").trim().split("\n");
  ok(jl.length === 2 && jl[0].prev === null && jl[1].prev === createHash("sha256").update(lines[0]).digest("hex") && jl[1].table_before === jl[0].table_after, "permissions journal: every change is a line chained to the one before, with the table hash before and after");
  // ---- exports: the manuscript through a profile, signs derived at the pin ----
  const ek = join(dir, "export-kernel");
  const eg = (...a) => execFileSync("git", ["-C", ek, ...a], { encoding: "utf8" }).trim();
  execFileSync("git", ["init", "-q", ek]);
  execFileSync("mkdir", ["-p", join(ek, "claims")]);
  writeFileSync(join(ek, "claims", "claims.yaml"), [
    "claims:",
    "  - id: R1", "    claim: \"Grounded, with a comma, and 'quotes'.\"", "    register: evidence", "    terminals: [\"bib: key2020\", \"ruling: author, 2026-01-01\"]",
    "  - id: S1", "    claim: Owes a source.", "    register: evidence", "    terminals:", "      - \"missing: Someone, A Book (secondary)\"",
    "  - id: C1", "    claim: \"A conjecture.\"", "    register: conjecture",
    "  - id: Q1", "    claim: \"Does it hold?\"", "    register: design",
    "  - id: K1", "    claim: \"Ruled dead.\"", "    register: evidence", "",
  ].join("\n"));
  writeFileSync(join(ek, "claims", "standing.yaml"), "K1:\n  standing: killed\nR1:\n  standing: ruled\n");
  execFileSync("mkdir", ["-p", join(ek, "phrasing")]);
  writeFileSync(join(ek, "phrasing", "bank.yaml"), "entries:\n  - id: PB-001\n    text: \"A fixed line, word for word.\"\n    source: model\n");
  eg("add", "-A"); eg("-c", "user.name=check", "-c", "user.email=check@invalid", "commit", "-qm", "v1");
  const epin = eg("rev-parse", "HEAD");
  const ep = join(dir, "export-paper");
  const ecli = (args) => {
    try { return { code: 0, out: JSON.parse(execFileSync(process.execPath, [CLI, ...args, "--paper", ep], { encoding: "utf8", env: { ...process.env, TRELLISING_ACTOR: "" } })) }; }
    catch (e) { let out = null; try { out = JSON.parse(e.stdout); } catch { /* not JSON */ } return { code: e.status, out }; }
  };
  ecli(["paper", "init", "--actor", "author", "--id", "piece", "--title", "An invented piece"]);
  r = ecli(["kernel", "add", "--actor", "author", "--name", "inv", "--repo", "invented/kernel", "--pin", epin, "--site", "https://example.invalid/claims/{id}"]);
  ok(r.code === 0 && r.out.result.kernel.site === "https://example.invalid/claims/{id}", "kernel add: --site stores a claim page template");
  r = ecli(["kernel", "add", "--actor", "author", "--name", "bad", "--repo", "invented/kernel", "--pin", epin, "--site", "https://example.invalid/claims"]);
  ok(r.code === 1, "kernel add: a site template without {id} is refused");
  ecli(["section", "add", "--actor", "author", "--id", "s1", "--title", "Opening"]);
  execFileSync("mkdir", ["-p", join(ep, "manuscript")]);
  writeFileSync(join(ep, "manuscript", "s1.md"), "Plain *prose* & more [@inv:R1] [@inv:S1].\n\n{{inv:PB-001}}\n\nThe rest [@inv:C1] [@inv:Q1] [@inv:K1], and a ghost [@inv:GONE].\n");
  const marks = { R1: "read", S1: "secondary", C1: "conjecture", Q1: "question", K1: "killed" };
  r = ecli(["compile", "--actor", "author", "--export", "substack", "--clones", `inv=${ek}`]);
  ok(r.code === 0 && r.out.result.claims.length === 5 && r.out.result.claims.every((c) => c.mark === marks[c.id] && c.sign === SIGNS[c.mark]), "compile: each claim's mark is derived at the pin (read, secondary, conjecture, question, killed) and drawn as its sign");
  const html = r.out.result.output || "";
  ok(html.includes(`Plain <em>prose</em> &amp; more <a href="https://example.invalid/claims/R1" title="inv:R1 (read)">${SIGNS.read}</a>`), "compile substack: a reference becomes its sign linked to the kernel's claim page, and prose passes through escaped");
  ok(html.includes("<p>A fixed line, word for word.</p>") && /Fixed statements[\s\S]*inv:PB-001 \(source: model\)/.test(html), "compile substack: a fixed statement is placed verbatim and disclosed with its source");
  ok(/Claims in this piece[\s\S]*Grounded, with a comma, and &#39;quotes&#39;\.|Claims in this piece[\s\S]*Grounded, with a comma, and 'quotes'\./.test(html), "compile substack: the claim key lists each claim with its text read at the pin");
  ok(html.includes("a ghost [unresolved inv:GONE]") && r.out.result.unresolved.length === 1 && r.out.result.unresolved[0].ref === "inv:GONE", "compile: an unresolved reference stays visible in the output and is listed once");
  ok(!/glyph|sign|mark/.test(readFileSync(join(ep, "paper.yaml"), "utf8")), "compile: no sign or mark is written to paper.yaml (SK-31)");
  ok(/<body>[\s\S]*<h1>[^<]*<\/h1>\n<blockquote><p>Every claim carries one glyph: ● read · ◐ secondary · ○ conjecture\./.test(html), "compile substack: a legend callout opens the post, listing the profile's glyphs");
  ok(JSON.stringify(r.out.result.undrawn.map((u) => u.mark).sort()) === JSON.stringify(["killed", "question"]), "compile substack: claims whose mark the profile does not draw (killed, question) are reported, not hidden");
  ok(r.out.result.link_fallback.length === 5, "compile substack: with no identities.json every link falls back to the claim page chain, and the result says so");
  const ident = createHash("sha256").update("invented").digest("hex");
  writeFileSync(join(ep, "identities.json"), JSON.stringify({ "inv:R1": ident }));
  r = ecli(["compile", "--actor", "author", "--export", "substack", "--clones", `inv=${ek}`]);
  ok(r.code === 0 && r.out.result.output.includes(`href="https://a-viable-fork.github.io/Knowledge-Game/app/#community=a-viable-fork&amp;claim=${ident}"`) && r.out.result.link_fallback.length === 4, "compile substack: a claim with an identity links to it in the Knowledge Game by the app's deep link");
  writeFileSync(join(ep, "identities.json"), JSON.stringify({ "inv:R1": "nothex" }));
  r = ecli(["compile", "--actor", "author", "--export", "substack", "--clones", `inv=${ek}`]);
  ok(r.code === 1 && /64-hex/.test(r.out.error), "compile: an identities file holding anything but claim identities is refused");
  rmSync(join(ep, "identities.json"));
  ok(checkProfile({ export: 1, name: "x", format: "html", claim: "{sign}", fixed: "{text}", unresolved: "?", link: "https://e.invalid/{community}/{nope}" }).length === 2, "export check: a link template's unknown field, and {community} with no community, are named");
  r = ecli(["compile", "--actor", "author", "--export", "substack", "--clones", `inv=${ek}`]);
  ok(r.out.result.email && r.out.result.email.clips === false && r.out.result.email.links >= 5 && r.out.result.email.hidden_behind_clip.length === 0, "compile substack: the email reading estimates size and links, and a short post is not clipped");
  execFileSync("mkdir", ["-p", join(ep, "exports")]);
  writeFileSync(join(ep, "exports", "tiny.json"), JSON.stringify({ ...JSON.parse(readFileSync(join(ROOT, "trellising", "exports", "substack.json"), "utf8")), name: "tiny", email: { clip_bytes: 26000, link_bytes: 300, template_bytes: 25000 } }));
  const pv = join(ep, "preview.html");
  r = ecli(["compile", "--actor", "author", "--export", "tiny", "--clones", `inv=${ek}`, "--preview", pv]);
  ok(r.code === 0 && r.out.result.email.clips && r.out.result.email.hidden_behind_clip.includes("Substack's footer (unsubscribe link)") && /^\d+ of \d+$/.test(r.out.result.email.essay_blocks_shown) && readFileSync(pv, "utf8").includes('<div class="clip">'), "compile --preview: past the clip size the reading names what hides behind the clip, and the preview draws the line");
  r = ecli(["compile", "--actor", "author", "--export", "markdown", "--clones", `inv=${ek}`, "--preview", pv]);
  ok(r.code === 1 && /no email section/.test(r.out.error), "compile --preview: a profile with no email section is refused");
  ok(checkProfile({ export: 1, name: "x", format: "markdown", claim: "{sign}", fixed: "{text}", unresolved: "?", email: { clip_bytes: 1 } }).some((x) => /html profiles only/.test(x)), "export check: an email section on a Markdown profile is named");
  writeFileSync(join(ek, "claims", "claims.yaml"), readFileSync(join(ek, "claims", "claims.yaml"), "utf8").replace("  - id: C1\n", "  - id: C1\n    kind: rightness\n").replace("  - id: S1\n", "  - id: S1\n    kind: truth\n"));
  eg("add", "-A"); eg("-c", "user.name=check", "-c", "user.email=check@invalid", "commit", "-qm", "kinds");
  const typedPin = eg("rev-parse", "HEAD");
  const pt = parse(readFileSync(join(ep, "paper.yaml"), "utf8")); const oldPin = pt.kernels[0].pin; pt.kernels[0].pin = typedPin; writeFileSync(join(ep, "paper.yaml"), emit(pt));
  r = ecli(["compile", "--actor", "author", "--export", "substack-typed", "--clones", `inv=${ek}`]);
  const byId = Object.fromEntries((r.out && r.out.result.claims || []).map((c) => [c.id, c]));
  ok(r.code === 0 && byId.S1.sign === "◐" && byId.S1.type === "truth" && byId.C1.sign === "□" && byId.C1.type === "rightness" && r.out.result.output.includes('style="color:#c2410c;text-decoration:none">□</a>'), "compile substack-typed: fill is the mark, shape and color are the claim's kind (a rightness conjecture is an orange empty square)");
  ok(byId.R1.sign === "●" && byId.R1.color === "#55595f", "compile substack-typed: a claim with no kind takes the profile's default shape and color");
  pt.kernels[0].pin = oldPin; writeFileSync(join(ep, "paper.yaml"), emit(pt));
  ok(checkProfile({ export: 1, name: "x", format: "html", claim: "{sign}", fixed: "{text}", unresolved: "?", types: { field: "kind", map: { a: { shape: "circle", color: "#000000" }, b: { shape: "circle", color: "#ff0000" } } } }).some((x) => /each type needs its own shape/.test(x)), "export check: two types on one shape are refused, so type never rides on color alone");
  r = ecli(["compile", "--actor", "author", "--export", "markdown", "--clones", `inv=${ek}`]);
  ok(r.code === 0 && r.out.result.output.includes(`[${SIGNS.read}](https://example.invalid/claims/R1 "inv:R1 (read)")`) && r.out.result.output.startsWith("# An invented piece"), "compile markdown: the same paper renders as Markdown sign links");
  execFileSync("mkdir", ["-p", join(ep, "exports")]);
  writeFileSync(join(ep, "exports", "plain.json"), JSON.stringify({ export: 1, name: "plain", format: "markdown", signs: { read: "(R)" }, claim: " <{sign}:{id}>", fixed: "\"{text}\"", unresolved: "??", key: null, disclosure: null }));
  r = ecli(["compile", "--actor", "author", "--export", "plain", "--clones", `inv=${ek}`]);
  ok(r.code === 0 && r.out.result.output.includes("more <(R):R1> <" + SIGNS.secondary + ":S1>.") && !r.out.result.output.includes("Claims in this piece"), "compile: a paper's own profile in exports/ sets its signs and templates and can drop the key");
  r = ecli(["export", "list", "--actor", "author"]);
  ok(r.code === 0 && ["markdown", "substack", "plain"].every((n) => r.out.result.some((x) => x.name === n && x.ok)), "export list: built-in profiles and the paper's own, each checked");
  writeFileSync(join(ep, "exports", "broken.json"), JSON.stringify({ export: 1, name: "broken", format: "pdf", claim: "{nope}", fixed: "{text}", unresolved: "?" }));
  r = ecli(["export", "check", "--actor", "author", "--export", "broken"]);
  ok(r.code === 1 && r.out.result.errors.some((x) => /format/.test(x)) && r.out.result.errors.some((x) => /\{nope\}/.test(x)), "export check: a bad format and an unknown template field are named");
  r = ecli(["compile", "--actor", "author", "--export", "broken", "--clones", `inv=${ek}`]);
  ok(r.code === 1 && !existsSync(join(ep, "out.html")), "compile: an invalid profile is refused before anything is written");
  r = ecli(["compile", "--actor", "model", "--export", "substack", "--clones", `inv=${ek}`]);
  ok(r.code === 1 && /denied/.test(r.out.error), "compile: under an empty table a model cannot compile");
  r = ecli(["compile", "--actor", "author", "--export", "substack"]);
  ok(r.code === 2, "compile: --clones is required, since marks and text are read at the pin");
  ok(JSON.stringify(scalarFields("  - id: A\n    terminals: [\"a, b\", 'c''d', e]\n    claim: >\n      folded\n      text\n")) === JSON.stringify({ id: "A", terminals: ["a, b", "c'd", "e"], claim: "folded text" }), "scalarFields: flow lists split outside quotes, and folded scalars join");
  ok(markOf({ register: "evidence", terminals: ["missing: X (read, 2026)"] }, null) === "read" && markOf({ register: "evidence", terminals: ["missing: X"] }, null) === "secondary", "markOf: an unmarked missing source reads as owed (secondary); one marked read does not");
  ok(checkProfile(JSON.parse(readFileSync(join(ROOT, "trellising", "exports", "substack.json"), "utf8"))).length === 0 && checkProfile(JSON.parse(readFileSync(join(ROOT, "trellising", "exports", "markdown.json"), "utf8"))).length === 0, "exports: the built-in profiles pass their own check");
  // ---- the desk's read and write commands: paper show, claim list, prose write, link add at a cursor ----
  r = ecli(["paper", "show", "--actor", "author"]);
  ok(r.code === 0 && r.out.result.sections.length === 1 && r.out.result.sections[0].text.startsWith("Plain *prose*") && Array.isArray(r.out.result.links), "paper show: returns paper.yaml, each section's text and the active links");
  r = ecli(["claim", "list", "--actor", "author", "--clones", `inv=${ek}`]);
  const kl = r.out && r.out.result.kernels[0];
  ok(r.code === 0 && kl.claims.length === 5 && kl.claims.every((c) => c.mark === marks[c.id]) && kl.fixed[0].ref === "inv:PB-001" && kl.fixed[0].source === "model", "claim list: every claim with its mark and text, and every fixed statement with its source, read at the pin");
  const s1 = join(ep, "manuscript", "s1.md");
  const t0 = readFileSync(s1, "utf8");
  const mid = t0.indexOf("prose") + 2;
  r = ecli(["link", "add", "--actor", "author", "--section", "s1", "--at", String(mid), "--claim", "inv:C1", "--clones", `inv=${ek}`]);
  ok(r.code === 0 && readFileSync(s1, "utf8").startsWith("Plain *prose* [@inv:C1] &") && prose(readFileSync(s1, "utf8")) === prose(t0), "link add --at: a cursor inside a word or emphasis places the token at the first point after it that keeps prose and leaves prose unchanged");
  r = ecli(["link", "add", "--actor", "author", "--section", "s1", "--at", String(readFileSync(s1, "utf8").indexOf("\n\n") + 1), "--claim", "inv:C1"]);
  ok(r.code === 1 && /between paragraphs/.test(r.out.error), "link add --at: a point between paragraphs is refused");
  r = ecli(["link", "add", "--actor", "author", "--section", "s1", "--claim", "inv:C1"]);
  ok(r.code === 2, "link add: needs --paragraph or --at");
  const t1 = readFileSync(s1, "utf8");
  r = ecli(["prose", "write", "--actor", "author", "--section", "s1", "--text", t1.replace("The rest", "Everything else")]);
  ok(r.code === 0 && r.out.result.prose_changed && !r.out.result.scaffold_changed && readFileSync(s1, "utf8").includes("Everything else"), "prose write: the author rewrites prose around the tokens");
  r = ecli(["prose", "write", "--actor", "author", "--section", "s1", "--text", readFileSync(s1, "utf8").replace(" [@inv:K1]", "")]);
  ok(r.code === 1 && /link add or link remove/.test(r.out.error) && readFileSync(s1, "utf8").includes("[@inv:K1]"), "prose write: dropping a token is refused and the file is untouched; links change only through link commands");
  r = ecli(["prose", "write", "--actor", "model", "--section", "s1", "--text", readFileSync(s1, "utf8").replace("Everything else", "Model words")]);
  ok(r.code === 1 && /denied/.test(r.out.error) && !readFileSync(s1, "utf8").includes("Model words"), "prose write: under an empty table a model cannot write prose");
  const elog = readFileSync(join(ep, "trellising.log.ndjson"), "utf8").trim().split("\n").map((l) => JSON.parse(l)).filter((e) => e.command === "prose.write");
  ok(elog.length === 3 && elog.every((e) => typeof e.args.text === "object" && /^[0-9a-f]{64}$/.test(e.args.text.sha256)), "log: a prose write is logged with the text's hash and length, never the text");
  // ---- fixed statements by command ----
  const t2 = readFileSync(s1, "utf8");
  r = ecli(["fixed", "place", "--actor", "author", "--section", "s1", "--at", String(t2.indexOf("Everything")), "--ref", "inv:PB-001", "--clones", `inv=${ek}`]);
  ok(r.code === 0 && prose(readFileSync(s1, "utf8")) === prose(t2) && (readFileSync(s1, "utf8").match(/\{\{inv:PB-001\}\}/g) || []).length === 2, "fixed place: places a bank entry's token at an offset, prose unchanged");
  r = ecli(["fixed", "place", "--actor", "author", "--section", "s1", "--at", "0", "--ref", "inv:PB-999", "--clones", `inv=${ek}`]);
  ok(r.code === 1 && /not in inv's bank/.test(r.out.error), "fixed place: an entry the bank lacks at the pin is refused");
  r = ecli(["fixed", "remove", "--actor", "author", "--section", "s1", "--ref", "inv:PB-001", "--occurrence", "1"]);
  ok(r.code === 0 && prose(readFileSync(s1, "utf8")) === prose(t2) && (readFileSync(s1, "utf8").match(/\{\{inv:PB-001\}\}/g) || []).length === 1, "fixed remove: removes one token and leaves prose as it was");
  // ---- the desk server: a local page over the same commands ----
  const { makeServer } = await import("../trellising/desk/serve.mjs");
  const srv = makeServer({ paper: ep, clones: `inv=${ek}`, actor: "author", actorId: "check" });
  await new Promise((res) => srv.listen(0, "127.0.0.1", res));
  const base = `http://127.0.0.1:${srv.address().port}`;
  try {
    const post = (body, headers = {}) => fetch(`${base}/run`, { method: "POST", headers: { "content-type": "application/json", ...headers }, body: JSON.stringify(body) });
    let h = await fetch(`${base}/`);
    ok(h.status === 200 && (await h.text()).includes("/desk.js"), "desk: serves the page");
    h = await fetch(`${base}/design-contract.js`);
    ok(h.status === 200 && (await h.text()).includes("export function markSvg"), "desk: serves the design contract module the marks come from");
    h = await fetch(`${base}/../paper.yaml`);
    const h2 = await fetch(`${base}/trellising/cli.mjs`);
    ok(h.status === 404 && h2.status === 404, "desk: serves only its listed files");
    let j = await (await post({ command: "claim.list", args: {} })).json();
    ok(j.ok && j.result.kernels[0].claims.length === 5 && j.actor.id === "check", "desk: runs a command through the CLI as the configured actor, adding the clones");
    j = await (await post({ command: "rm.rf", args: {} })).json();
    ok(!j.ok && /unknown command/.test(j.error), "desk: refuses a command outside the CLI's table");
    j = await (await post({ command: "claim.list", args: { actor: "model", paper: "/" } })).json();
    ok(j.ok && j.actor.class === "author", "desk: a request cannot change the actor or the paper");
    const { request } = await import("node:http");
    const status = await new Promise((res) => { const q = request(`${base}/run`, { method: "POST", headers: { host: "evil.example", "content-type": "application/json" } }, (x) => { x.resume(); res(x.statusCode); }); q.end("{}"); });
    ok(status === 403, "desk: refuses a request addressed to another host name");
    h = await fetch(`${base}/run`, { method: "POST", headers: { "content-type": "text/plain" }, body: "{}" });
    ok(h.status === 415, "desk: refuses a POST that is not JSON");
    // ---- place notes: right-click or long-press anywhere leaves a note where it was left ----
    const notesMod = await import("../api/ui-notes.js");
    h = await fetch(`${base}/periphery/ui-notes.js`);
    const h3 = await fetch(`${base}/api/ui-notes.js`);
    ok(h.status === 200 && (await h.text()).includes("export function installNotes") && h3.status === 200, "notes: the desk serves the shared gesture module and the record module it imports");
    ok(readFileSync(join(ROOT, "trellising", "desk", "desk.js"), "utf8").includes("installNotes(") && readFileSync(join(ROOT, "trellising", "desk", "index.html"), "utf8").includes('id="notes"'), "notes: the desk installs the gesture and has a Notes toggle");
    const meta = await (await fetch(`${base}/commands`)).json();
    ok(meta.build === null || /^[0-9a-f]{12}$/.test(meta.build), "notes: the desk names its build, so a note says which build it was left on");
    const li = { tagName: "LI", id: "", classList: ["claim"], children: [], textContent: "  A claim\n about   the race  " };
    const ul = { tagName: "UL", id: "claims", classList: [], children: [li, { tagName: "LI" }] };
    li.parentElement = ul;
    const rec = notesMod.makeRecord({ surface: "trellising-desk", build: "abc", view: "write:s1", target: li, x: 120, y: 60, viewport: { w: 1200, h: 600 }, note: "This list scrolls past the fold", now: new Date("2026-01-02T03:04:05Z") });
    ok(rec.target.path === "#claims > li.claim:nth-of-type(1)" && rec.target.text === "A claim about the race" && rec.point.fx === 0.1 && rec.point.fy === 0.1, "notes: a record finds its element by a short path from the nearest id, with the nearby text and the point as a fraction of the window");
    const ta = { tagName: "TEXTAREA", id: "", classList: [], value: "x".repeat(200) + "HERE" + "y".repeat(200), selectionStart: 202 };
    ok(notesMod.snippetOf(ta).includes("HERE") && notesMod.snippetOf(ta).length <= 80, "notes: in a text field the snippet is the words around the caret, never the whole text");
    ok(notesMod.validateRecord(rec).length === 0 && notesMod.validateRecord({ ...rec, note: " " }).length === 1 && notesMod.validateRecord({ ...rec, extra: 1 }).length === 1, "notes: the record validates, and an empty note or an unknown field is refused");
    j = await (await post({ command: "note.add", args: { record: rec } })).json();
    ok(j.ok && j.result.id === rec.id, "notes: note add keeps a place note through the CLI");
    j = await (await post({ command: "note.add", args: { record: { ...rec, note: "" } } })).json();
    ok(!j.ok && /not a valid record/.test(j.error), "notes: an invalid record is refused and not kept");
    r = ecli(["note", "add", "--actor", "author", "--note", "From the shell"]);
    ok(r.code === 0, "notes: a plain note can be left from the shell");
    r = ecli(["note", "add", "--actor", "model", "--note", "A model note"]);
    ok(r.code === 1 && /denied/.test(r.out.error), "notes: under an empty table a model cannot leave a note");
    j = await (await post({ command: "note.list", args: { surface: "trellising-desk" } })).json();
    const kept = readFileSync(join(ep, "ui-notes.ndjson"), "utf8").trim().split("\n").map((l) => JSON.parse(l));
    ok(j.ok && j.result.notes.length === 1 && j.result.notes[0].note === rec.note && kept.length === 2 && kept.every((n) => n.by && n.by.class === "author"), "notes: note list returns a surface's notes, each kept with who left it");
  } finally { srv.close(); }
  const msrv = makeServer({ paper: ep, clones: `inv=${ek}`, actor: "model", actorId: "check" });
  await new Promise((res) => msrv.listen(0, "127.0.0.1", res));
  try {
    const j = await (await fetch(`http://127.0.0.1:${msrv.address().port}/run`, { method: "POST", headers: { "content-type": "application/json" }, body: JSON.stringify({ command: "prose.write", args: { section: "s1", text: "x" } }) })).json();
    ok(!j.ok && /denied/.test(j.error), "desk: a desk run as a model is held to the same table (prose write denied)");
  } finally { msrv.close(); }
} finally {
  rmSync(dir, { recursive: true, force: true });
}

// ---- the command core is portable: no platform module, and an in-memory io gives the same paper ----
console.log(H);
console.log("CHECK-TRELLISING: the command core runs over any io (the phone's included)");
{
  const { readdirSync } = await import("node:fs");
  const coreFiles = ["core/commands.mjs", ...readdirSync(join(ROOT, "trellising", "lib")).filter((f) => f.endsWith(".mjs")).map((f) => `lib/${f}`)];
  const platform = coreFiles.filter((f) => /from\s+["']node:|require\(/.test(readFileSync(join(ROOT, "trellising", f), "utf8")));
  ok(platform.length === 0, `core: core/ and lib/ import no platform module${platform.length ? ` (${platform.join(", ")})` : ""}`);
  const { execute } = await import("../trellising/core/commands.mjs");
  const pin = "a".repeat(40);
  const kernelFiles = { "claims/claims.yaml": "# invented kernel\nclaims:\n  - id: X1\n    claim: \"An invented claim.\"\n" };
  const memIo = () => {
    const files = new Map();
    return {
      files,
      paper: {
        read: (r) => (files.has(r) ? files.get(r) : null), write: (r, t) => files.set(r, t), append: (r, t) => files.set(r, (files.get(r) || "") + t),
        list: (d) => [...files.keys()].filter((k) => k.startsWith(`${d}/`)).map((k) => k.slice(d.length + 1)), where: (r) => `mem:${r}`,
      },
      host: { read: () => null, write: () => {}, where: (x) => `host:${x}` },
      kernels: (c) => (c === undefined ? {} : { inv: (p, path) => (p === pin && path in kernelFiles ? kernelFiles[path] : null) }),
      verifyPin: () => true,
      builtinExports: () => ({}),
      now: () => "2026-01-01T00:00:00.000Z",
    };
  };
  const io = memIo();
  const author = { actor: { class: "author", id: "author" } };
  const steps = [
    ["paper.init", { id: "mem", title: "An invented paper" }],
    ["kernel.add", { name: "inv", repo: "invented/kernel", pin }],
    ["section.add", { id: "s1", title: "One" }],
    ["prose.write", { section: "s1", text: "Prose written on a phone.\n" }],
    ["link.add", { section: "s1", at: "5", claim: "inv:X1", clones: "inv" }],
    ["flag.list", { clones: "inv" }],
  ];
  const outs = steps.map(([c, a]) => execute(io, c, a, author));
  ok(outs.every((o) => o.code === 0), `core: a paper is made, written and linked over an in-memory io${outs.some((o) => o.code) ? ` (${outs.find((o) => o.code).out.error})` : ""}`);
  ok(io.files.get("manuscript/s1.md") === "Prose [@inv:X1] written on a phone.\n", "core: the link lands in memory exactly where the desktop puts it");
  ok(outs[5].out.result.flags.length === 0, "core: a fresh link raises no flag over the in-memory kernel");
  const denied = execute(io, "claim.order", { section: "s1", claim: "inv:X1", to: "0" }, { actor: { class: "model", id: "m" } });
  ok(denied.code === 1 && /denied/.test(denied.out.error), "core: the permission table holds over any io (a model is refused under the empty table)");
  ok((io.files.get("trellising.log.ndjson") || "").trim().split("\n").length === steps.length + 1, "core: each command run against the paper is logged once, the refused one included");
}

console.log(H);
console.log(fails ? `CHECK-TRELLISING: ${fails} failure(s)` : "CHECK-TRELLISING: PASS");
process.exit(fails ? 1 : 0);
