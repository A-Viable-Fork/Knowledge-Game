// Role: the Trellising command core: the command table and every command, over an io object, so the
//   same code runs behind the command line and desk on a desktop and inside the phone app.
// Contract: COMMANDS (the table); execute(io, command, args, {actor, reason}) returns {code, out}, where
//   code is 0 done, 1 refused, 2 usage and out is the one JSON object the command prints. io supplies
//   paper (read, write, append, list, where: files inside the paper), host (read, write, where: files
//   outside it, as --from, --preset and --out name), kernels(clonesArg) (kernel name -> read(pin, path)),
//   verifyPin(clone, pin, entry), builtinExports() (name -> {file, read}) and now().
// Invariant: no import of a platform module; every byte the core reads or writes passes through io, and
//   every command passes the paper's permission table before it touches a file. A refused command
//   writes no paper file; it is still logged when the paper exists.
"use strict";
import { emit, parse } from "../lib/yaml-subset.mjs";
import { decide, tableHash, FUNCTIONS, ACTORS, CELLS } from "../lib/permissions.mjs";
import { paragraphs, prose, proseHash, occurrence, classify, tokens } from "../lib/manuscript.mjs";
import { readLedger, activeLinks, computeFlags } from "../lib/ledger.mjs";
import { resolveRefs, claimVersions, blocksFromList, topLevelBlocks, DEFAULT_BANK } from "../lib/kernel-read.mjs";
import { compile, checkProfile, scalarFields, markOf, claimUrl } from "../lib/compile.mjs";
import { newPaper, addKernel, makePack, validate, JOINS, SHAPES, addSection, moveSection, selectClaim, orderClaim, setRole } from "../lib/paper.mjs";
import { sha256 } from "../lib/hash.mjs";
import { makeRecord, validateRecord } from "../../api/ui-notes.js";

export const PAPER_FILE = "paper.yaml";
export const LOG_FILE = "trellising.log.ndjson";
export const NOTES_FILE = "ui-notes.ndjson";

// The command table. ids match the permission table's function names; every surface calls these same commands.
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

export class Refusal extends Error {}
export class Usage extends Error {}

function readPaper(io) {
  const raw = io.paper.read(PAPER_FILE);
  if (raw === null) throw new Refusal(`no ${PAPER_FILE} in ${io.paper.where(".")}; run paper init first`);
  let p;
  try { p = parse(raw); } catch (e) { throw new Refusal(`${PAPER_FILE}: ${e.message}`); }
  const errs = validate(p);
  if (errs.length) throw new Refusal(`${PAPER_FILE} is not well formed: ${errs.join("; ")}`);
  return p;
}

function writePaper(io, p) {
  const errs = validate(p);
  if (errs.length) throw new Error(`internal: refusing to write an invalid paper: ${errs.join("; ")}`);
  io.paper.write(PAPER_FILE, emit(p));
}

const MANUSCRIPT = "manuscript";
const LEDGER_FILE = "links.ndjson";
const JOURNAL_FILE = "permissions.journal.ndjson";

