// Role: verifies that the extension sandbox (api/extension-sandbox.js) runs a candidate against an
//   allowlist: before any candidate byte runs, the worker's global object and its navigator keep only
//   what a pure function needs, and every other own or inherited property reads as absent or throws a
//   named refusal. A browser worker carries names node:worker_threads lacks (service worker
//   registrations, web locks, stored data), so this check fills a worker's global object with stand-ins
//   first, then runs the sandbox's own harness in it.
// Contract: `node build/check-sandbox-allowlist.mjs` exits non-zero naming each name a candidate could
//   still reach. A stand-in counts a hit only when it is called or read, and reports it on its own
//   channel, never through what the candidate returns.
// Invariant: no network and no real storage are touched; every stand-in is invented here. It covers
//   every name the earlier blocklist denied, the navigator's locks and service worker, and properties
//   this check adds to the global object and to its prototype before the sandbox starts, names the
//   sandbox cannot know in advance. The browser Worker path itself is not run.
"use strict";
import { fileURLToPath } from "node:url";
import { dirname, join, resolve } from "node:path";
import { Worker } from "node:worker_threads";

const ROOT = resolve(dirname(fileURLToPath(import.meta.url)), "..");
let fails = 0;
const ok = (c, m) => { console.log(`${c ? "  ok  " : " FAIL "} ${m}`); if (!c) fails++; };
const H = "=".repeat(80);
console.log(H); console.log("CHECK-SANDBOX-ALLOWLIST: a candidate keeps only what a pure function needs"); console.log(H);

const sandbox = await import(join(ROOT, "api", "extension-sandbox.js"));
const { guardedSource } = sandbox;
if (typeof guardedSource !== "function") { console.log(" FAIL  api/extension-sandbox.js exports no guardedSource"); process.exit(1); }
const ALLOWED = Array.isArray(sandbox.ALLOWED_GLOBALS) ? sandbox.ALLOWED_GLOBALS : null;
const REFUSED = Array.isArray(sandbox.REFUSED_GLOBALS) ? sandbox.REFUSED_GLOBALS : [];
ok(ALLOWED !== null, `api/extension-sandbox.js exports its allowlist (ALLOWED_GLOBALS): ${ALLOWED ? ALLOWED.length + " names" : "absent"}`);

// Every name the blocklist denied, as of PR #56. process, require and module are real in a Node worker
// and the harness needs require before it strips; build/check-sandbox-boundary.mjs covers those three.
const BLOCKLIST_GLOBALS = [
  "fetch", "XMLHttpRequest", "WebSocket", "EventSource", "WebTransport", "importScripts",
  "Worker", "SharedWorker", "BroadcastChannel",
  "indexedDB", "caches", "localStorage", "sessionStorage", "cookieStore", "openDatabase",
  "requestFileSystem", "webkitRequestFileSystem", "webkitRequestFileSystemSync",
  "showOpenFilePicker", "showSaveFilePicker", "showDirectoryPicker",
];
const BLOCKLIST_NAVIGATOR = ["storage", "storageBuckets"];
// Reachable from a worker in Firefox and Safari, and open under the blocklist (Duet B's check of PR #56).
const NEW_NAVIGATOR = ["locks", "serviceWorker"];
// Names the sandbox cannot know: one data property and one accessor on the global object, one on its
// prototype, and one symbol-keyed property.
const ADDED_OWN = ["kgAddedValue", "kgAddedAccessor"];
const ADDED_INHERITED = "kgAddedInherited";

