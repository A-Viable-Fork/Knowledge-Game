#!/usr/bin/env node
// Role: the Trellising command line, the one command set that people and agents both drive. Every
//   command reads flags or a JSON object, checks the paper's permission table for the acting actor,
//   writes paper.yaml, appends one line to the paper's log, and prints one JSON object. The commands
//   themselves are the core (core/commands.mjs); this file parses the shell's argv and runs them over
//   the desktop io (node/io.mjs).
// Contract: `node trellising/cli.mjs <area> <verb> [--flag value ...] [--json '{...}'] [--stdin]`.
//   Common flags: --paper <dir> (default: the current directory), --actor author|collaborator|model
//   (or TRELLISING_ACTOR), --actor-id <name>, --reason <text>. `commands` lists every command and its
//   arguments as JSON. Exit 0: done; 1: refused (permission, or a rule the paper must keep); 2: usage.
// Invariant: one output object per run, on stdout, always JSON. Nothing touches the network. A
//   refused command writes no paper file; it is still logged when the paper exists.
"use strict";
import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import { COMMANDS, execute } from "./core/commands.mjs";
import { nodeIo } from "./node/io.mjs";

export { COMMANDS };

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
  const { code, out } = execute(nodeIo(dir), command, args, { actor, reason });
  print(out);
  return code;
}

if (process.argv[1] && resolve(process.argv[1]) === resolve(new URL(import.meta.url).pathname)) {
  process.exitCode = main(process.argv.slice(2));
}
