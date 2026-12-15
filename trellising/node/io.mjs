// Role: the desktop io for the Trellising command core: a paper is a folder on disk, a kernel is a git
//   clone read at its pin, and files outside the paper are paths resolved from the working directory.
// Contract: nodeIo(dir) returns the io object core/commands.mjs takes (paper, host, kernels, verifyPin,
//   builtinExports, now). kernels(clonesArg) parses name=path,... or a JSON map into name -> read(pin, path).
// Invariant: reads kernels only through `git show` and `git cat-file` at a full pin, never a working
//   tree, and touches no network.
"use strict";
import { readFileSync, writeFileSync, existsSync, mkdirSync, appendFileSync, readdirSync } from "node:fs";
import { execFileSync } from "node:child_process";
import { join, resolve, dirname } from "node:path";
import { fileURLToPath } from "node:url";
import { Usage } from "../core/commands.mjs";

const BUILTIN_EXPORTS = join(dirname(fileURLToPath(import.meta.url)), "..", "exports");

export function readAtPin(clonePath, pin, path) {
  try {
    return execFileSync("git", ["-C", clonePath, "show", `${pin}:${path}`], { encoding: "utf8", stdio: ["ignore", "pipe", "ignore"], maxBuffer: 64 * 1024 * 1024 });
  } catch { return null; }
}

export function parseClones(c) {
  if (c === undefined) return {};
  if (typeof c === "object") return Object.fromEntries(Object.entries(c).map(([k, v]) => [k, resolve(v)]));
  if (String(c).trim().startsWith("{")) return parseClones(JSON.parse(c));
  return Object.fromEntries(String(c).split(",").filter(Boolean).map((s) => {
    const i = s.indexOf("=");
    if (i < 1) throw new Usage(`--clones entry ${s} is not name=path`);
    return [s.slice(0, i).trim(), resolve(s.slice(i + 1).trim())];
  }));
}

const readOrNull = (f) => (existsSync(f) ? readFileSync(f, "utf8") : null);
const writeMaking = (f, text) => { mkdirSync(dirname(f), { recursive: true }); writeFileSync(f, text); };

export function nodeIo(dir) {
  return {
    paper: {
      read: (rel) => readOrNull(join(dir, rel)),
      write: (rel, text) => writeMaking(join(dir, rel), text),
      append: (rel, text) => { mkdirSync(dir, { recursive: true }); appendFileSync(join(dir, rel), text); },
      list: (rel) => (existsSync(join(dir, rel)) ? readdirSync(join(dir, rel)) : []),
      where: (rel) => (rel === "." ? dir : join(dir, rel)),
    },
    host: {
      read: (p) => readOrNull(resolve(p)),
      write: (p, text) => writeFileSync(resolve(p), text),
      where: (p) => resolve(p),
    },
    kernels: (c) => Object.fromEntries(Object.entries(parseClones(c)).map(([name, clone]) => [name, (pin, path) => readAtPin(clone, pin, path)])),
    verifyPin: (clone, pin, entry) => {
      try { execFileSync("git", ["-C", resolve(clone), "cat-file", "-e", `${pin}:${entry}`], { stdio: "ignore" }); return true; } catch { return false; }
    },
    builtinExports: () => Object.fromEntries((existsSync(BUILTIN_EXPORTS) ? readdirSync(BUILTIN_EXPORTS) : []).filter((f) => f.endsWith(".json")).sort()
      .map((f) => [f.slice(0, -5), { file: join(BUILTIN_EXPORTS, f), read: () => readFileSync(join(BUILTIN_EXPORTS, f), "utf8") }])),
    now: () => new Date().toISOString(),
  };
}