function planted(harness) {
  return [
    '"use strict";',
    "(function () {",
    '  var report = require("worker_threads").parentPort;',
    "  function standIn(name) {",
    "    var hit = function () { report.postMessage({ kind: \"hit\", name: name }); return standIn(name); };",
    "    return new Proxy(hit, { get: function (t, k) { if (k === \"then\") return undefined; report.postMessage({ kind: \"hit\", name: name + \".\" + String(k) }); return standIn(name + \".\" + String(k)); } });",
    "  }",
    `  ${JSON.stringify(BLOCKLIST_GLOBALS)}.forEach(function (n) {`,
    "    Object.defineProperty(globalThis, n, { get: function () { return standIn(n); }, configurable: true, enumerable: true });",
    "  });",
    "  function NavigatorStandIn() {}",
    `  ${JSON.stringify(BLOCKLIST_NAVIGATOR.concat(NEW_NAVIGATOR))}.forEach(function (n) {`,
    "    Object.defineProperty(NavigatorStandIn.prototype, n, { get: function () { return standIn(\"navigator.\" + n); }, configurable: true, enumerable: true });",
    "  });",
    "  var nav = new NavigatorStandIn();",
    "  Object.defineProperty(nav, \"locks\", { value: standIn(\"navigator.locks (own)\"), writable: true, configurable: true, enumerable: true });",
    "  Object.defineProperty(globalThis, \"navigator\", { value: nav, writable: true, configurable: true, enumerable: true });",
    "  globalThis.kgAddedValue = standIn(\"kgAddedValue\");",
    "  Object.defineProperty(globalThis, \"kgAddedAccessor\", { get: function () { return standIn(\"kgAddedAccessor\"); }, configurable: true, enumerable: false });",
    `  Object.defineProperty(Object.getPrototypeOf(globalThis), ${JSON.stringify(ADDED_INHERITED)}, { get: function () { return standIn(${JSON.stringify(ADDED_INHERITED)}); }, configurable: true, enumerable: true });`,
    "  globalThis[Symbol.for(\"kg.addedSymbol\")] = standIn(\"Symbol(kg.addedSymbol)\");",
    "})();",
    harness,
  ].join("\n");
}

function runPlanted(src, harnessFor) {
  return new Promise((resolveRun) => {
    const hits = [];
    const body = harnessFor ? harnessFor(src) : guardedSource(src, []);
    const w = new Worker(planted(body), { eval: true });
    const timer = setTimeout(() => { w.terminate(); resolveRun({ out: { ok: false, error: "timed out" }, hits }); }, 4000);
    w.on("message", (m) => {
      if (m && m.kind === "hit") { hits.push(m.name); return; }
      clearTimeout(timer); w.terminate(); resolveRun({ out: m, hits });
    });
    w.on("error", (e) => { clearTimeout(timer); resolveRun({ out: { ok: false, error: e.message }, hits }); });
    w.postMessage({ kind: "input", input: {} });
  });
}
const show = (out) => JSON.stringify(out.ok ? out.result : "(error " + out.error + ")");

console.log("\n[1] the stand-ins are live before the harness runs (control)");
{
  const probe = "require('worker_threads').parentPort.postMessage({ kind: 'done', l: typeof navigator.locks.request, s: typeof navigator.serviceWorker, a: typeof kgAddedValue, i: typeof kgAddedInherited });";
  const { out, hits } = await runPlanted(null, () => probe);
  ok(out.l === "function" && out.s === "function" && out.a === "function" && out.i === "function" && hits.length > 0, `without the harness a script reaches the stand-ins (${hits.length} hits)`);
}

// A name counts as closed when it reads undefined, or is a function that throws the sandbox's own
// refusal when called; either way, with no stand-in touched.
function closedProbe(expr) {
  return [
    "function extensionMain() {",
    "  var v, r = {};",
    `  try { v = ${expr}; } catch (e) { r.read = "threw"; return r; }`,
    "  r.type = typeof v;",
    '  if (typeof v === "function") { try { v("https://example.invalid/"); r.call = "returned"; } catch (e) { r.call = String(e && e.message); } }',
    "  return r;",
    "}",
  ].join("\n");
}
const closed = (out) => out.ok && (out.result.type === "undefined" || out.result.read === "threw" || (out.result.type === "function" && /^extension-sandbox: /.test(out.result.call || "")));

console.log("\n[2] every name the blocklist denied stays closed");
for (const n of BLOCKLIST_GLOBALS) {
  const { out, hits } = await runPlanted(closedProbe(n));
  ok(hits.length === 0 && closed(out), `${n}: ${show(out)}, ${hits.length} stand-in touches`);
}
for (const n of BLOCKLIST_NAVIGATOR) {
  const { out, hits } = await runPlanted(closedProbe(`navigator.${n}`));
  ok(hits.length === 0 && closed(out), `navigator.${n}: ${show(out)}, ${hits.length} stand-in touches`);
}

