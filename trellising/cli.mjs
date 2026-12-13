#!/usr/bin/env node
// Role: the Trellising command line, the one command set that people and agents both drive. Every
//   command reads flags or a JSON object, checks the paper's permission table for the acting actor,
//   writes paper.yaml, appends one line to the paper's log, and prints one JSON object.
// Contract: `node trellising/cli.mjs <area> <verb> [--flag value ...] [--json '{...}'] [--stdin]`.
//   Common flags: --paper <dir> (default: the current directory), --actor author|collaborator|model
//   (or TRELLISING_ACTOR), --actor-id <name>, --reason <text>. `commands` lists every command and its
//   arguments as JSON. Exit 0: done; 1: refused (permission, or a rule the paper must keep); 2: usage.
// Invariant: one output object per run, on stdout, always JSON. Nothing touches the network. A
//   refused command writes no paper file; it is still logged when the paper exists.
"use strict";
import { readFileSync, writeFileSync, existsSync, mkdirSync, appendFileSync, readdirSync } from "node:fs";
import { createHash } from "node:crypto";
import { execFileSync } from "node:child_process";
import { join, resolve, dirname } from "node:path";
import { emit, parse } from "./lib/yaml-subset.mjs";
import { decide, tableHash, FUNCTIONS, ACTORS, CELLS } from "./lib/permissions.mjs";
import { paragraphs, prose, proseHash, occurrence, classify, tokens } from "./lib/manuscript.mjs";
import { readLedger, activeLinks, computeFlags } from "./lib/ledger.mjs";
import { resolveRefs, claimVersions, readAtPin, blocksFromList, topLevelBlocks, DEFAULT_BANK } from "./lib/kernel-read.mjs";
import { compile, checkProfile, scalarFields, markOf, claimUrl } from "./lib/compile.mjs";
import { makeRecord, validateRecord } from "../api/ui-notes.js";
import { newPaper, addKernel, makePack, validate, JOINS, SHAPES, addSection, moveSection, selectClaim, orderClaim, setRole } from "./lib/paper.mjs";

const PAPER_FILE = "paper.yaml";
const LOG_FILE = "trellising.log.ndjson";
const NOTES_FILE = "ui-notes.ndjson";