const indexArg = (v, name, dflt) => {
  if (v === undefined) return dflt;
  if (!/^[0-9]+$/.test(String(v))) throw new Usage(`--${name} must be a whole number from 0`);
  return Number(v);
};
function sectionFile(io, paper, section) {
  if (!paper.document.parts.some((p) => p.part_id === section)) throw new Refusal(`no section ${section}; add it with section add`);
  const rel = `${MANUSCRIPT}/${section}.md`;
  return { rel, abs: rel };
}
const readText = (io, rel) => io.paper.read(rel) ?? "";
const ledgerEntries = (io) => readLedger(readText(io, LEDGER_FILE));
function versionOf(paper, clones, ref) {
  const name = ref.slice(0, ref.indexOf(":"));
  const k = paper.kernels.find((x) => x.name === name);
  if (!k) throw new Refusal(`no kernel named ${name} in this paper`);
  if (!clones[name]) return null;
  const v = claimVersions(clones[name], k);
  if (!v) throw new Refusal(`cannot read ${k.entry} at ${k.pin} for ${name}`);
  if (!v.has(ref.slice(name.length + 1))) throw new Refusal(`${ref} is not in ${name} at ${k.pin.slice(0, 7)}`);
  return v.get(ref.slice(name.length + 1));
}
// writes a section's new text, refusing if the change touched prose: links are scaffold only
function writeScaffold(io, rel, before, after) {
  if (prose(before) !== prose(after)) throw new Error("internal: a link command changed prose");
  io.paper.write(rel, after);
}
function appendLedger(io, ctx, entries) {
  for (const e of entries) io.paper.append(LEDGER_FILE, JSON.stringify({ at: io.now(), actor: ctx.actor, ...e, table: ctx.table, reason: ctx.reason ?? null }) + "\n");
}
// after a token for ref is inserted (+1) or removed (-1) at occurrence n, renumber the later ones
function renumber(file, ref, n, delta, total) {
  const moves = [];
  if (delta > 0) for (let k = total - 1; k >= n; k--) moves.push({ op: "move", from_occurrence: k, span: { file, occurrence: k + 1 }, claim: { ref } });
  else for (let k = n + 1; k < total; k++) moves.push({ op: "move", from_occurrence: k, span: { file, occurrence: k - 1 }, claim: { ref } });
  return moves;
}
function confirmEntry(io, paper, a, ctx, op) {
  const { rel } = sectionFile(io, paper, a.section);
  const text = readText(io, rel);
  const n = indexArg(a.occurrence, "occurrence", 0);
  const tok = occurrence(text, a.claim, n);
  if (!tok) throw new Refusal(`no token [@${a.claim}] number ${n} in ${rel}`);
  const clones = io.kernels(a.clones);
  const prev = activeLinks(ledgerEntries(io)).get(`${rel}#${a.claim}#${n}`);
  const version = clones[a.claim.slice(0, a.claim.indexOf(":"))] ? versionOf(paper, clones, a.claim) : (prev ? prev.claim.version : null);
  const para = paragraphs(text)[tok.paragraph];
  const entry = { op, span: { file: rel, occurrence: n, paragraph: tok.paragraph, hash: proseHash(para.text) }, claim: { ref: a.claim, version } };
  appendLedger(io, ctx, [entry]);
  return { link: entry };
}
function removeLink(io, paper, a, ctx) {
  const { rel } = sectionFile(io, paper, a.section);
  const text = readText(io, rel);
  const n = indexArg(a.occurrence, "occurrence", 0);
  const tok = occurrence(text, a.claim, n);
  if (!tok) throw new Refusal(`no token [@${a.claim}] number ${n} in ${rel}`);
  const total = tokens(text).filter((t) => t.kind === "claim" && t.ref === a.claim).length;
  let start = tok.offset;
  if (start > 0 && text[start - 1] === " ") start--;
  const after = text.slice(0, start) + text.slice(tok.offset + tok.length);
  writeScaffold(io, rel, text, after);
  appendLedger(io, ctx, [{ op: "remove", span: { file: rel, occurrence: n, paragraph: tok.paragraph }, claim: { ref: a.claim } }, ...renumber(rel, a.claim, n, -1, total)]);
  return { removed: { file: rel, ref: a.claim, occurrence: n } };
}
function manuscriptFiles(io) {
  return Object.fromEntries(io.paper.list(MANUSCRIPT).filter((f) => f.endsWith(".md")).sort().map((f) => [`${MANUSCRIPT}/${f}`, readText(io, `${MANUSCRIPT}/${f}`)]));
}
function journal(io, ctx, change) {
  const lines = readText(io, JOURNAL_FILE).split("\n").filter(Boolean);
  const prev = lines.length ? sha256(lines[lines.length - 1]) : null;
  io.paper.append(JOURNAL_FILE, JSON.stringify({ at: io.now(), actor: ctx.actor, reason: ctx.reason ?? null, ...change, prev }) + "\n");
}

