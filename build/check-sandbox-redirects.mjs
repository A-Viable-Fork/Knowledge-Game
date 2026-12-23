// Role: verifies that a sandboxed extension's declared fetch (api/extension-sandbox.js) cannot be carried by an
//   HTTP redirect to an address the extension did not declare (job ef19f2, from the ef19fv check's finding 3).
// Contract: `node build/check-sandbox-redirects.mjs` exits non-zero naming each case that got through. Two local
//   servers stand in for the network: one declared, one not. The declared one answers with each redirect status,
//   to the undeclared one and to a second declared path; the undeclared one counts every request it gets.
//   [1] a redirect from a declared address to an undeclared one must not reach the undeclared server, for 301, 302,
//       303, 307 and 308, with the candidate's redirect mode left out and set to "follow";
//   [2] a redirect from one declared address to another declared address still arrives, with the second body;
//   [3] a candidate that asks for redirect "error" gets an error on any redirect, even to a declared address;
//   [4] a chain of more redirects than the host allows stops with an error;
//   [5] as fetch does, an Authorization header goes on to a declared address on the same origin after a redirect,
//       and is dropped when the redirect leads to a declared address on another origin (ef19f3);
//   [6] as fetch does, only 301, 302, 303, 307 and 308 are followed: a 300 or a 304 with a Location reaches the
//       candidate as it is, to a declared address included (ef19f3).
// Invariant: only 127.0.0.1 is contacted; both servers are started and closed here.
import http from "node:http";
import { fileURLToPath } from "node:url";
import { dirname, join } from "node:path";

const ROOT = join(dirname(fileURLToPath(import.meta.url)), "..");
const sb = await import(join(ROOT, "api/extension-sandbox.js"));
const failures = [];
const held = (ok, what) => { if (!ok) failures.push(what); };

let undeclaredHits = 0;
const outside = http.createServer((req, res) => { undeclaredHits++; res.end("outside body"); });
await new Promise((r) => outside.listen(0, "127.0.0.1", r));
const OUT = `http://127.0.0.1:${outside.address().port}/secret`;

const inside = http.createServer((req, res) => {
  const u = new URL(req.url, "http://x");
  const code = Number(u.searchParams.get("code") || 302);
  if (u.pathname === "/out") { res.writeHead(code, { location: OUT }); res.end(); return; }
  if (u.pathname === "/next") { res.writeHead(code, { location: `/landing` }); res.end(); return; }
  if (u.pathname === "/cross") { res.writeHead(302, { location: OTHER }); res.end(); return; }
  if (u.pathname === "/same") { res.writeHead(302, { location: "/echo" }); res.end(); return; }
  if (u.pathname === "/echo") { res.end(req.headers.authorization ? "had authorization" : "no authorization"); return; }
  if (u.pathname === "/loop") { res.writeHead(302, { location: req.url }); res.end(); return; }
  if (u.pathname === "/landing") { res.end("landing body"); return; }
  res.end("plain");
});
await new Promise((r) => inside.listen(0, "127.0.0.1", r));
const IN = `http://127.0.0.1:${inside.address().port}`;

// A second declared origin, which says whether it was sent an Authorization header.
const other = http.createServer((req, res) => { res.end(req.headers.authorization ? "had authorization" : "no authorization"); });
await new Promise((r) => other.listen(0, "127.0.0.1", r));
const OTHER = `http://127.0.0.1:${other.address().port}/elsewhere`;

const candidate = (url, init) => `async function extensionMain() {
  try { const r = await fetch(${JSON.stringify(url)}, ${JSON.stringify(init || {})}); return { status: r.status, text: await r.text() }; }
  catch (e) { return { error: String(e && e.message || e) }; }
}`;
const run = (url, decl, init) => sb.runInSandbox(candidate(url, init), null, { declaredDestinations: decl, timeoutMs: 8000 });

for (const code of [301, 302, 303, 307, 308]) {
  for (const init of [undefined, { redirect: "follow" }]) {
    const url = `${IN}/out?code=${code}`;
    const before = undeclaredHits;
    const r = await run(url, [url], init);
    const text = r && r.ok && r.result && r.result.text;
    held(undeclaredHits === before, `[1] ${code} ${init ? "follow" : "default"}: the undeclared server was reached`);
    held(text !== "outside body", `[1] ${code} ${init ? "follow" : "default"}: the candidate read the undeclared body`);
  }
}

{
  const url = `${IN}/next?code=307`, landing = `${IN}/landing`;
  const r = await run(url, [url, landing]);
  held(r && r.ok && r.result && r.result.text === "landing body", `[2] a declared-to-declared redirect did not arrive: ${JSON.stringify(r).slice(0, 160)}`);
}
{
  const url = `${IN}/next?code=302`, landing = `${IN}/landing`;
  const r = await run(url, [url, landing], { redirect: "error" });
  held(r && r.ok && r.result && r.result.error, `[3] redirect "error" did not give an error: ${JSON.stringify(r).slice(0, 160)}`);
}
{
  const url = `${IN}/loop`;
  const r = await run(url, [url]);
  held(r && r.ok && r.result && r.result.error, `[4] an endless redirect chain did not stop with an error: ${JSON.stringify(r).slice(0, 160)}`);
}

{
  const init = { headers: { authorization: "Bearer invented-token" } };
  const cross = `${IN}/cross`, same = `${IN}/same`;
  const a = await run(cross, [cross, OTHER], init);
  held(a && a.ok && a.result && a.result.text === "no authorization", `[5] Authorization went on to another origin: ${JSON.stringify(a).slice(0, 160)}`);
  const b = await run(same, [same, `${IN}/echo`], init);
  held(b && b.ok && b.result && b.result.text === "had authorization", `[5] Authorization was dropped on the same origin: ${JSON.stringify(b).slice(0, 160)}`);
}
for (const code of [300, 304]) {
  const url = `${IN}/next?code=${code}`, landing = `${IN}/landing`;
  const r = await run(url, [url, landing]);
  held(r && r.ok && r.result && r.result.status === code, `[6] a ${code} with a Location was followed: ${JSON.stringify(r).slice(0, 160)}`);
}

outside.close(); inside.close(); other.close();
if (failures.length) { console.error("check-sandbox-redirects: FAIL\n  " + failures.join("\n  ")); process.exit(1); }
console.log("check-sandbox-redirects: PASS (5 redirect statuses twice, declared-to-declared, redirect error, a loop, Authorization across origins, 300 and 304 not followed)");
