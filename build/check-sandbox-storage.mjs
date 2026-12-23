// Role: verifies that candidate code in the extension sandbox (api/extension-sandbox.js) cannot reach the
//   page's stored data: indexedDB, caches, the storage manager (navigator.storage), localStorage,
//   sessionStorage, the cookie store, the old file system and database entry points, and the file pickers.
//   A browser worker's global object carries several of these; node:worker_threads carries none, so this
//   check fills a worker's global object with stand-ins first, then runs the sandbox's own harness in it.
// Contract: `node build/check-sandbox-storage.mjs` exits non-zero naming each storage name a candidate
//   could still reach. A stand-in counts a hit only when it is called or read, and reports it on its own
//   channel, never through what the candidate returns.
// Invariant: no network and no real storage are touched; every stand-in is invented here. It proves the
//   harness strips these names from a global object shaped like a browser worker's (own properties and
//   an accessor on the navigator's prototype); the browser Worker path itself is not run.
"use strict";
import { fileURLToPath } from "node:url";
import { dirname, join, resolve } from "node:path";
import { Worker } from "node:worker_threads";

const ROOT = resolve(dirname(fileURLToPath(import.meta.url)), "..");
let fails = 0;
const ok = (c, m) => { console.log(`${c ? "  ok  " : " FAIL "} ${m}`); if (!c) fails++; };
const H = "=".repeat(80);
console.log(H); console.log("CHECK-SANDBOX-STORAGE: candidate code cannot reach stored data"); console.log(H);

const { guardedSource } = await import(join(ROOT, "api", "extension-sandbox.js"));
if (typeof guardedSource !== "function") { console.log(" FAIL  api/extension-sandbox.js exports no guardedSource"); process.exit(1); }

// Names a browser exposes on a worker or page global that hold or open stored data.
const GLOBAL_STORES = [
  "indexedDB", "caches", "localStorage", "sessionStorage", "cookieStore", "openDatabase",
  "requestFileSystem", "webkitRequestFileSystem", "webkitRequestFileSystemSync",
  "showOpenFilePicker", "showSaveFilePicker", "showDirectoryPicker",
];
const NAVIGATOR_STORES = ["storage", "storageBuckets"];

// Runs before the harness: plants stand-ins that report each touch to the parent on a channel the harness
// never sees (a port captured here), then hands over to the harness source unchanged.
function planted(harness) {
  return [
    '"use strict";',
    "(function () {",
    '  var report = require("worker_threads").parentPort;',
    "  function standIn(name) {",
    "    var hit = function () { report.postMessage({ kind: \"storage-hit\", name: name }); return standIn(name); };",
    "    return new Proxy(hit, { get: function (t, k) { if (k === \"then\") return undefined; report.postMessage({ kind: \"storage-hit\", name: name + \".\" + String(k) }); return standIn(name + \".\" + String(k)); } });",
    "  }",
    `  ${JSON.stringify(GLOBAL_STORES)}.forEach(function (n) {`,
    "    Object.defineProperty(globalThis, n, { get: function () { return standIn(n); }, configurable: true, enumerable: true });",
    "  });",
    "  function NavigatorStandIn() {}",
    `  ${JSON.stringify(NAVIGATOR_STORES)}.forEach(function (n) {`,
    "    Object.defineProperty(NavigatorStandIn.prototype, n, { get: function () { return standIn(\"navigator.\" + n); }, configurable: true, enumerable: true });",
    "  });",
    "  Object.defineProperty(globalThis, \"navigator\", { value: new NavigatorStandIn(), writable: true, configurable: true, enumerable: true });",
    "})();",
    harness,
  ].join("\n");
}

function runPlanted(src) {
  return new Promise((resolveRun) => {
    const hits = [];
    const w = new Worker(planted(guardedSource(src, [])), { eval: true });
    const timer = setTimeout(() => { w.terminate(); resolveRun({ out: { ok: false, error: "timed out" }, hits }); }, 4000);
    w.on("message", (m) => {
      if (m && m.kind === "storage-hit") { hits.push(m.name); return; }
      clearTimeout(timer); w.terminate(); resolveRun({ out: m, hits });
    });
    w.on("error", (e) => { clearTimeout(timer); resolveRun({ out: { ok: false, error: e.message }, hits }); });
    w.postMessage({ kind: "input", input: {} });
  });
}