// the built-in profiles first, then the paper's own exports/<name>.json, which win on a shared name
function exportFiles(io) {
  const out = {};
  for (const [name, x] of Object.entries(io.builtinExports())) out[name] = { where: "built-in", file: x.file, read: x.read };
  for (const f of io.paper.list("exports").filter((x) => x.endsWith(".json")).sort()) out[f.slice(0, -5)] = { where: "paper", file: io.paper.where(`exports/${f}`), read: () => io.paper.read(`exports/${f}`) };
  return out;
}
function loadProfile(io, name) {
  const known = exportFiles(io);
  const file = known[name] ? known[name].file : io.host.where(String(name));
  const raw = known[name] ? known[name].read() : io.host.read(String(name));
  if (raw === null) throw new Refusal(`no export profile ${name}; built-in and paper profiles: ${Object.keys(known).join(", ")}`);
  let p;
  try { p = JSON.parse(raw); } catch (e) { throw new Refusal(`${file} is not JSON: ${e.message}`); }
  return { profile: p, file, errors: checkProfile(p) };
}
// a kernel's claims, standing, bank and claim line numbers, read at its pin
function readKernel(read, k) {
  const claimsText = read(k.pin, k.entry);
  if (claimsText === null) throw new Refusal(`cannot read ${k.entry} at ${k.pin} for ${k.name}`);
  const claims = new Map([...blocksFromList(claimsText, "claims")].map(([id, b]) => [id, scalarFields(b)]));
  const lines = new Map();
  claimsText.split(/\r?\n/).forEach((l, i) => { const m = l.match(/^ {0,4}- (?:\{\s*)?id:\s*["']?([A-Za-z0-9_.:-]+)/); if (m && !lines.has(m[1])) lines.set(m[1], i + 1); });
  const dir = k.entry.includes("/") ? k.entry.slice(0, k.entry.lastIndexOf("/") + 1) : "";
  const st = read(k.pin, `${dir}standing.yaml`);
  const standing = new Map(st === null ? [] : [...topLevelBlocks(st)].map(([id, b]) => [id, { standing: ((b.match(/^\s+standing:\s*['"]?([A-Za-z-]+)/m) || [])[1]) || null }]));
  const bt = read(k.pin, k.bank || DEFAULT_BANK);
  const bank = new Map(bt === null ? [] : [...blocksFromList(bt, "entries")].map(([id, b]) => [id, scalarFields(b)]));
  return { claims, standing, bank, lines };
}

function run(io, command, a, paper, ctx) {
  if (command === "export.list") {
    return Object.entries(exportFiles(io)).map(([name, x]) => {
      let about = null, errors;
      try { const p = JSON.parse(x.read()); about = p.about || null; errors = checkProfile(p); } catch (e) { errors = [e.message]; }
      return { name, where: x.where, file: x.file, about, ok: errors.length === 0, errors };
    });
  }
  if (command === "export.check") {
    const { file, errors } = loadProfile(io, a.export);
    if (errors.length) { const e = new Refusal(`${file}: ${errors.length} problem(s)`); e.result = { file, errors }; throw e; }
    return { file, ok: true };
  }
  if (command === "fixed.place") {
    const { rel } = sectionFile(io, paper, a.section);
    const text = readText(io, rel);
    if (!/^[a-z][a-z0-9-]{0,31}:[A-Za-z0-9_.:-]+$/.test(String(a.ref))) throw new Usage("--ref must be a bank entry kernel:id, as race:PB-001");
    const name = a.ref.slice(0, a.ref.indexOf(":"));
    const k = paper.kernels.find((x) => x.name === name);
    if (!k) throw new Refusal(`no kernel named ${name} in this paper`);
    const clones = io.kernels(a.clones);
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
    writeScaffold(io, rel, text, after);
    return { file: rel, ref: a.ref, verified: Boolean(clones[name]) };
  }
  if (command === "fixed.remove") {
    const { rel } = sectionFile(io, paper, a.section);
    const text = readText(io, rel);
    const n = indexArg(a.occurrence, "occurrence", 0);
    const tok = tokens(text).filter((t) => t.kind === "fixed" && t.ref === a.ref)[n];
    if (!tok) throw new Refusal(`no {{${a.ref}}} number ${n} in ${rel}`);
    let s0 = tok.offset;
    while (s0 > 0 && /[ \t]/.test(text[s0 - 1])) s0--;
    let after = text.slice(0, s0) + text.slice(tok.offset + tok.length);
    if (prose(after) !== prose(text)) after = text.slice(0, tok.offset) + text.slice(tok.offset + tok.length);
    writeScaffold(io, rel, text, after);
    return { file: rel, removed: a.ref, occurrence: n };
  }
  if (command === "note.add") {
    if ((a.record === undefined) === (a.note === undefined)) throw new Usage("note add takes --record or --note, one of them");
    let rec;
    if (a.record !== undefined) {
      try { rec = typeof a.record === "string" ? JSON.parse(a.record) : a.record; } catch (e) { throw new Usage(`--record is not JSON: ${e.message}`); }
    } else {
      rec = makeRecord({ surface: "cli", x: 0, y: 0, viewport: { w: 1, h: 1 }, note: a.note, now: new Date(io.now()) });
    }
    const problems = validateRecord(rec);
    if (problems.length) { const e = new Refusal(`the note is not a valid record: ${problems.join("; ")}`); e.result = { problems }; throw e; }
    const by = { class: ctx.actor.class, id: ctx.actor.id };
    io.paper.append(NOTES_FILE, JSON.stringify({ ...rec, by }) + "\n");
    return { file: NOTES_FILE, id: rec.id };
  }
  if (command === "note.list") {
    const notes = readText(io, NOTES_FILE).split("\n").filter(Boolean).map((l) => { try { return JSON.parse(l); } catch { return null; } }).filter(Boolean);
    return { notes: a.surface === undefined ? notes : notes.filter((n) => n.surface === a.surface) };
  }
  if (command === "paper.show") {
    const files = manuscriptFiles(io);
    const sections = paper.document.parts.map((p) => ({ id: p.part_id, title: p.title, file: `${MANUSCRIPT}/${p.part_id}.md`, text: files[`${MANUSCRIPT}/${p.part_id}.md`] || "" }));
    const links = [...activeLinks(ledgerEntries(io)).values()];
    return { paper, sections, links, table: tableHash(paper.permissions) };
  }
  if (command === "claim.list") {
    const clones = io.kernels(a.clones);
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
    const { rel } = sectionFile(io, paper, a.section);
    if ((a.text === undefined) === (a.from === undefined)) throw new Usage("prose write takes --text or --from, one of them");
    const after = a.text !== undefined ? String(a.text) : io.host.read(String(a.from));
    if (after === null) throw new Refusal(`no file ${a.from}`);
    const before = readText(io, rel);
    const c = classify(before, after);
    if (c.scaffold_changed) {
      const e = new Refusal("the new text adds, removes or reorders claim or fixed-statement tokens; change links with link add or link remove, then write the prose");
      e.result = { before: tokens(before).map((t) => `${t.kind}:${t.ref}`), after: tokens(after).map((t) => `${t.kind}:${t.ref}`) };
      throw e;
    }
    io.paper.write(rel, after);
    return { file: rel, ...c, hash_before: sha256(before), hash_after: sha256(after) };
  }
  if (command === "compile") {
    const { profile, file, errors } = loadProfile(io, a.export);
    if (errors.length) { const e = new Refusal(`export profile ${file} is not valid`); e.result = { file, errors }; throw e; }
    const clones = io.kernels(a.clones);
    const files = manuscriptFiles(io);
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
      const raw = io.paper.read(profile.identities);
      if (raw !== null) {
        let m;
        try { m = JSON.parse(raw); } catch (e) { throw new Refusal(`${profile.identities} is not JSON: ${e.message}`); }
        if (!m || typeof m !== "object" || Array.isArray(m) || Object.values(m).some((v) => typeof v !== "string" || !/^[0-9a-f]{64}$/.test(v))) throw new Refusal(`${profile.identities} must map kernel:id to a 64-hex claim identity`);
        identities = new Map(Object.entries(m));
      }
    }
    const r = compile({ paper, sections, kernels, profile, identities });
    if (a.preview !== undefined && !r.preview) throw new Refusal(`profile ${profile.name} has no email section, so there is no email to preview`);
    if (a.out !== undefined) io.host.write(String(a.out), r.output);
    if (a.preview !== undefined) io.host.write(String(a.preview), r.preview);
    return { export: profile.name, profile: file, format: profile.format, claims: r.claims, fixed: r.fixed, unresolved: r.unresolved, undrawn: r.undrawn, link_fallback: r.link_fallback, ...(r.email ? { email: r.email } : {}), ...(a.preview !== undefined ? { preview_written_to: io.host.where(String(a.preview)) } : {}), ...(a.out !== undefined ? { written_to: io.host.where(String(a.out)) } : { output: r.output }) };
  }
  if (command === "paper.init") {
    if (io.paper.read(PAPER_FILE) !== null) throw new Refusal(`${PAPER_FILE} already exists in ${io.paper.where(".")}`);
    const p = newPaper({ id: a.id, title: a.title });
    writePaper(io, p);
    return { paper: p.paper, file: io.paper.where(PAPER_FILE), permissions: "empty: no preset" };
  }
  if (command === "link.add") {
    const { rel } = sectionFile(io, paper, a.section);
    const text = readText(io, rel);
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
    const version = versionOf(paper, io.kernels(a.clones), a.claim);
    const para = paras[pi];
    const after = text.slice(0, end) + ` [@${a.claim}]` + text.slice(end);
    const all = tokens(after).filter((t) => t.kind === "claim" && t.ref === a.claim);
    const n = all.findIndex((t) => t.offset === end + 1);
    writeScaffold(io, rel, text, after);
    const entry = { op: "add", span: { file: rel, occurrence: n, paragraph: pi, hash: proseHash(para.text) }, claim: { ref: a.claim, version } };
    appendLedger(io, ctx, [...renumber(rel, a.claim, n, +1, all.length - 1), entry]);
    return { link: entry, version_recorded: version !== null };
  }
  if (command === "link.confirm") return confirmEntry(io, paper, a, ctx, "confirm");
  if (command === "link.remove") return removeLink(io, paper, a, ctx);
  if (command === "flag.clear") {
    if (a.keep === "yes") return confirmEntry(io, paper, a, ctx, "confirm");
    if (a.keep === "no") return removeLink(io, paper, a, ctx);
    throw new Usage("--keep must be yes or no");
  }
  if (command === "flag.list") {
    const clones = io.kernels(a.clones);
    const versions = {};
    for (const k of paper.kernels) if (clones[k.name]) {
      const v = claimVersions(clones[k.name], k);
      if (!v) throw new Refusal(`cannot read ${k.entry} at ${k.pin} for ${k.name}`);
      versions[k.name] = v;
    }
    return computeFlags({ paper, files: manuscriptFiles(io), entries: ledgerEntries(io), versions });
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
      try { const raw = io.host.read(String(a.preset)); if (raw === null) throw new Error(`no file ${a.preset}`); preset = parse(raw); } catch (e) { throw new Refusal(`preset: ${e.message}`); }
      const cells = preset.cells || preset;
      for (const [fn, row] of Object.entries(cells)) for (const [who, cell] of Object.entries(row || {})) setCell(fn, who, cell);
    } else {
      for (const r of ["function", "for", "cell"]) if (a[r] === undefined) throw new Usage(`--${r} is required without --preset`);
      setCell(a.function, a.for, a.cell);
    }
    writePaper(io, next);
    const afterHash = tableHash(next.permissions);
    if (changes.length) journal(io, ctx, { changes, table_before: before, table_after: afterHash, ...(a.preset !== undefined ? { preset: io.host.where(String(a.preset)) } : {}) });
    return { changes, table: afterHash };
  }
  if (command === "prose.classify") {
    const [before, after] = [a.old, a.new].map((f) => io.host.read(String(f)));
    for (const [f, t] of [[a.old, before], [a.new, after]]) if (t === null) throw new Refusal(`no file ${f}`);
    return classify(before, after);
  }
  if (command === "paper.check") {
    const r = resolveRefs(paper, io.kernels(a.clones));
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
      verified = io.verifyPin(String(a.clone), k.pin, k.entry);
      if (!verified) throw new Refusal(`${k.entry} does not exist at ${k.pin} in ${a.clone}`);
    }
    writePaper(io, next);
    return { kernel: k, pin_verified: verified };
  }
  if (command === "pack.make") {
    let members = a.members;
    if (typeof members === "string") members = members.trim().startsWith("[") ? JSON.parse(members) : members.split(",").map((s) => s.trim()).filter(Boolean);
    const next = makePack(paper, { id: a.id, members, join: a.join, host: a.host, schema: a.schema });
    const pack = next.packs[next.packs.length - 1];
    const kernels = next.kernels.filter((k) => pack.members.includes(k.name));
    writePaper(io, next);
    if (a.out !== undefined) io.host.write(String(a.out), emit({ kernel_pack: { ...pack, kernels } }));
    return { pack, kernels, ...(a.out !== undefined ? { written_to: io.host.where(String(a.out)) } : {}) };
  }
  const scaffold = { "section.add": addSection, "section.move": moveSection, "claim.select": selectClaim, "claim.order": orderClaim, "claim.role": setRole };
  if (scaffold[command]) {
    const next = scaffold[command](paper, a);
    writePaper(io, next);
    return { parts: next.document.parts.map((p) => ({ part_id: p.part_id, title: p.title, units: p.units })) };
  }
  throw new Usage(`unknown command ${command}`);
}

// Runs one command for an actor and returns its exit code and output object, logging the act to the
// paper's log when the paper exists. args holds the command's own arguments only.
export function execute(io, command, args, { actor, reason } = {}) {
  const spec = COMMANDS[command];
  const hasPaper = io.paper.read(PAPER_FILE) !== null;
  const log = (outcome, extra) => {
    const raw = io.paper.read(PAPER_FILE);
    if (raw === null) return;
    let hash = null;
    try { hash = tableHash(parse(raw).permissions); } catch { /* an unreadable paper logs a null hash */ }
    // a section's text is logged as its hash and length, so the log stays a record of acts, not a copy of the prose
    const logged = typeof args.text === "string" ? { ...args, text: { sha256: sha256(args.text), length: args.text.length } } : args;
    io.paper.append(LOG_FILE, JSON.stringify({ at: io.now(), command, actor, reason: reason ?? null, args: logged, table: hash, outcome, ...extra }) + "\n");
  };
  try {
    if (!spec) throw new Usage(`unknown command ${command}; run "commands" for the list`);
    if (!actor || !actor.class) throw new Usage("--actor is required (author, collaborator or model), or set TRELLISING_ACTOR");
    for (const r of spec.required) if (args[r] === undefined || args[r] === true) throw new Usage(`--${r} is required: ${spec.args[r]}`);
    for (const k of Object.keys(args)) if (!(k in spec.args)) throw new Usage(`${command} takes no --${k}`);
    const paper = command === "paper.init" ? null : readPaper(io);
    const d = decide(paper ? paper.permissions : { cells: {} }, command, actor.class);
    if (!d.allowed) throw new Refusal(`denied: ${actor.class} may not run ${command} in this paper (${d.rule})`);
    if (d.needs_reason && (typeof reason !== "string" || reason.trim() === "")) throw new Refusal(`${command} needs --reason for ${actor.class} in this paper`);
    const result = run(io, command, args, paper, { actor, reason, table: paper ? tableHash(paper.permissions) : null });
    log("done", { permission: d });
    return { code: 0, out: { ok: true, command, actor, permission: d, result } };
  } catch (e) {
    const code = e instanceof Usage ? 2 : 1;
    if (hasPaper) log(code === 2 ? "usage" : "refused", { error: e.message });
    return { code, out: { ok: false, command, actor, error: e.message, ...(e.result ? { result: e.result } : {}) } };
  }
}
