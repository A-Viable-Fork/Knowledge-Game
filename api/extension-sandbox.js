// Role: the extension sandbox (spec Section 6, capability-scoped network as of Phase KG-9). Runs an
//   extension's source in an isolated worker (a browser Worker in-page; node:worker_threads under
//   Node, for build/check-extension-seam.mjs, build/check-assistant.mjs, and this module's own
//   conformance probes), denying DOM (a worker's global scope has no document at all, so this is
//   structural, not policed by this module) and denying XMLHttpRequest/WebSocket/importScripts
//   unconditionally. Network access through fetch is capability-scoped: a candidate with no declared
//   destinations gets the original, fully-denying fetch; a candidate with declared destinations gets a
//   fetch that only ever reaches an exact string match against that list, everything else refused by
//   name before any real network attempt, and a matched call proceeds through the environment's own
//   real fetch (no second implementation of HTTP here).
// Contract: runInSandbox(sourceText, input, opts?) -> Promise<{ok:true, result} | {ok:false, error}>.
//   opts is either a bare number (legacy timeoutMs, kept for the one internal caller that still uses
//   it) or {timeoutMs=2000, declaredDestinations=[]}. sourceText must define a top-level function
//   `extensionMain(input) -> output`, sync or Promise-returning (a Promise result is awaited before
//   posting back, since fetch is inherently async); the sandbox calls it once with the given input and
//   returns what it returned/resolved or the error it threw/rejected with.
// Invariant: the candidate's code runs with no capability this module did not hand it: no import, no
//   DOM, no stored data of the page (its databases, caches, storage manager, web storage and the like),
//   no access to anything outside the one input value passed to extensionMain, no reference back
//   into the host's own memory (structured-clone through postMessage only), and no network destination
//   outside its own declared list (the empty list by default). A declared destination is an exact
//   string; there is no prefix, host-only, or wildcard match anywhere in this file.
// Governs: claim-20: this module is the structural half of "cannot execute outside its sandbox, or
//   beyond its own declared destinations"; the candidate cannot reach DOM, host memory, or an
//   undeclared destination regardless of what api/extension.js decides about its conformance.
"use strict";

function normalizeOpts(opts) {
  if (typeof opts === "number") return { timeoutMs: opts, declaredDestinations: [] };
  const o = opts || {};
  return { timeoutMs: o.timeoutMs || 2000, declaredDestinations: o.declaredDestinations || [] };
}

// The names a candidate must never reach, whatever the environment: every network primitive, every way
// to start a second worker (whose fresh global would carry a real fetch), and under Node the module
// system and the process object. Node's Buffer stays: it carries no capability, and Node's own
// Response needs it to build the reply a routed fetch returns. Each is removed from the global object and from every prototype on
// its chain, then pinned on the global as a non-configurable denial, so deleting the denial cannot
// uncover an inherited original.
const DENIED_GLOBALS = [
  "fetch", "XMLHttpRequest", "WebSocket", "EventSource", "WebTransport", "importScripts",
  "Worker", "SharedWorker", "BroadcastChannel", "process", "require", "module",
];

// The names that hold or open stored data, on a worker's (or a page's) global object and on its
// navigator: the page's databases, its HTTP caches, the storage manager (and the origin private file
// system behind it), web storage, the cookie store, the old file system and database entry points, and
// the file pickers. A candidate shares the page's origin, so any of them would read what the page stored
// [ruling: the owner, 2026-12-16]. Each is pinned to undefined, so feature detection reads "absent".
const DENIED_STORAGE = [
  "indexedDB", "caches", "localStorage", "sessionStorage", "cookieStore", "openDatabase",
  "requestFileSystem", "webkitRequestFileSystem", "webkitRequestFileSystemSync",
  "showOpenFilePicker", "showSaveFilePicker", "showDirectoryPicker",
];
const DENIED_NAVIGATOR = ["storage", "storageBuckets"];

