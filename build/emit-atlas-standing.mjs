// Role: writes the generated standing input that sits beside each Atlas kernel file
//   (`x.standing.json` beside `x.json` in native/assets/kernels), so the starfield reads standing
//   from a generated file and never from the authored kernel (SK-31 ruling, 2026-12-11).
// Contract: `node build/emit-atlas-standing.mjs [DIR]` rewrites every standing file in DIR (default
//   native/assets/kernels); `standingFor(kernel, file, text)` returns the object it writes, or throws
//   naming the claim whose stored glyph the ruling cannot carry.
// Invariant: the source is interim. Until epistack's record type lands and the gate's own output
//   reaches native/, the only standing on record is the kernel file's stored glyph, so this reads
//   it once: `conjecture` and `killed` become standing entries; `read` and `secondary` must repeat
//   the claim's mark (the ruling), and a claim with a weaker mark cannot carry them. Running it
//   twice gives the same files.
"use strict";
import { createHash } from "node:crypto";
import { readFileSync, readdirSync, writeFileSync } from "node:fs";
import { fileURLToPath, pathToFileURL } from "node:url";
import { dirname, join, resolve } from "node:path";

export const ROOT = resolve(dirname(fileURLToPath(import.meta.url)), "..");
export const DEFAULT_DIR = join(ROOT, "native", "assets", "kernels");
export const SUFFIX = ".standing.json";
const STANDING = new Set(["conjecture", "killed"]);
const REPEATS_MARK = new Set(["read", "secondary"]);

export function standingFor(kernel, file, text) {
  const standing = {};
  for (const c of kernel.claims || []) {
    const g = c.glyph;
    if (g === undefined || g === null) continue;
    if (STANDING.has(g)) {
      standing[c.id] = g;
    } else if (REPEATS_MARK.has(g)) {
      if (g !== c.mark) {
        throw new Error(`${file}: claim ${c.id} stores glyph ${g} on mark ${c.mark}; under the SK-31 ruling read and secondary repeat the mark, so fix the mark or the glyph`);
      }
    } else {
      throw new Error(`${file}: claim ${c.id} stores an unknown glyph ${JSON.stringify(g)}`);
    }
  }
  const sorted = Object.fromEntries(Object.keys(standing).sort().map((k) => [k, standing[k]]));
  return {
    generated: true,
    generator: "build/emit-atlas-standing.mjs",
    source: "the kernel file's stored glyph, read once (interim until the gate's output reaches native/; sorry ledger SK-31)",
    kernel: kernel.document.id,
    kernel_file: file,
    kernel_sha256: createHash("sha256").update(text).digest("hex"),
    standing: sorted,
  };
}

export function kernelFiles(dir) {
  return readdirSync(dir).filter((f) => f.endsWith(".json") && !f.endsWith(SUFFIX)).sort();
}

export function render(obj) {
  return JSON.stringify(obj, null, 2) + "\n";
}

export function expected(dir) {
  return kernelFiles(dir).map((file) => {
    const text = readFileSync(join(dir, file), "utf8");
    const out = file.slice(0, -".json".length) + SUFFIX;
    return { out, body: render(standingFor(JSON.parse(text), file, text)) };
  });
}

if (import.meta.url === pathToFileURL(process.argv[1]).href) {
  const dir = process.argv[2] ? resolve(process.argv[2]) : DEFAULT_DIR;
  try {
    for (const { out, body } of expected(dir)) {
      writeFileSync(join(dir, out), body);
      console.log(`wrote ${out}`);
    }
  } catch (e) {
    console.error(e.message);
    process.exit(1);
  }
}
