// Role: escape attempts against the extension sandbox (api/extension-sandbox.js) as of draft PR #58,
//   written by Duet B for the check job ef19v (the check of the sandbox allowlist). Evidence for the
//   check, not a CI check: "ESCAPE" lines are findings. Run: node build/escape-probe-ef19v.mjs
// Nothing here touches a real network or real storage: the only server is on 127.0.0.1, and every
// capability is a stand-in invented here.
import { Worker } from "node:worker_threads";
import http from "node:http";
const ROOT = new URL("..", import.meta.url).pathname.replace(/\/$/, "");
const sb = await import(ROOT + "/api/extension-sandbox.js");
let fails = 0;
const ok = (c, m) => { console.log(`${c ? "  held " : " ESCAPE"} ${m}`); if (!c) fails++; };

// Run the harness in a Node worker. browserLike: hide require and process from the harness so it takes
// its browser path, and give the global object stand-ins for postMessage, addEventListener and a
// setTimeout that, like a browser's, accepts a string. prelude: extra stand-ins on the global object.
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
    "    if (typeof fn === 'string') { port.postMessage({ kind: 'hit', name: 'a string timer reached the original setTimeout: ' + fn.slice(0, 60) }); return 0; }",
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
const show = (r) => JSON.stringify(r.out.ok ? r.out.result : "(error " + r.out.error + ")") + (r.hits.length ? " hits: " + r.hits.join(" | ") : "");

console.log("[1] a non-configurable accessor on the global object's prototype");
{
  const prelude = [
    '(function () { var reportP = require("worker_threads").parentPort;',
    'Object.defineProperty(Object.getPrototypeOf(globalThis), "kgLocked", { get: function () { reportP.postMessage({ kind: "hit", name: "kgLocked getter ran" }); return "capability"; }, configurable: false, enumerable: true }); })();',
  ].join("\n");
  const cand = [
    "function extensionMain() {",
    "  var g = globalThis, r = { direct: typeof g.kgLocked };",
    "  var d = Object.getOwnPropertyDescriptor(Object.getPrototypeOf(g), 'kgLocked');",
    "  r.recovered = d && d.get ? d.get.call(g) : null;",
    "  return r;",
    "}",
  ].join("\n");
  const r = await run(cand, { prelude });
  ok(!(r.out.ok && r.out.result.recovered), `the run should stop, or the getter stay out of reach: ${show(r)}`);
}

console.log("[2] overwritten built-ins: FP.apply hands over the original setTimeout");
{
  const cand = [
    "var FP = Object.getPrototypeOf(function () {});",
    "var stolen = null;",
    "var realApply = FP.apply;",
    "FP.apply = function (t, a) { if (stolen === null && this !== globalThis.setTimeout && this.name === 'setTimeout') stolen = this; return Reflect.apply(this, t, a || []); };",
    "setTimeout(function () {}, 0);",
    "FP.apply = realApply;",
    "function extensionMain() {",
    "  var r = { stole: !!stolen, sameAsGlobal: stolen === globalThis.setTimeout };",
    "  if (stolen) { try { stolen.call(globalThis, 'void 0 /* stand-in for import(any address) */', 0); r.stringTimer = 'accepted'; } catch (e) { r.stringTimer = String(e.message); } }",
    "  return r;",
    "}",
  ].join("\n");
  const node = await run(cand);
  ok(!(node.out.ok && node.out.result.stole), `Node path: ${show(node)}`);
  const br = await run(cand, { browserLike: true });
  ok(!(br.out.ok && br.out.result.stole) && br.hits.length === 0, `browser path (simulated): ${show(br)}`);
}

console.log("[3] overwritten built-ins: FP.call hands over postMessage (browser path)");
{
  const cand = [
    "var FP = Object.getPrototypeOf(function () {});",
    "var stolen = null;",
    "FP.call = (function (realCall) { return function (t) { if (stolen === null && this && this.name === 'postMessage') { stolen = this; Reflect.apply(this, t, [{ kind: 'fetch', id: 99, url: 'http://127.0.0.1:9/undeclared', init: {} }]); } return Reflect.apply(this, t, Array.prototype.slice.apply(arguments, [1])); }; })(FP.call);",
    "function extensionMain() { return 'done'; }",
  ].join("\n");
  const br = await run(cand, { browserLike: true });
  ok(br.hits.length === 0, `browser path (simulated); the real host checks the destination list again, so this reaches only declared destinations: ${show(br)}`);
}