// The source of the worker. It is a harness first and the candidate second, and the two never share a
// scope: the harness captures what it needs (the message port, the module hooks, the code generator),
// strips the global object, and only then builds the candidate with the Function constructor, whose
// body sees the global object and nothing else. So no harness variable (the port, a saved fetch) is
// reachable from candidate code by name, and the global object no longer holds a real fetch, require or
// process to recover. A declared fetch leaves the worker as a message: the harness checks the exact
// destination list, posts {kind:"fetch"} to the host, and the host checks the list again and does the
// real call (runInSandbox below). Code generation from strings is then closed to the candidate (eval,
// every function constructor, string timers), because a string could carry a dynamic import(); the
// keyword itself is refused before the worker starts (IMPORT_TOKEN), and under a Node that has
// module.registerHooks (22.15 and later) a module resolve hook refuses every specifier as a second wall.
// Governs: claim-20: the worker holds no real network primitive at all; the only path to the network
//   is a message the host checks against the exact declared list.
// Exported for build/check-sandbox-storage.mjs, which runs this harness in a worker whose global object
//   it first fills with stand-ins for a browser's storage, since node:worker_threads has none.
export function guardedSource(sourceText, declaredDestinations) {
  const destinationsLiteral = JSON.stringify(declaredDestinations || []);
  return [
    '"use strict";',
    "(function () {",
    '  var g = (typeof self !== "undefined") ? self : globalThis;',
    '  var isNode = typeof require === "function" && typeof process === "object";',
    '  var port = isNode ? require("worker_threads").parentPort : null;',
    "  if (isNode) {",
    '    var nodeModule = require("node:module");',
    // a second wall where this Node has it (22.15 and later); the first is the import-token refusal plus
    // the closed code generation below, which hold on every Node and in a browser
    '    if (typeof nodeModule.registerHooks === "function") { nodeModule.registerHooks({ resolve: function () { throw new Error("extension-sandbox: import is not available"); } }); }',
    "  }",
    `  var DECLARED_DESTINATIONS = ${destinationsLiteral};`,
    `  var DENIED = ${JSON.stringify(DENIED_GLOBALS)};`,
    `  var DENIED_STORAGE = ${JSON.stringify(DENIED_STORAGE)};`,
    `  var DENIED_NAVIGATOR = ${JSON.stringify(DENIED_NAVIGATOR)};`,
    "  var makeFunction = g.Function;",
    "  var ResponseCtor = g.Response;",
    "  var PromiseCtor = g.Promise;",
    '  var post = port ? function (m) { port.postMessage(m); } : (function (pm) { return function (m) { pm.call(g, m); }; })(g.postMessage);',
    "  var listen = port ? function (h) { port.on(\"message\", h); } : (function (add) { return function (h) { add.call(g, \"message\", function (e) { h(e.data); }); }; })(g.addEventListener);",
    "  var pending = {};",
    "  var nextId = 1;",
    "  function deny(name) { return function () { throw new Error(\"extension-sandbox: \" + name + \" is not available\"); }; }",
    "  function pin(obj, name, value) {",
    "    for (var o = obj; o; o = Object.getPrototypeOf(o)) {",
    "      if (Object.prototype.hasOwnProperty.call(o, name)) {",
    "        try { delete o[name]; } catch (e) { void e; }",
    "        if (Object.prototype.hasOwnProperty.call(o, name)) {",
    "          try { Object.defineProperty(o, name, { value: value, writable: false, configurable: false }); } catch (e) { void e; }",
    "        }",
    "      }",
    "    }",
    "    Object.defineProperty(obj, name, { value: value, writable: false, configurable: false, enumerable: false });",
    "  }",
    "  function plainHeaders(h) {",
    "    if (!h) return undefined;",
    '    if (typeof h.forEach === "function" && !Array.isArray(h)) { var out = {}; h.forEach(function (v, k) { out[k] = v; }); return out; }',
    "    return h;",
    "  }",
    "  function routedFetch(url, init) {",
    "    var u = String(url);",
    '    if (DECLARED_DESTINATIONS.length === 0) { throw new Error("extension-sandbox: fetch is not available"); }',
    '    if (DECLARED_DESTINATIONS.indexOf(u) === -1) { throw new Error("extension-sandbox: destination not declared: " + u); }',
    "    var i = init || {};",
    "    var req = { kind: \"fetch\", id: nextId++, url: u, init: { method: i.method, headers: plainHeaders(i.headers), body: i.body, redirect: i.redirect } };",
    "    return new PromiseCtor(function (resolve, reject) {",
    "      pending[req.id] = { resolve: resolve, reject: reject };",
    "      try { post(req); } catch (e) { delete pending[req.id]; reject(e); }",
    "    });",
    "  }",
    "  function answer(m) {",
    "    var p = pending[m.id];",
    "    if (!p) return;",
    "    delete pending[m.id];",
    "    if (!m.ok) { p.reject(new Error(m.error)); return; }",
    "    var noBody = m.status === 101 || m.status === 204 || m.status === 205 || m.status === 304;",
    "    p.resolve(new ResponseCtor(noBody ? null : m.body, { status: m.status, statusText: m.statusText, headers: m.headers }));",
    "  }",
    // strip the global object before any candidate byte exists in this realm
    "  for (var d = 0; d < DENIED.length; d++) { pin(g, DENIED[d], DENIED[d] === \"fetch\" ? routedFetch : (DENIED[d] === \"process\" || DENIED[d] === \"require\" || DENIED[d] === \"module\") ? undefined : deny(DENIED[d])); }",
    "  for (var st = 0; st < DENIED_STORAGE.length; st++) { pin(g, DENIED_STORAGE[st], undefined); }",
    "  var nav = g.navigator;",
    '  if (nav && (typeof nav === "object" || typeof nav === "function")) { for (var sn = 0; sn < DENIED_NAVIGATOR.length; sn++) { try { pin(nav, DENIED_NAVIGATOR[sn], undefined); } catch (e) { void e; } } }',
    // Node's HTTP client keeps its dispatcher on the global object under a registered symbol once
    // Response has been read (as above), and its request() reaches any address. Every symbol-keyed
    // property of the global object but its toStringTag is pinned to undefined, and the dispatcher's
    // name is pinned even where it is not set yet, so a later set cannot bring it back.
    '  var syms = Object.getOwnPropertySymbols(g);',
    "  for (var sy = 0; sy < syms.length; sy++) { if (syms[sy] !== Symbol.toStringTag) { try { pin(g, syms[sy], undefined); } catch (e) { void e; } } }",
    '  try { pin(g, Symbol.for("undici.globalDispatcher.1"), undefined); } catch (e) { void e; }',
    // compile the candidate, close code generation, and only then run its top level: top-level code
    // runs when the compiled function is called, and must not find eval or a function constructor open
    "  var built, factory;",
    "  try {",
    '    factory = makeFunction(\'"use strict";\\n\' + ' + JSON.stringify(sourceText) + ' + \'\\n;return typeof extensionMain === "function" ? extensionMain : undefined;\');',
    "  } catch (err) { built = err; }",
    // close code generation from strings; the harness already holds its one generated function
    "  var noCodegen = deny(\"code generation from strings\");",
    "  pin(g, \"eval\", noCodegen);",
    "  pin(g, \"Function\", noCodegen);",
    "  [function () {}, async function () {}, function* () {}, async function* () {}].forEach(function (f) {",
    "    var proto = Object.getPrototypeOf(f);",
    "    try { Object.defineProperty(proto, \"constructor\", { value: noCodegen, writable: false, configurable: false }); } catch (e) { void e; }",
    "  });",
    "  [\"setTimeout\", \"setInterval\"].forEach(function (name) {",
    "    var orig = g[name];",
    "    if (typeof orig !== \"function\") return;",
    "    pin(g, name, function (fn) { if (typeof fn !== \"function\") { throw new Error(\"extension-sandbox: \" + name + \" with a string is not available\"); } return orig.apply(g, arguments); });",
    "  });",
    "  if (factory) { try { built = factory(); } catch (err) { built = err; } }",
    "  listen(function (data) {",
    "    if (data && data.kind === \"fetch-reply\") { answer(data); return; }",
    "    if (!data || data.kind !== \"input\") return;",
    "    try {",
    "      if (built instanceof Error) throw built;",
    '      if (typeof built !== "function") throw new Error("extensionMain is not defined");',
    "      var out = built(data.input);",
    '      if (out && typeof out.then === "function") {',
    "        out.then(",
    "          function (result) { post({ ok: true, result: result }); },",
    "          function (err) { post({ ok: false, error: String((err && err.message) || err) }); }",
    "        );",
    "      } else {",
    "        post({ ok: true, result: out });",
    "      }",
    "    } catch (err) {",
    "      post({ ok: false, error: String((err && err.message) || err) });",
    "    }",
    "  });",
    "})();",
  ].join("\n");
}