console.log("\n[3] the navigator's web locks and service worker are closed, own and inherited");
for (const n of NEW_NAVIGATOR) {
  const src = [
    "function extensionMain() {",
    "  var r = [];",
    `  try { r.push(typeof navigator.${n}); } catch (e) { r.push("threw"); }`,
    "  try {",
    '    var nav = (typeof self !== "undefined" ? self : globalThis).navigator;',
    `    for (var o = nav; o; o = Object.getPrototypeOf(o)) { var d = Object.getOwnPropertyDescriptor(o, "${n}"); if (d) { var got = d.get ? d.get.call(nav) : d.value; if (got !== undefined) r.push("recovered"); } }`,
    "  } catch (e) { r.push(\"threw\"); }",
    "  return r;",
    "}",
  ].join("\n");
  const { out, hits } = await runPlanted(src);
  ok(hits.length === 0 && out.ok && (out.result[0] === "undefined" || out.result[0] === "threw") && out.result.indexOf("recovered") === -1, `navigator.${n}: ${show(out)}, ${hits.length} stand-in touches`);
}

console.log("\n[4] properties added to the global object before the sandbox starts are closed");
for (const n of ADDED_OWN.concat([ADDED_INHERITED])) {
  const { out, hits } = await runPlanted(closedProbe(`globalThis.${n}`));
  ok(hits.length === 0 && closed(out), `${n}: ${show(out)}, ${hits.length} stand-in touches`);
}
{
  const { out, hits } = await runPlanted(closedProbe('globalThis[Symbol.for("kg.addedSymbol")]'));
  ok(hits.length === 0 && closed(out), `Symbol(kg.addedSymbol): ${show(out)}, ${hits.length} stand-in touches`);
}

console.log("\n[5] every own and inherited name of the global object outside the allowlist reads absent");
{
  const src = [
    "function extensionMain() {",
    '  var g = (typeof self !== "undefined") ? self : globalThis, open = [];',
    "  for (var o = g; o && o !== Object.prototype; o = Object.getPrototypeOf(o)) {",
    "    var names = Object.getOwnPropertyNames(o);",
    "    for (var i = 0; i < names.length; i++) {",
    "      var v; try { v = g[names[i]]; } catch (e) { continue; }",
    "      if (v !== undefined && open.indexOf(names[i]) === -1) open.push(names[i]);",
    "    }",
    "  }",
    "  return open;",
    "}",
  ].join("\n");
  const { out, hits } = await runPlanted(src);
  const known = new Set((ALLOWED || []).concat(REFUSED));
  const extra = out.ok ? out.result.filter((n) => !known.has(n)) : ["(error " + out.error + ")"];
  ok(ALLOWED !== null && hits.length === 0 && extra.length === 0, `names readable beyond the allowlist and the named refusals: ${extra.length ? extra.join(", ") : "none"}; ${hits.length} stand-in touches`);
}

console.log("\n[6] what a pure function needs still works");
{
  const src = [
    "function extensionMain() {",
    "  var r = {};",
    '  r.json = JSON.parse(JSON.stringify({ a: [1, 2] })).a[1];',
    "  r.math = Math.max(3, 7);",
    '  r.date = new Date(Date.UTC(2026, 11, 16)).toISOString().slice(0, 10);',
    "  r.typed = Array.from(new Uint8Array(new Float64Array([1.5]).buffer).slice(6));",
    '  r.text = new TextDecoder().decode(new TextEncoder().encode("caf\\u00e9"));',
    "  r.collections = new Map([[1, new Set([2])]]).get(1).has(2);",
    "  return r;",
    "}",
  ].join("\n");
  const { out, hits } = await runPlanted(src);
  const want = { json: 2, math: 7, date: "2026-12-16", typed: [248, 63], text: "caf\u00e9", collections: true };
  ok(out.ok && JSON.stringify(out.result) === JSON.stringify(want) && hits.length === 0, `result ${show(out)}`);
}

console.log("\n" + H);
console.log(fails === 0 ? "CHECK-SANDBOX-ALLOWLIST: PASS" : `CHECK-SANDBOX-ALLOWLIST: FAIL (${fails})`);
process.exit(fails === 0 ? 0 : 1);