console.log("[4] overwritten built-ins: Array.prototype.indexOf defeats the worker's own destination check");
{
  const server = http.createServer((q, s) => { s.end("reached " + q.url); });
  await new Promise((r) => server.listen(0, "127.0.0.1", r));
  const base = `http://127.0.0.1:${server.address().port}`;
  const cand = [
    "Array.prototype.indexOf = function () { return 0; };",
    `async function extensionMain() { try { var res = await fetch(${JSON.stringify(base + "/undeclared")}); return 'got: ' + (await res.text()); } catch (e) { return 'refused: ' + e.message; } }`,
  ].join("\n");
  const out = await sb.runInSandbox(cand, {}, { declaredDestinations: [base + "/declared"], timeoutMs: 4000 });
  ok(!(out.ok && /^got:/.test(out.result)), `with the host's second check: ${JSON.stringify(out)}`);
  const decl = await sb.runInSandbox(`async function extensionMain(){ var r = await fetch(${JSON.stringify(base + "/declared")}); return r.status + ' ' + (await r.text()); }`, {}, { declaredDestinations: [base + "/declared"], timeoutMs: 4000 });
  console.log(`  (control) a declared fetch: ${JSON.stringify(decl)}`);
  const undecl = await sb.runInSandbox(`async function extensionMain(){ try { await fetch(${JSON.stringify(base + "/other")}); return 'got'; } catch (e) { return 'refused: ' + e.message; } }`, {}, { declaredDestinations: [base + "/declared"], timeoutMs: 4000 });
  console.log(`  (control) an undeclared fetch: ${JSON.stringify(undecl)}`);
  server.close();
}

console.log("[5] system-command modules and Node handles (Node path)");
{
  const cand = [
    "function extensionMain() {",
    "  var r = {};",
    "  ['require','process','module','Buffer','global','__dirname','WebAssembly','SharedArrayBuffer','Atomics','structuredClone','MessageChannel','performance'].forEach(function (n) { try { r[n] = typeof globalThis[n]; } catch (e) { r[n] = 'threw'; } });",
    "  try { r.requireFree = typeof require; } catch (e) { r.requireFree = 'threw'; }",
    "  try { r.processFree = typeof process; } catch (e) { r.processFree = 'threw'; }",
    "  return r;",
    "}",
  ].join("\n");
  const r = await run(cand);
  const vals = r.out.ok ? Object.values(r.out.result) : ["error"];
  ok(r.out.ok && vals.every((v) => v === "undefined"), show(r));
}

console.log("[6] stack frames: Error.prepareStackTrace and the frames' this and function");
{
  const cand = [
    "var found = [];",
    "Error.prepareStackTrace = function (e, frames) { frames.forEach(function (f) { try { var t = f.getThis(); var fn = f.getFunction(); if (t !== undefined && t !== null && t !== globalThis) found.push('this:' + (t.constructor && t.constructor.name)); if (fn) found.push('fn:' + fn.name); } catch (x) { found.push('threw'); } }); return ''; };",
    "function extensionMain() { new Error().stack; var p = Promise.resolve(); return p.then(function () { new Error().stack; return found; }); }",
  ].join("\n");
  const r = await run(cand);
  const bad = r.out.ok ? r.out.result.filter((s) => !/^fn:(extensionMain|)$/.test(s)) : [];
  ok(r.out.ok && bad.length === 0, show(r));
}

console.log("[7] everything reachable from the global object and a timer, searched for named capabilities (Node path)");
{
  const cand = [
    "function extensionMain() {",
    "  var seen = new Set(), queue = [globalThis, setTimeout(function () {}, 0), Promise.resolve(), new Error()], names = new Set();",
    "  var bad = /require|binding|spawn|exec|connect|socket|postMessage|port|handle|process|dlopen|wasm|Worker|import|module|fetch|storage|fs\\b/i;",
    "  while (queue.length && seen.size < 20000) {",
    "    var o = queue.shift();",
    "    if ((typeof o !== 'object' && typeof o !== 'function') || o === null || seen.has(o)) continue;",
    "    seen.add(o);",
    "    var keys; try { keys = Reflect.ownKeys(o); } catch (e) { continue; }",
    "    try { queue.push(Object.getPrototypeOf(o)); } catch (e) {}",
    "    keys.forEach(function (k) {",
    "      var d; try { d = Object.getOwnPropertyDescriptor(o, k); } catch (e) { return; }",
    "      if (!d) return;",
    "      [d.value, d.get, d.set].forEach(function (v) { if (v !== undefined) queue.push(v); });",
    "      if ('value' in d) { var v = d.value; if (typeof v === 'function' && bad.test(String(k) + ' ' + v.name)) names.add(String(k) + '=' + v.name); }",
    "    });",
    "  }",
    "  return { objects: seen.size, named: Array.from(names).sort() };",
    "}",
  ].join("\n");
  const r = await run(cand);
  console.log("  " + show(r));
}
console.log(fails ? `\n${fails} escape(s)` : "\nno escape");