// The keyword `import` anywhere in a candidate's source, comments and strings included. A dynamic
// import() is syntax, so no global can be removed to stop it, and a browser Worker would fetch any
// address it names. The worker also closes every way to build code from a string, so refusing the
// token here closes import() as far as this module can see. A candidate that merely mentions the
// word is refused too; that is the price of a check that needs no parser.
const IMPORT_TOKEN = /\bimport\b/;

// The host half of a routed fetch: the exact list again (a message can come from candidate code as
// well as from the harness), then the environment's own fetch, with the reply sent back as plain data.
async function hostFetch(m, declaredDestinations) {
  if (!m || typeof m.url !== "string" || declaredDestinations.indexOf(m.url) === -1) {
    return { kind: "fetch-reply", id: m && m.id, ok: false, error: "extension-sandbox: destination not declared: " + (m && m.url) };
  }
  if (typeof globalThis.fetch !== "function") {
    return { kind: "fetch-reply", id: m.id, ok: false, error: "extension-sandbox: fetch is not available in this environment" };
  }
  try {
    const init = {};
    for (const k of ["method", "headers", "body", "redirect"]) if (m.init && m.init[k] !== undefined) init[k] = m.init[k];
    const res = await globalThis.fetch(m.url, init);
    const headers = [];
    res.headers.forEach((v, k) => headers.push([k, v]));
    const body = await res.arrayBuffer();
    return { kind: "fetch-reply", id: m.id, ok: true, status: res.status, statusText: res.statusText, headers, body };
  } catch (e) {
    return { kind: "fetch-reply", id: m.id, ok: false, error: String((e && e.message) || e) };
  }
}

