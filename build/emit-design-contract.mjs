// Role: writes design/contract.json into api/design-contract.js, between its BEGIN CONTRACT and END
//   CONTRACT markers, so the web module carries the same contract the Atlas tests read.
// Contract: `node build/emit-design-contract.mjs` rewrites that block and nothing else in the file.
// Invariant: running it twice gives the same file.
"use strict";
import { readFileSync, writeFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { dirname, join, resolve } from "node:path";

const ROOT = resolve(dirname(fileURLToPath(import.meta.url)), "..");
const contract = JSON.parse(readFileSync(join(ROOT, "design", "contract.json"), "utf8"));
const path = join(ROOT, "api", "design-contract.js");
const text = readFileSync(path, "utf8");
const begin = "// BEGIN CONTRACT\n";
const end = "// END CONTRACT\n";
const i = text.indexOf(begin);
const j = text.indexOf(end);
if (i < 0 || j < i) {
  console.error("api/design-contract.js is missing its BEGIN CONTRACT or END CONTRACT marker");
  process.exit(1);
}
const block = `export const DESIGN = deepFreeze(${JSON.stringify(contract, null, 2)});\n`;
writeFileSync(path, text.slice(0, i + begin.length) + block + text.slice(j));
console.log("wrote the contract block of api/design-contract.js");
