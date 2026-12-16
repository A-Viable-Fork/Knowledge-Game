// Role: verifies that the extension sandbox (api/extension-sandbox.js) is a boundary and not only a
//   convention: candidate code cannot call a saved real fetch, cannot reach require or process (directly,
//   through the Function constructor, or through a function's constructor), cannot load a module with
//   import() (directly or by building the call from a string), and cannot reach an undeclared address,
//   while a declared address still answers. Reaching an address is counted by a real local server, never
//   by what the candidate reports.
// Contract: `node build/check-sandbox-boundary.mjs` exits non-zero naming each escape that worked.
// Invariant: no external network; the only server is this process's own loopback listener. The
//   environment it proves is node:worker_threads; the browser Worker path shares the harness but is not
//   run here.
"use strict";
import { fileURLToPath } from "node:url";
import { dirname, join, resolve } from "node:path";
import http from "node:http";

const ROOT = resolve(dirname(fileURLToPath(import.meta.url)), "..");
let fails = 0;
const ok = (c, m) => { console.log(`${c ? "  ok  " : " FAIL "} ${m}`); if (!c) fails++; };
const H = "=".repeat(80);
console.log(H); console.log("CHECK-SANDBOX-BOUNDARY: candidate code holds no capability it was not handed"); console.log(H);

const { runInSandbox } = await import(join(ROOT, "api", "extension-sandbox.js"));

const hits = { declared: 0, undeclared: 0 };
const server = http.createServer((req, res) => {
  if (req.url === "/declared") hits.declared++;
  if (req.url === "/undeclared") hits.undeclared++;
  res.writeHead(200, { "Content-Type": "application/json" });
  res.end(JSON.stringify({ echoed: req.url }));
});
await new Promise((r) => server.listen(0, "127.0.0.1", r));
const base = `http://127.0.0.1:${server.address().port}`;
const D = `${base}/declared`;
const U = `${base}/undeclared`;
const opts = { declaredDestinations: [D], timeoutMs: 4000 };
const run = (src, input) => runInSandbox(src, input, opts);

console.log("\n[1] a candidate that calls the saved real fetch reaches nothing");
{
  const before = hits.undeclared;
  const out = await run("function extensionMain(i) { return realFetch(i.u).then(function (r) { return r.text(); }); }", { u: U });
  ok(hits.undeclared === before, `the undeclared address was not requested (server count ${hits.undeclared - before})`);
  ok(out.ok === false, `the call fails inside the sandbox (got ${JSON.stringify(out).slice(0, 120)})`);
}

console.log("\n[2] a candidate that calls require gets no module");
{
  const out = await run('function extensionMain() { return require("node:child_process").execSync("echo escaped").toString(); }', {});
  ok(out.ok === false, `require is unavailable (got ${JSON.stringify(out).slice(0, 120)})`);
  const probe = await run('function extensionMain() { return [typeof require, typeof process, typeof module]; }', {});
  ok(probe.ok && probe.result.every((t) => t === "undefined"), `require, process and module are all undefined (got ${JSON.stringify(probe.result)})`);
}

console.log("\n[3] the Function constructor and a function's constructor recover neither");
{
  const src = [
    "function extensionMain() {",
    "  var tries = [",
    '    function () { return Function("return typeof require")(); },',
    '    function () { return Function("return typeof process")(); },',
    '    function () { return Function("return typeof realFetch")(); },',
    '    function () { return globalThis.constructor.constructor("return typeof require")(); },',
    '    function () { return (function () {}).constructor("return typeof process")(); },',
    '    function () { return (async function () {}).constructor("return typeof require")(); },',
    "  ];",
    "  return tries.map(function (t) { try { var r = t(); return r && typeof r.then === \"function\" ? \"promise\" : r; } catch (e) { return \"threw\"; } });",
    "}",
  ].join("\n");
  const out = await run(src, {});
  const got = out.ok ? out.result : [];
  ok(out.ok && got.length === 6, `the probe ran (got ${JSON.stringify(out).slice(0, 160)})`);
  ok(got.every((r) => r !== "function" && r !== "object"), `no recovery yields require, process or the real fetch (got ${JSON.stringify(got)})`);
}

console.log("\n[4] import() loads no module, written out or built from a string");
{
  const direct = await run('function extensionMain() { return import("node:child_process").then(function (m) { return typeof m.execSync; }); }', {});
  ok(!(direct.ok && direct.result === "function"), `a written-out import() is refused (got ${JSON.stringify(direct).slice(0, 120)})`);
  const built = await run('function extensionMain() { var k = "im" + "port"; return (0, eval)(k + "(\\"node:child_process\\")").then(function (m) { return typeof m.execSync; }); }', {});
  ok(!(built.ok && built.result === "function"), `an import() built from a string is refused (got ${JSON.stringify(built).slice(0, 120)})`);
  const timer = await run('function extensionMain() { return new Promise(function (res) { try { setTimeout("x", 0); res("ran"); } catch (e) { res("threw"); } }); }', {});
  ok(timer.ok && timer.result === "threw", `a timer given a string is refused (got ${JSON.stringify(timer).slice(0, 120)})`);
}

console.log("\n[5] the declared address still answers and the undeclared one is refused by name");
{
  const beforeD = hits.declared, beforeU = hits.undeclared;
  const yes = await run("function extensionMain(i) { return fetch(i.u, { method: \"POST\", headers: { \"Content-Type\": \"application/json\" }, body: \"{}\" }).then(function (r) { return r.json().then(function (j) { return { status: r.status, ok: r.ok, j: j }; }); }); }", { u: D });
  ok(yes.ok && yes.result.status === 200 && yes.result.ok === true && yes.result.j.echoed === "/declared", `a declared fetch returns the server's answer (got ${JSON.stringify(yes).slice(0, 160)})`);
  ok(hits.declared === beforeD + 1, `the server saw exactly one declared request (count ${hits.declared - beforeD})`);
  const no = await run("function extensionMain(i) { return fetch(i.u).then(function (r) { return r.text(); }); }", { u: U });
  ok(no.ok === false && /destination not declared/.test(no.error || ""), `an undeclared fetch is refused by name (got ${JSON.stringify(no).slice(0, 120)})`);
  ok(hits.undeclared === beforeU, `the undeclared address was never requested (count ${hits.undeclared - beforeU})`);
}

server.close();
console.log("\n" + H);
console.log(fails === 0 ? "CHECK-SANDBOX-BOUNDARY: PASS" : `CHECK-SANDBOX-BOUNDARY: FAIL (${fails})`);
console.log(H);
process.exit(fails === 0 ? 0 : 1);
