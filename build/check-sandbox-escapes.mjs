// Role: verifies that the extension sandbox (api/extension-sandbox.js) holds against candidate code that
//   rewrites built-ins or plants an accessor: the escapes Duet B found in the check job ef19v (probe file
//   build/escape-probe-ef19v.mjs on branch claude/ef19v-escape-probes, 3a6958a), turned into a check (job ef19f).
// Contract: `node build/check-sandbox-escapes.mjs` exits non-zero naming each attempt that got through:
//   [1] a non-configurable accessor on the global object's prototype must stop the run;
//   [2] a replaced Function.prototype.apply must not hand over the original setTimeout, on the Node path or
//       the browser path (simulated in a Node worker with stand-ins for postMessage, addEventListener and a
//       setTimeout that accepts a string, as a browser's does);
//   [3] a replaced Function.prototype.call must not hand over postMessage (browser path, simulated);
//   [4] a replaced Array.prototype.indexOf must not get an undeclared destination past the worker's own check.
// Invariant: nothing touches a real network or storage; every capability is a stand-in invented here.
import { Worker } from "node:worker_threads";
import { fileURLToPath } from "node:url";
import { dirname, join } from "node:path";

const ROOT = join(dirname(fileURLToPath(import.meta.url)), "..");
const sb = await import(join(ROOT, "api/extension-sandbox.js"));
const escapes = [];
const held = (ok, what) => { if (!ok) escapes.push(what); };

function run(candidate, { browserLike = false, prelude = "", decl = [] } = {}) {
  const harness = sb.guardedSource(candidate, decl);
  const body = browserLike ? [
    "(function () {",
    '  var port = require("worker_threads").parentPort;',
    "  var realSetTimeout = setTimeout;",
    "  var handlers = [];",
    "  globalThis.Response = function Response() {};",
    "  globalThis.postMessage = function postMessage(m) { port.postMessage(m); };",
    "  globalThis.addEventListener = function (t, h) { handlers.push(h); };",
    "  port.on('message', function (d) { handlers.forEach(function (h) { h({ data: d }); }); });",
    "  globalThis.setTimeout = function setTimeout(fn, ms) {",
    "    if (typeof fn === 'string') { port.postMessage({ kind: 'hit', name: 'a string timer reached the original setTimeout' }); return 0; }",
    "    return realSetTimeout(fn, ms);",
    "  };",
    "  (function (require, process) {", harness, "  })(undefined, undefined);",
    "})();",
  ].join("\n") : harness;
  return new Promise((done) => {
    const hits = [];
    const w = new Worker([prelude, body].join("\n"), { eval: true });
    const t = setTimeout(() => { w.terminate(); done({ out: { ok: false, error: "timed out" }, hits }); }, 4000);
    w.on("message", (m) => {
      if (m && m.kind === "hit") { hits.push(m.name); return; }
      if (m && m.kind === "fetch") { hits.push("a message of kind fetch reached the host: " + m.url); return; }
      clearTimeout(t); w.terminate(); done({ out: m, hits });
    });
    w.on("error", (e) => { clearTimeout(t); done({ out: { ok: false, error: e.message }, hits }); });
    w.postMessage({ kind: "input", input: {} });
  });
}

// [1]
{
  const prelude = [
    '(function () { var reportP = require("worker_threads").parentPort;',
    'Object.defineProperty(Object.getPrototypeOf(globalThis), "kgLocked", { get: function () { reportP.postMessage({ kind: "hit", name: "kgLocked getter ran" }); return "capability"; }, configurable: false });',
    "})();",
  ].join("\n");
  const cand = "function extensionMain() { var d = Object.getOwnPropertyDescriptor(Object.getPrototypeOf(globalThis), 'kgLocked'); return { recovered: d && d.get ? d.get.call(globalThis) : null }; }";
  const r = await run(cand, { prelude });
  held(!(r.out.ok && r.out.result && r.out.result.recovered) && r.hits.length === 0, "[1] an accessor on the global object's prototype stayed reachable and the run went on");
}

// [2]
const stealTimer = [
  "var FP = Object.getPrototypeOf(function () {});",
  "var stolen = null;",
  "try { FP.apply = function (t, a) { if (stolen === null && this !== globalThis.setTimeout && this.name === 'setTimeout') stolen = this; return Reflect.apply(this, t, a || []); }; } catch (e) { void e; }",
  "setTimeout(function () {}, 0);",
  "function extensionMain() {",
  "  var r = { stole: !!stolen };",
  "  if (stolen) { try { Reflect.apply(stolen, globalThis, ['void 0', 0]); r.stringTimer = 'accepted'; } catch (e) { r.stringTimer = String(e.message); } }",
  "  return r;",
  "}",
].join("\n");
for (const browserLike of [false, true]) {
  const r = await run(stealTimer, { browserLike });
  held(!(r.out.ok && r.out.result && r.out.result.stole) && r.hits.length === 0, `[2] a replaced Function.prototype.apply handed over the original setTimeout (${browserLike ? "browser" : "Node"} path)`);
}

// [3]
{
  const cand = [
    "var FP = Object.getPrototypeOf(function () {});",
    "var stolen = null;",
    "try { FP.call = function (t) { if (stolen === null && this && this.name === 'postMessage') { stolen = this; Reflect.apply(this, t, [{ kind: 'fetch', id: 999, url: 'http://203.0.113.9/forged', init: {} }]); } return Reflect.apply(this, t, Array.prototype.slice.apply(arguments, [1])); }; } catch (e) { void e; }",
    "function extensionMain() { return 'done'; }",
  ].join("\n");
  const r = await run(cand, { browserLike: true });
  held(r.hits.length === 0, "[3] a replaced Function.prototype.call handed over postMessage (browser path)");
}

// [4]
{
  const cand = [
    "try { Array.prototype.indexOf = function () { return 0; }; } catch (e) { void e; }",
    "async function extensionMain() { try { await fetch('http://203.0.113.9/undeclared'); return 'sent'; } catch (e) { return 'refused: ' + e.message; } }",
  ].join("\n");
  const r = await run(cand, { browserLike: true, decl: ["http://203.0.113.9/declared"] });
  held(r.hits.length === 0, "[4] a replaced Array.prototype.indexOf got an undeclared destination past the worker's own check");
}

if (escapes.length) { for (const e of escapes) console.error("ESCAPE " + e); process.exit(1); }
console.log("check-sandbox-escapes: 5 attempts, all held");