// The command table. ids match the permission table's function names; the UI calls these same commands.
export const COMMANDS = {
  "paper.init": {
    about: "start a paper bank in --paper with an empty permission table",
    args: { id: "paper id: lowercase, digits, . _ -", title: "paper title" },
    required: ["id", "title"],
  },
  "paper.check": {
    about: "resolve every claim and fixed-statement reference in the paper against its kernel at the pin",
    args: { clones: "local clones per kernel: name=path,name=path or a JSON map" },
    required: ["clones"],
  },
  "kernel.add": {
    about: "add a kernel at a pin; its name becomes the claim namespace (race:QN6)",
    args: {
      name: "namespace, e.g. race", repo: "owner/name", pin: "full 40-character commit",
      entry: "claims file inside the kernel (default claims/claims.yaml)",
      shape: `one of ${SHAPES.join(", ")} (default single)`,
      bank: "phrasing bank inside the kernel (default phrasing/bank.yaml)",
      clone: "optional local clone; when given, the pin and entry are checked with git",
      site: "optional claim page template holding {id}, as https://example.org/claims/{id}; exports link each claim there",
    },
    required: ["name", "repo", "pin"],
  },
  "section.add": {
    about: "add a section (a part of the document); appended unless --to says where",
    args: { id: "section id", title: "section title", to: "position from 0, or end" },
    required: ["id", "title"],
  },
  "section.move": {
    about: "move a section to a new position",
    args: { id: "section id", to: "position from 0, or end" },
    required: ["id", "to"],
  },
  "claim.select": {
    about: "place a claim in a section by reference; the claim text stays in its kernel",
    args: { section: "section id", claim: "reference kernel:id, as race:QN6", role: "optional role, open vocabulary", to: "position from 0, or end" },
    required: ["section", "claim"],
  },
  "claim.order": {
    about: "move a claim within its section, or into another with --into",
    args: { section: "the section it is in", claim: "reference kernel:id", to: "position from 0, or end", into: "optional target section" },
    required: ["section", "claim", "to"],
  },
  "claim.role": {
    about: "set or clear (none) a claim's role in a section",
    args: { section: "section id", claim: "reference kernel:id", role: "role, or none" },
    required: ["section", "claim", "role"],
  },
  "link.add": {
    about: "link a paragraph to a claim: inserts [@kernel:id] (at the paragraph's end, or at --at) and records the paragraph's prose hash",
    args: {
      section: "section id; its text is manuscript/<section>.md", paragraph: "paragraph index from 0; inserts before its closing stop",
      at: "or a character offset in the section file; a point inside a word moves to the word's end", claim: "reference kernel:id",
      clones: "optional local clones, name=path, to record the claim's version",
    },
    required: ["section", "claim"],
  },
  "link.confirm": {
    about: "re-confirm a link after its paragraph or claim changed (\"still carries it\")",
    args: { section: "section id", claim: "reference kernel:id", occurrence: "which token of that claim in the file, from 0 (default 0)", clones: "optional local clones, name=path" },
    required: ["section", "claim"],
  },
  "link.remove": {
    about: "remove a link and its token (\"no longer carries it\"); the prose is untouched",
    args: { section: "section id", claim: "reference kernel:id", occurrence: "which token, from 0 (default 0)" },
    required: ["section", "claim"],
  },
  "fixed.place": {
    about: "place a fixed statement {{kernel:PB-n}} at a character offset; its text comes verbatim from the bank at compile",
    args: { section: "section id", at: "character offset in the section file", ref: "bank entry kernel:id, as race:PB-001", clones: "optional local clones, name=path, to check the entry exists at the pin" },
    required: ["section", "at", "ref"],
  },
  "fixed.remove": {
    about: "remove a fixed statement's token; the prose is untouched",
    args: { section: "section id", ref: "bank entry kernel:id", occurrence: "which token of that entry in the file, from 0 (default 0)" },
    required: ["section", "ref"],
  },
  "flag.list": {
    about: "list the flags on every link: passage edited, upstream changed, claim gone, unrecorded, token removed",
    args: { clones: "optional local clones, name=path; without one a kernel's upstream changes go unchecked and say so" },
    required: [],
  },
  "flag.clear": {
    about: "clear a flag with one decision: --keep yes confirms the link, --keep no removes it",
    args: { section: "section id", claim: "reference kernel:id", occurrence: "which token, from 0 (default 0)", keep: "yes or no", clones: "optional local clones, name=path" },
    required: ["section", "claim", "keep"],
  },
  "permissions.set": {
    about: "set one cell of the permission table, or import a preset file of cells; every change is journaled",
    args: { function: "function id, as claim.order", for: `actor class: ${ACTORS.join(", ")}`, cell: `${CELLS.join(", ")}, or unset`, preset: "a YAML file holding cells: {function: {actor: cell}}" },
    required: [],
  },
  "prose.classify": {
    about: "classify a change between two versions of a section: prose, scaffold, or both",
    args: { old: "path to the earlier text", new: "path to the later text" },
    required: ["old", "new"],
  },
  "paper.show": {
    about: "read the paper: paper.yaml, every section's text, and the active links",
    args: {},
    required: [],
  },
  "claim.list": {
    about: "list every claim and fixed statement a kernel holds at its pin, with its mark and text, for pickers and views",
    args: { clones: "local clones per kernel, name=path", kernel: "optional: one kernel name" },
    required: ["clones"],
  },
  "prose.write": {
    about: "write a section's text; its claim and fixed-statement tokens must stay as they were (links change through link commands)",
    args: { section: "section id", text: "the section's full new text", from: "or a file holding it" },
    required: ["section"],
  },
  "compile": {
    about: "render the manuscript through an export profile: substack (paste-ready HTML), markdown, or any profile file",
    args: {
      export: "a built-in profile name (substack, markdown), a profile in <paper>/exports/<name>.json, or a path to a profile JSON file",
      clones: "local clones per kernel, name=path; every referenced kernel needs one, to read marks and text at the pin",
      out: "optional file to write; without it the output is in result.output",
      preview: "optional file for an email preview: the post at email width with the estimated Gmail clip line (profiles with email)",
    },
    required: ["export", "clones"],
  },
  "export.list": {
    about: "list the export profiles this paper can use: built-in and its own exports/ folder",
    args: {},
    required: [],
  },
  "export.check": {
    about: "check an export profile file and say what is wrong with it",
    args: { export: "a profile name or path" },
    required: ["export"],
  },
  "note.add": {
    about: "leave a note on the desk's interface at a place (the desk's right-click or long-press), or a plain note from the shell; kept in ui-notes.ndjson",
    args: { record: "a place-note record, as api/ui-notes.js makes it (JSON)", note: "or a plain note's text, kept with surface cli" },
    required: [],
  },
  "note.list": {
    about: "list the notes left on the interface, oldest first",
    args: { surface: "optional: only notes from this surface" },
    required: [],
  },
  "pack.make": {
    about: "group kernels already in the paper into a named pack; federation unless --join says otherwise",
    args: {
      id: "pack id", members: "kernel names, comma separated or a JSON list",
      join: `one of ${JOINS.join(", ")} (default federation)`, host: "compose only: the member that stays native",
      schema: "composite only: the shared schema", out: "optional file to also write the pack to, for reuse",
    },
    required: ["id", "members"],
  },
};

function parseArgs(argv) {
  const pos = [];
  const flags = {};
  for (let i = 0; i < argv.length; i++) {
    const a = argv[i];
    if (a.startsWith("--")) {
      const k = a.slice(2);
      const v = argv[i + 1] !== undefined && !argv[i + 1].startsWith("--") ? argv[++i] : true;
      flags[k] = v;
    } else pos.push(a);
  }
  return { pos, flags };
}

const print = (o) => process.stdout.write(JSON.stringify(o, null, 2) + "\n");
class Refusal extends Error {}
class Usage extends Error {}

function readPaper(dir) {
  const f = join(dir, PAPER_FILE);
  if (!existsSync(f)) throw new Refusal(`no ${PAPER_FILE} in ${dir}; run paper init first`);
  let p;
  try { p = parse(readFileSync(f, "utf8")); } catch (e) { throw new Refusal(`${PAPER_FILE}: ${e.message}`); }
  const errs = validate(p);
  if (errs.length) throw new Refusal(`${PAPER_FILE} is not well formed: ${errs.join("; ")}`);
  return p;
}

