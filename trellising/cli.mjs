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
import { readFileSync, writeFileSync, existsSync, mkdirSync, appendFileSync } from "node:fs";
import { execFileSync } from "node:child_process";
import { join, resolve } from "node:path";
import { emit, parse } from "./lib/yaml-subset.mjs";
import { decide, tableHash } from "./lib/permissions.mjs";
import { resolveRefs } from "./lib/kernel-read.mjs";
import { newPaper, addKernel, makePack, validate, JOINS, SHAPES, addSection, moveSection, selectClaim, orderClaim, setRole } from "./lib/paper.mjs";

const PAPER_FILE = "paper.yaml";
const LOG_FILE = "trellising.log.ndjson";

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

function run(command, a, dir, paper) {
  if (command === "paper.init") {
    if (existsSync(join(dir, PAPER_FILE))) throw new Refusal(`${PAPER_FILE} already exists in ${dir}`);
    const p = newPaper({ id: a.id, title: a.title });
    mkdirSync(dir, { recursive: true });
    writePaper(dir, p);
    return { paper: p.paper, file: join(dir, PAPER_FILE), permissions: "empty: no preset" };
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
  const command = `${pos[0]}.${pos[1] || ""}`;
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
    appendFileSync(join(dir, LOG_FILE), JSON.stringify({ at: new Date().toISOString(), command, actor, reason: reason ?? null, args, table: hash, outcome, ...extra }) + "\n");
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
    const result = run(command, args, dir, paper);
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