export function runInSandbox(sourceText, input, opts) {
  const { timeoutMs, declaredDestinations } = normalizeOpts(opts);
  if (IMPORT_TOKEN.test(String(sourceText))) {
    return Promise.resolve({ ok: false, error: "extension-sandbox: import is not available" });
  }
  const wrapped = guardedSource(sourceText, declaredDestinations);
  const timeout = timeoutMs;
  return new Promise((resolve) => {
    let settled = false;
    let worker = null;
    let objectUrl = null;
    const finish = (value) => {
      if (settled) return;
      settled = true;
      clearTimeout(timer);
      if (objectUrl) { try { URL.revokeObjectURL(objectUrl); } catch (e) { void e; } }
      try { if (worker && worker.terminate) worker.terminate(); } catch (e) { void e; }
      resolve(value);
    };
    const timer = setTimeout(() => finish({ ok: false, error: "extension-sandbox: timed out" }), timeout);
    // every message is either a routed fetch (answered, never trusted) or the result
    const onWorkerMessage = (m) => {
      if (m && m.kind === "fetch") {
        hostFetch(m, declaredDestinations).then((reply) => {
          if (settled) return;
          try { worker.postMessage(reply, reply.body ? [reply.body] : []); } catch (e) { void e; }
        });
        return;
      }
      finish(m);
    };

    if (typeof Worker !== "undefined") {
      try {
        const blob = new Blob([wrapped], { type: "application/javascript" });
        objectUrl = URL.createObjectURL(blob);
        worker = new Worker(objectUrl);
      } catch (e) {
        finish({ ok: false, error: "extension-sandbox: could not start worker: " + e.message });
        return;
      }
      worker.onmessage = (e) => onWorkerMessage(e.data);
      worker.onerror = (e) => finish({ ok: false, error: "extension-sandbox: " + e.message });
      worker.postMessage({ kind: "input", input });
    } else {
      import("node:worker_threads")
        .then(({ Worker: NodeWorker }) => {
          worker = new NodeWorker(wrapped, { eval: true });
          worker.on("message", onWorkerMessage);
          worker.on("error", (e) => finish({ ok: false, error: "extension-sandbox: " + e.message }));
          worker.postMessage({ kind: "input", input });
        })
        .catch((e) => finish({ ok: false, error: "extension-sandbox: no worker implementation available: " + e.message }));
    }
  });
}