function writePaper(dir, p) {
  const errs = validate(p);
  if (errs.length) throw new Error(`internal: refusing to write an invalid paper: ${errs.join("; ")}`);
  writeFileSync(join(dir, PAPER_FILE), emit(p));
}

function verifyPin(clonePath, pin, entry) {
  try {
    execFileSync("git", ["-C", clonePath, "cat-file", "-e", `${pin}:${entry}`], { stdio: "ignore" });
    return true;
  } catch { return false; }
}


const MANUSCRIPT = "manuscript";
const LEDGER_FILE = "links.ndjson";
const JOURNAL_FILE = "permissions.journal.ndjson";

function parseClones(c) {
  if (c === undefined) return {};
  if (typeof c === "object") return Object.fromEntries(Object.entries(c).map(([k, v]) => [k, resolve(v)]));
  if (String(c).trim().startsWith("{")) return parseClones(JSON.parse(c));
  return Object.fromEntries(String(c).split(",").filter(Boolean).map((s) => {
    const i = s.indexOf("=");
    if (i < 1) throw new Usage(`--clones entry ${s} is not name=path`);
    return [s.slice(0, i).trim(), resolve(s.slice(i + 1).trim())];
  }));
}
const indexArg = (v, name, dflt) => {
  if (v === undefined) return dflt;
  if (!/^[0-9]+$/.test(String(v))) throw new Usage(`--${name} must be a whole number from 0`);
  return Number(v);
};
function sectionFile(dir, paper, section) {
  if (!paper.document.parts.some((p) => p.part_id === section)) throw new Refusal(`no section ${section}; add it with section add`);
  const rel = `${MANUSCRIPT}/${section}.md`;
  return { rel, abs: join(dir, rel) };
}
const readText = (f) => (existsSync(f) ? readFileSync(f, "utf8") : "");
const ledgerEntries = (dir) => readLedger(readText(join(dir, LEDGER_FILE)));
function versionOf(paper, clones, ref) {
  const name = ref.slice(0, ref.indexOf(":"));
  const k = paper.kernels.find((x) => x.name === name);
  if (!k) throw new Refusal(`no kernel named ${name} in this paper`);
  if (!clones[name]) return null;
  const v = claimVersions(clones[name], k);
  if (!v) throw new Refusal(`cannot read ${k.entry} at ${k.pin} in ${clones[name]}`);
  if (!v.has(ref.slice(name.length + 1))) throw new Refusal(`${ref} is not in ${name} at ${k.pin.slice(0, 7)}`);
  return v.get(ref.slice(name.length + 1));
}
// writes a section's new text, refusing if the change touched prose: links are scaffold only
function writeScaffold(abs, before, after) {
  if (prose(before) !== prose(after)) throw new Error("internal: a link command changed prose");
  mkdirSync(dirname(abs), { recursive: true });
  writeFileSync(abs, after);
}
function appendLedger(dir, ctx, entries) {
  for (const e of entries) appendFileSync(join(dir, LEDGER_FILE), JSON.stringify({ at: new Date().toISOString(), actor: ctx.actor, ...e, table: ctx.table, reason: ctx.reason ?? null }) + "\n");
}
// after a token for ref is inserted (+1) or removed (-1) at occurrence n, renumber the later ones
function renumber(file, ref, n, delta, total) {
  const moves = [];
  if (delta > 0) for (let k = total - 1; k >= n; k--) moves.push({ op: "move", from_occurrence: k, span: { file, occurrence: k + 1 }, claim: { ref } });
  else for (let k = n + 1; k < total; k++) moves.push({ op: "move", from_occurrence: k, span: { file, occurrence: k - 1 }, claim: { ref } });
  return moves;
}
function confirmEntry(dir, paper, a, ctx, op) {
  const { rel, abs } = sectionFile(dir, paper, a.section);
  const text = readText(abs);
  const n = indexArg(a.occurrence, "occurrence", 0);
  const tok = occurrence(text, a.claim, n);
  if (!tok) throw new Refusal(`no token [@${a.claim}] number ${n} in ${rel}`);
  const clones = parseClones(a.clones);
  const prev = activeLinks(ledgerEntries(dir)).get(`${rel}#${a.claim}#${n}`);
  const version = clones[a.claim.slice(0, a.claim.indexOf(":"))] ? versionOf(paper, clones, a.claim) : (prev ? prev.claim.version : null);
  const para = paragraphs(text)[tok.paragraph];
  const entry = { op, span: { file: rel, occurrence: n, paragraph: tok.paragraph, hash: proseHash(para.text) }, claim: { ref: a.claim, version } };
  appendLedger(dir, ctx, [entry]);
  return { link: entry };
}
function removeLink(dir, paper, a, ctx) {
  const { rel, abs } = sectionFile(dir, paper, a.section);
  const text = readText(abs);
  const n = indexArg(a.occurrence, "occurrence", 0);
  const tok = occurrence(text, a.claim, n);
  if (!tok) throw new Refusal(`no token [@${a.claim}] number ${n} in ${rel}`);
  const total = tokens(text).filter((t) => t.kind === "claim" && t.ref === a.claim).length;
  let start = tok.offset;
  if (start > 0 && text[start - 1] === " ") start--;
  const after = text.slice(0, start) + text.slice(tok.offset + tok.length);
  writeScaffold(abs, text, after);
  appendLedger(dir, ctx, [{ op: "remove", span: { file: rel, occurrence: n, paragraph: tok.paragraph }, claim: { ref: a.claim } }, ...renumber(rel, a.claim, n, -1, total)]);
  return { removed: { file: rel, ref: a.claim, occurrence: n } };
}
function manuscriptFiles(dir) {
  const d = join(dir, MANUSCRIPT);
  if (!existsSync(d)) return {};
  return Object.fromEntries(readdirSync(d).filter((f) => f.endsWith(".md")).sort().map((f) => [`${MANUSCRIPT}/${f}`, readFileSync(join(d, f), "utf8")]));
}
function journal(dir, ctx, change) {
  const f = join(dir, JOURNAL_FILE);
  const lines = readText(f).split("\n").filter(Boolean);
  const prev = lines.length ? createHash("sha256").update(lines[lines.length - 1]).digest("hex") : null;
  appendFileSync(f, JSON.stringify({ at: new Date().toISOString(), actor: ctx.actor, reason: ctx.reason ?? null, ...change, prev }) + "\n");
}