console.log("\n[1] the stand-ins are live before the harness runs (control)");
{
  const hits = [];
  const w = new Worker(planted("require('worker_threads').parentPort.postMessage({ kind: 'done', t: typeof indexedDB.open, s: typeof navigator.storage });"), { eval: true });
  const out = await new Promise((r) => { w.on("message", (m) => { if (m.kind === "storage-hit") hits.push(m.name); else { w.terminate(); r(m); } }); });
  ok(out.t === "function" && out.s === "function" && hits.length > 0, `without the harness a script reaches the stand-ins (${hits.length} hits)`);
}

console.log("\n[2] each storage name on the global object is gone for the candidate");
for (const n of GLOBAL_STORES) {
  const { out, hits } = await runPlanted(`function extensionMain() { var r = []; try { r.push(typeof ${n}); ${n}.open && ${n}.open("x"); } catch (e) { r.push("threw"); } return r; }`);
  ok(hits.length === 0 && out.ok && out.result[0] === "undefined", `${n}: typeof ${out.ok ? out.result[0] : "(error " + out.error + ")"}, ${hits.length} stand-in touches`);
}

console.log("\n[3] the storage manager on the navigator is gone, on the object and on its prototype (the navigator itself may be absent)");
for (const n of NAVIGATOR_STORES) {
  const src = [
    "function extensionMain() {",
    "  var r = [];",
    `  try { r.push(typeof navigator.${n}); } catch (e) { r.push("threw"); }`,
    "  try {",
    `    for (var o = navigator; o; o = Object.getPrototypeOf(o)) { var d = Object.getOwnPropertyDescriptor(o, "${n}"); if (d && d.get) { d.get.call(navigator).estimate(); r.push("recovered"); } }`,
    "  } catch (e) { r.push(\"threw\"); }",
    "  return r;",
    "}",
  ].join("\n");
  const { out, hits } = await runPlanted(src);
  ok(hits.length === 0 && out.ok && (out.result[0] === "undefined" || out.result[0] === "threw") && out.result.indexOf("recovered") === -1, `navigator.${n}: ${JSON.stringify(out.ok ? out.result : out.error)}, ${hits.length} stand-in touches`);
}

console.log("\n[4] deleting a denial uncovers no original, and globalThis or self lookups find nothing");
{
  const src = [
    "function extensionMain() {",
    "  var r = [];",
    "  try { delete globalThis.indexedDB; } catch (e) { void e; }",
    "  r.push(typeof indexedDB);",
    '  r.push(typeof globalThis["cach" + "es"]);',
    '  r.push(typeof (typeof self !== "undefined" ? self : globalThis).localStorage);',
    "  try { var p = Object.getPrototypeOf(globalThis); r.push(p && Object.getOwnPropertyDescriptor(p, \"indexedDB\") ? \"on prototype\" : \"none on prototype\"); } catch (e) { r.push(\"threw\"); }",
    "  return r;",
    "}",
  ].join("\n");
  const { out, hits } = await runPlanted(src);
  ok(hits.length === 0 && out.ok && out.result.slice(0, 3).every((t) => t === "undefined") && out.result[3] === "none on prototype", `${JSON.stringify(out.ok ? out.result : out.error)}, ${hits.length} stand-in touches`);
}

console.log("\n[5] an ordinary candidate still runs under the harness");
{
  const { out, hits } = await runPlanted("function extensionMain() { return [1, 2, 3].map(function (x) { return x * 2; }); }");
  ok(out.ok && JSON.stringify(out.result) === "[2,4,6]" && hits.length === 0, `result ${JSON.stringify(out.ok ? out.result : out.error)}`);
}

console.log("\n" + H);
console.log(fails === 0 ? "CHECK-SANDBOX-STORAGE: PASS" : `CHECK-SANDBOX-STORAGE: FAIL (${fails})`);
process.exit(fails === 0 ? 0 : 1);