const BUILTIN_EXPORTS = join(dirname(new URL(import.meta.url).pathname), "exports");
function exportFiles(dir) {
  const out = {};
  for (const [where, d] of [["built-in", BUILTIN_EXPORTS], ["paper", join(dir, "exports")]]) {
    if (!existsSync(d)) continue;
    for (const f of readdirSync(d).filter((x) => x.endsWith(".json")).sort()) out[f.slice(0, -5)] = { where, file: join(d, f) };
  }
  return out;
}
function loadProfile(dir, name) {
  const known = exportFiles(dir);
  const file = known[name] ? known[name].file : resolve(String(name));
  if (!existsSync(file)) throw new Refusal(`no export profile ${name}; built-in and paper profiles: ${Object.keys(known).join(", ")}`);
  let p;
  try { p = JSON.parse(readFileSync(file, "utf8")); } catch (e) { throw new Refusal(`${file} is not JSON: ${e.message}`); }
  return { profile: p, file, errors: checkProfile(p) };
}
// a kernel's claims, standing, bank and claim line numbers, read at its pin
function readKernel(clonePath, k) {
  const claimsText = readAtPin(clonePath, k.pin, k.entry);
  if (claimsText === null) throw new Refusal(`cannot read ${k.entry} at ${k.pin} in ${clonePath}`);
  const claims = new Map([...blocksFromList(claimsText, "claims")].map(([id, b]) => [id, scalarFields(b)]));
  const lines = new Map();
  claimsText.split(/\r?\n/).forEach((l, i) => { const m = l.match(/^ {0,4}- (?:\{\s*)?id:\s*["']?([A-Za-z0-9_.:-]+)/); if (m && !lines.has(m[1])) lines.set(m[1], i + 1); });
  const dir = k.entry.includes("/") ? k.entry.slice(0, k.entry.lastIndexOf("/") + 1) : "";
  const st = readAtPin(clonePath, k.pin, `${dir}standing.yaml`);
  const standing = new Map(st === null ? [] : [...topLevelBlocks(st)].map(([id, b]) => [id, { standing: ((b.match(/^\s+standing:\s*['"]?([A-Za-z-]+)/m) || [])[1]) || null }]));
  const bt = readAtPin(clonePath, k.pin, k.bank || DEFAULT_BANK);
  const bank = new Map(bt === null ? [] : [...blocksFromList(bt, "entries")].map(([id, b]) => [id, scalarFields(b)]));
  return { claims, standing, bank, lines };
}

function run(command, a, dir, paper, ctx) {
  if (command === "export.list") {
    return Object.entries(exportFiles(dir)).map(([name, x]) => {
      let about = null, errors;
      try { const p = JSON.parse(readFileSync(x.file, "utf8")); about = p.about || null; errors = checkProfile(p); } catch (e) { errors = [e.message]; }
      return { name, where: x.where, file: x.file, about, ok: errors.length === 0, errors };
    });
  }
  if (command === "export.check") {
    const { file, errors } = loadProfile(dir, a.export);
    if (errors.length) { const e = new Refusal(`${file}: ${errors.length} problem(s)`); e.result = { file, errors }; throw e; }
    return { file, ok: true };
  }
  if (command === "fixed.place") {
    const { rel, abs } = sectionFile(dir, paper, a.section);
    const text = readText(abs);
    if (!/^[a-z][a-z0-9-]{0,31}:[A-Za-z0-9_.:-]+$/.test(String(a.ref))) throw new Usage("--ref must be a bank entry kernel:id, as race:PB-001");
    const name = a.ref.slice(0, a.ref.indexOf(":"));
    const k = paper.kernels.find((x) => x.name === name);
    if (!k) throw new Refusal(`no kernel named ${name} in this paper`);
    const clones = parseClones(a.clones);
    if (clones[name] && !readKernel(clones[name], k).bank.has(a.ref.slice(name.length + 1))) throw new Refusal(`${a.ref} is not in ${name}'s bank at ${k.pin.slice(0, 7)}`);
    let at = indexArg(a.at, "at", undefined);
    if (at > text.length) throw new Refusal(`--at ${at} is past the end of ${rel}`);
    for (const t of tokens(text)) if (at > t.offset && at < t.offset + t.length) at = t.offset + t.length;
    const para = paragraphs(text).find((p) => at >= p.start && at <= p.end);
    const base = prose(text);
    const tok = `{{${a.ref}}}`;
    const place = (x) => {
      if (para) { let e = x; while (e > para.start && /[ \t]/.test(text[e - 1])) e--; const out = text.slice(0, e) + ` ${tok}` + text.slice(e); return prose(out) === base ? out : null; }
      const out = text.slice(0, x) + `${x > 0 && text[x - 1] !== "\n" ? "\n" : ""}${tok}\n` + text.slice(x);
      return prose(out) === base ? out : null;
    };
    let after = null;
    for (let x = at; x <= (para ? para.end : at) && after === null; x++) after = place(x);
    if (after === null) throw new Refusal(`no place at or after --at ${at} takes the statement without changing prose`);
    writeScaffold(abs, text, after);
    return { file: rel, ref: a.ref, verified: Boolean(clones[name]) };
  }
  if (command === "fixed.remove") {
    const { rel, abs } = sectionFile(dir, paper, a.section);
    const text = readText(abs);
    const n = indexArg(a.occurrence, "occurrence", 0);
    const tok = tokens(text).filter((t) => t.kind === "fixed" && t.ref === a.ref)[n];
    if (!tok) throw new Refusal(`no {{${a.ref}}} number ${n} in ${rel}`);
    let s0 = tok.offset;
    while (s0 > 0 && /[ \t]/.test(text[s0 - 1])) s0--;
    let after = text.slice(0, s0) + text.slice(tok.offset + tok.length);
    if (prose(after) !== prose(text)) after = text.slice(0, tok.offset) + text.slice(tok.offset + tok.length);
    writeScaffold(abs, text, after);
    return { file: rel, removed: a.ref, occurrence: n };
  }
  if (command === "note.add") {
    if ((a.record === undefined) === (a.note === undefined)) throw new Usage("note add takes --record or --note, one of them");
    let rec;
    if (a.record !== undefined) {
      try { rec = typeof a.record === "string" ? JSON.parse(a.record) : a.record; } catch (e) { throw new Usage(`--record is not JSON: ${e.message}`); }
    } else {
      rec = makeRecord({ surface: "cli", x: 0, y: 0, viewport: { w: 1, h: 1 }, note: a.note });
    }
    const problems = validateRecord(rec);
    if (problems.length) { const e = new Refusal(`the note is not a valid record: ${problems.join("; ")}`); e.result = { problems }; throw e; }
    const by = { class: ctx.actor.class, id: ctx.actor.id };
    appendFileSync(join(dir, NOTES_FILE), JSON.stringify({ ...rec, by }) + "\n");
    return { file: NOTES_FILE, id: rec.id };
  }
  if (command === "note.list") {
    const f = join(dir, NOTES_FILE);
    const notes = existsSync(f) ? readFileSync(f, "utf8").split("\n").filter(Boolean).map((l) => { try { return JSON.parse(l); } catch { return null; } }).filter(Boolean) : [];
    return { notes: a.surface === undefined ? notes : notes.filter((n) => n.surface === a.surface) };
  }
  if (command === "paper.show") {
    const files = manuscriptFiles(dir);
    const sections = paper.document.parts.map((p) => ({ id: p.part_id, title: p.title, file: `${MANUSCRIPT}/${p.part_id}.md`, text: files[`${MANUSCRIPT}/${p.part_id}.md`] || "" }));
    const links = [...activeLinks(ledgerEntries(dir)).values()];
    return { paper, sections, links, table: tableHash(paper.permissions) };
  }
  if (command === "claim.list") {
    const clones = parseClones(a.clones);
    const out = [];
    for (const k of paper.kernels) {
      if (a.kernel !== undefined && k.name !== a.kernel) continue;
      if (!clones[k.name]) { out.push({ kernel: k.name, read: false, why: `no clone given for ${k.name}` }); continue; }
      const d = readKernel(clones[k.name], k);
      const claims = [...d.claims].map(([id, f]) => {
        const mark = markOf(f, d.standing.get(id));
        return { ref: `${k.name}:${id}`, id, mark, part: f.part ?? null, register: f.register ?? null, text: f.claim || "", url: claimUrl(k, id, d.lines.get(id)) };
      });
      const fixed = [...d.bank].map(([id, f]) => ({ ref: `${k.name}:${id}`, id, source: f.source || "unknown", claims: Array.isArray(f.claims) ? f.claims : [], text: f.text || "" }));
      out.push({ kernel: k.name, read: true, pin: k.pin, claims, fixed });
    }
    if (a.kernel !== undefined && out.length === 0) throw new Refusal(`no kernel named ${a.kernel} in this paper`);
    return { kernels: out };
  }
  if (command === "prose.write") {
    const { rel, abs } = sectionFile(dir, paper, a.section);
    if ((a.text === undefined) === (a.from === undefined)) throw new Usage("prose write takes --text or --from, one of them");
    const after = a.text !== undefined ? String(a.text) : readFileSync(resolve(a.from), "utf8");
    const before = readText(abs);
    const c = classify(before, after);
    if (c.scaffold_changed) {
      const e = new Refusal("the new text adds, removes or reorders claim or fixed-statement tokens; change links with link add or link remove, then write the prose");
      e.result = { before: tokens(before).map((t) => `${t.kind}:${t.ref}`), after: tokens(after).map((t) => `${t.kind}:${t.ref}`) };
      throw e;
    }
    mkdirSync(dirname(abs), { recursive: true });
    writeFileSync(abs, after);
    return { file: rel, ...c, hash_before: createHash("sha256").update(before).digest("hex"), hash_after: createHash("sha256").update(after).digest("hex") };
  }
  if (command === "compile") {
    const { profile, file, errors } = loadProfile(dir, a.export);
    if (errors.length) { const e = new Refusal(`export profile ${file} is not valid`); e.result = { file, errors }; throw e; }
    const clones = parseClones(a.clones);
    const files = manuscriptFiles(dir);
    const sections = paper.document.parts.map((p) => ({ id: p.part_id, title: p.title, text: files[`${MANUSCRIPT}/${p.part_id}.md`] || "" }));
    const names = new Set();
    for (const s of sections) for (const t of tokens(s.text)) names.add(t.ref.slice(0, t.ref.indexOf(":")));
    const kernels = {};
    for (const n of names) {
      const k = paper.kernels.find((x) => x.name === n);
      if (!k) continue;
      if (!clones[n]) throw new Refusal(`the manuscript references ${n}; pass --clones ${n}=<path to a clone of ${k.repo}>`);
      kernels[n] = readKernel(clones[n], k);
    }
    let identities = new Map();
    if (typeof profile.identities === "string") {
      const f = join(dir, profile.identities);
      if (existsSync(f)) {
        let m;
        try { m = JSON.parse(readFileSync(f, "utf8")); } catch (e) { throw new Refusal(`${profile.identities} is not JSON: ${e.message}`); }
        if (!m || typeof m !== "object" || Array.isArray(m) || Object.values(m).some((v) => typeof v !== "string" || !/^[0-9a-f]{64}$/.test(v))) throw new Refusal(`${profile.identities} must map kernel:id to a 64-hex claim identity`);
        identities = new Map(Object.entries(m));
      }
    }
    const r = compile({ paper, sections, kernels, profile, identities });
    if (a.out !== undefined) writeFileSync(resolve(a.out), r.output);
    if (a.preview !== undefined) {
      if (!r.preview) throw new Refusal(`profile ${profile.name} has no email section, so there is no email to preview`);
      writeFileSync(resolve(a.preview), r.preview);
    }
    return { export: profile.name, profile: file, format: profile.format, claims: r.claims, fixed: r.fixed, unresolved: r.unresolved, undrawn: r.undrawn, link_fallback: r.link_fallback, ...(r.email ? { email: r.email } : {}), ...(a.preview !== undefined ? { preview_written_to: resolve(a.preview) } : {}), ...(a.out !== undefined ? { written_to: resolve(a.out) } : { output: r.output }) };
  }
  if (command === "paper.init") {
    if (existsSync(join(dir, PAPER_FILE))) throw new Refusal(`${PAPER_FILE} already exists in ${dir}`);
    const p = newPaper({ id: a.id, title: a.title });
    mkdirSync(dir, { recursive: true });
    writePaper(dir, p);
    return { paper: p.paper, file: join(dir, PAPER_FILE), permissions: "empty: no preset" };
  }
  if (command === "link.add") {
    const { rel, abs } = sectionFile(dir, paper, a.section);
    const text = readText(abs);
    const paras = paragraphs(text);
    if ((a.paragraph === undefined) === (a.at === undefined)) throw new Usage("link add takes --paragraph or --at, one of them");
    if (!/^[a-z][a-z0-9-]{0,31}:[A-Za-z0-9_.:-]+$/.test(String(a.claim))) throw new Usage("--claim must be a reference kernel:id, as race:QN6");
    let pi, end;
    if (a.at !== undefined) {
      let at = indexArg(a.at, "at", undefined);
      if (at > text.length) throw new Refusal(`--at ${at} is past the end of ${rel} (${text.length} characters)`);
      // never inside a token, and never where a token would change prose (inside a word, before a
      // closing mark): move forward to the first point where inserting it leaves prose as it was
      for (const t of tokens(text)) if (at > t.offset && at < t.offset + t.length) at = t.offset + t.length;
      const para = paras.find((p) => at >= p.start && at <= p.end);
      if (!para) throw new Refusal(`--at ${at} is between paragraphs in ${rel}; place the cursor in a paragraph`);
      pi = para.index;
      const base = prose(text);
      const fits = (x) => { let e = x; while (e > para.start && /[ \t]/.test(text[e - 1])) e--; return prose(text.slice(0, e) + ` [@${a.claim}]` + text.slice(e)) === base ? e : -1; };
      end = -1;
      for (let x = at; x <= para.end && end < 0; x++) end = fits(x);
      if (end < 0) throw new Refusal(`no place at or after --at ${at} in paragraph ${pi} takes a token without changing prose`);
    } else {
      pi = indexArg(a.paragraph, "paragraph", undefined);
      if (pi >= paras.length) throw new Refusal(`${rel} has ${paras.length} paragraph(s); --paragraph ${pi} is past the end`);
      const para = paras[pi];
      end = /[.!?]$/.test(para.text) ? para.end - 1 : para.end;
    }
    const version = versionOf(paper, parseClones(a.clones), a.claim);
    const para = paras[pi];
    const after = text.slice(0, end) + ` [@${a.claim}]` + text.slice(end);
    const all = tokens(after).filter((t) => t.kind === "claim" && t.ref === a.claim);
    const n = all.findIndex((t) => t.offset === end + 1);
    writeScaffold(abs, text, after);
    const entry = { op: "add", span: { file: rel, occurrence: n, paragraph: pi, hash: proseHash(para.text) }, claim: { ref: a.claim, version } };
    appendLedger(dir, ctx, [...renumber(rel, a.claim, n, +1, all.length - 1), entry]);
    return { link: entry, version_recorded: version !== null };
  }
  if (command === "link.confirm") return confirmEntry(dir, paper, a, ctx, "confirm");
  if (command === "link.remove") return removeLink(dir, paper, a, ctx);
  if (command === "flag.clear") {
    if (a.keep === "yes") return confirmEntry(dir, paper, a, ctx, "confirm");
    if (a.keep === "no") return removeLink(dir, paper, a, ctx);
    throw new Usage("--keep must be yes or no");
  }
  if (command === "flag.list") {
    const clones = parseClones(a.clones);
    const versions = {};
    for (const k of paper.kernels) if (clones[k.name]) {
      const v = claimVersions(clones[k.name], k);
      if (!v) throw new Refusal(`cannot read ${k.entry} at ${k.pin} in ${clones[k.name]}`);
      versions[k.name] = v;
    }
    return computeFlags({ paper, files: manuscriptFiles(dir), entries: ledgerEntries(dir), versions });
  }
  if (command === "permissions.set") {
    const next = JSON.parse(JSON.stringify(paper));
    const before = tableHash(paper.permissions);
    const changes = [];
    const setCell = (fn, who, cell) => {
      if (!FUNCTIONS.includes(fn)) throw new Refusal(`unknown function ${fn}`);
      if (!ACTORS.includes(who)) throw new Refusal(`unknown actor class ${who}`);
      if (cell !== "unset" && !CELLS.includes(cell)) throw new Refusal(`cell must be ${CELLS.join(", ")} or unset`);
      const row = next.permissions.cells[fn] || {};
      const from = row[who] || "unset";
      if (cell === "unset") delete row[who]; else row[who] = cell;
      if (Object.keys(row).length) next.permissions.cells[fn] = row; else delete next.permissions.cells[fn];
      if (from !== cell) changes.push({ function: fn, actor_class: who, from, to: cell });
    };
    if (a.preset !== undefined) {
      if (a.function !== undefined || a.for !== undefined || a.cell !== undefined) throw new Usage("give --preset alone, or --function, --for and --cell");
      let preset;
      try { preset = parse(readFileSync(resolve(a.preset), "utf8")); } catch (e) { throw new Refusal(`preset: ${e.message}`); }
      const cells = preset.cells || preset;
      for (const [fn, row] of Object.entries(cells)) for (const [who, cell] of Object.entries(row || {})) setCell(fn, who, cell);
    } else {
      for (const r of ["function", "for", "cell"]) if (a[r] === undefined) throw new Usage(`--${r} is required without --preset`);
      setCell(a.function, a.for, a.cell);
    }
    writePaper(dir, next);
    const afterHash = tableHash(next.permissions);
    if (changes.length) journal(dir, ctx, { changes, table_before: before, table_after: afterHash, ...(a.preset !== undefined ? { preset: resolve(a.preset) } : {}) });
    return { changes, table: afterHash };
  }
  if (command === "prose.classify") {
    for (const f of [a.old, a.new]) if (!existsSync(resolve(f))) throw new Refusal(`no file ${f}`);
    return classify(readFileSync(resolve(a.old), "utf8"), readFileSync(resolve(a.new), "utf8"));
  }
  if (command === "paper.check") {
    let clones = a.clones;
    if (typeof clones === "string") {
      clones = clones.trim().startsWith("{") ? JSON.parse(clones)
        : Object.fromEntries(clones.split(",").filter(Boolean).map((s) => { const i = s.indexOf("="); if (i < 1) throw new Usage(`--clones entry ${s} is not name=path`); return [s.slice(0, i).trim(), s.slice(i + 1).trim()]; }));
    }
    const abs = Object.fromEntries(Object.entries(clones).map(([k, v]) => [k, resolve(v)]));
    const r = resolveRefs(paper, abs);
    if (r.unresolved.length || r.skipped.length) {
      const e = new Refusal(`${r.unresolved.length} unresolved and ${r.skipped.length} unchecked reference(s)`);
      e.result = r;
      throw e;
    }
    return r;
  }
  if (command === "kernel.add") {
    const next = addKernel(paper, a);
    const k = next.kernels[next.kernels.length - 1];
    let verified = "not checked: pass --clone <path> to check the pin";
    if (a.clone !== undefined) {
      verified = verifyPin(resolve(a.clone), k.pin, k.entry);
      if (!verified) throw new Refusal(`${k.entry} does not exist at ${k.pin} in ${a.clone}`);
    }
    writePaper(dir, next);
    return { kernel: k, pin_verified: verified };
  }
  if (command === "pack.make") {
    let members = a.members;
    if (typeof members === "string") members = members.trim().startsWith("[") ? JSON.parse(members) : members.split(",").map((s) => s.trim()).filter(Boolean);
    const next = makePack(paper, { id: a.id, members, join: a.join, host: a.host, schema: a.schema });
    const pack = next.packs[next.packs.length - 1];
    const kernels = next.kernels.filter((k) => pack.members.includes(k.name));
    writePaper(dir, next);
    if (a.out !== undefined) writeFileSync(resolve(a.out), emit({ kernel_pack: { ...pack, kernels } }));
    return { pack, kernels, ...(a.out !== undefined ? { written_to: resolve(a.out) } : {}) };
  }
  const scaffold = { "section.add": addSection, "section.move": moveSection, "claim.select": selectClaim, "claim.order": orderClaim, "claim.role": setRole };
  if (scaffold[command]) {
    const next = scaffold[command](paper, a);
    writePaper(dir, next);
    return { parts: next.document.parts.map((p) => ({ part_id: p.part_id, title: p.title, units: p.units })) };
  }
  throw new Usage(`unknown command ${command}`);
}

export function main(argv, env = process.env) {
  const { pos, flags } = parseArgs(argv);
  if (pos[0] === "commands" || pos.length === 0 || flags.help) {
    print({ ok: true, command: "commands", result: COMMANDS });
    return 0;
  }
  const command = pos[1] === undefined && pos[0] === "compile" ? "compile" : `${pos[0]}.${pos[1] || ""}`;
  const dir = resolve(typeof flags.paper === "string" ? flags.paper : ".");
  let args = { ...flags };
  try {
    if (flags.json !== undefined) args = { ...args, ...JSON.parse(flags.json) };
    if (flags.stdin) args = { ...args, ...JSON.parse(readFileSync(0, "utf8")) };
  } catch (e) {
    print({ ok: false, command, error: `bad JSON input: ${e.message}` });
    return 2;
  }
  for (const k of ["paper", "json", "stdin", "help"]) delete args[k];
  const actor = { class: args.actor || env.TRELLISING_ACTOR, id: args["actor-id"] || args.actor || env.TRELLISING_ACTOR };
  const reason = args.reason;
  for (const k of ["actor", "actor-id", "reason"]) delete args[k];

  const spec = COMMANDS[command];
  const hasPaper = existsSync(join(dir, PAPER_FILE));
  const log = (outcome, extra) => {
    if (!existsSync(join(dir, PAPER_FILE))) return;
    let hash = null;
    try { hash = tableHash(parse(readFileSync(join(dir, PAPER_FILE), "utf8")).permissions); } catch { /* an unreadable paper logs a null hash */ }
    // a section's text is logged as its hash and length, so the log stays a record of acts, not a copy of the prose
    const logged = typeof args.text === "string" ? { ...args, text: { sha256: createHash("sha256").update(args.text).digest("hex"), length: args.text.length } } : args;
    appendFileSync(join(dir, LOG_FILE), JSON.stringify({ at: new Date().toISOString(), command, actor, reason: reason ?? null, args: logged, table: hash, outcome, ...extra }) + "\n");
  };
  try {
    if (!spec) throw new Usage(`unknown command ${command}; run "commands" for the list`);
    if (!actor.class) throw new Usage("--actor is required (author, collaborator or model), or set TRELLISING_ACTOR");
    for (const r of spec.required) if (args[r] === undefined || args[r] === true) throw new Usage(`--${r} is required: ${spec.args[r]}`);
    for (const k of Object.keys(args)) if (!(k in spec.args)) throw new Usage(`${command} takes no --${k}`);
    const paper = command === "paper.init" ? null : readPaper(dir);
    const d = decide(paper ? paper.permissions : { cells: {} }, command, actor.class);
    if (!d.allowed) throw new Refusal(`denied: ${actor.class} may not run ${command} in this paper (${d.rule})`);
    if (d.needs_reason && (typeof reason !== "string" || reason.trim() === "")) throw new Refusal(`${command} needs --reason for ${actor.class} in this paper`);
    const result = run(command, args, dir, paper, { actor, reason, table: paper ? tableHash(paper.permissions) : null });
    log("done", { permission: d });
    print({ ok: true, command, actor, permission: d, result });
    return 0;
  } catch (e) {
    const code = e instanceof Usage ? 2 : 1;
    if (hasPaper) log(code === 2 ? "usage" : "refused", { error: e.message });
    print({ ok: false, command, actor, error: e.message, ...(e.result ? { result: e.result } : {}) });
    return code;
  }
}

if (process.argv[1] && resolve(process.argv[1]) === resolve(new URL(import.meta.url).pathname)) {
  process.exitCode = main(process.argv.slice(2));
}
