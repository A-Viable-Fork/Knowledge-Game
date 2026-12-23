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
//   Redirects are followed by the host one hop at a time, each hop only to an address on the same list; a
//   redirect elsewhere, or one a browser will not show, is refused (ef19f2). As fetch does, only 301, 302, 303,
//   307 and 308 are followed, and an Authorization header is dropped on a hop to another origin (ef19f3).
// Contract: runInSandbox(sourceText, input, opts?) -> Promise<{ok:true, result} | {ok:false, error}>.
//   opts is either a bare number (legacy timeoutMs, kept for the one internal caller that still uses
//   it) or {timeoutMs=2000, declaredDestinations=[]}. sourceText must define a top-level function
//   `extensionMain(input) -> output`, sync or Promise-returning (a Promise result is awaited before
//   posting back, since fetch is inherently async); the sandbox calls it once with the given input and
//   returns what it returned/resolved or the error it threw/rejected with.
// Invariant: the worker's global object and its navigator keep only the names in ALLOWED_GLOBALS (and
//   the named refusals in REFUSED_GLOBALS) before any candidate byte runs; anything else, under any
//   name, reads as undefined, and a name that cannot be closed stops the run.
//   The candidate's code runs with no capability this module did not hand it: no import, no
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

// The allowlist: the only names a candidate finds on the worker's global object [ruling: the owner,
// 2026-12-16]. The ECMAScript built-ins a pure function is written with (JSON, Math, Date, the typed
// arrays and the rest of the standard library), text encoding, URL parsing, and timers that take only
// a function. Everything else the global object or anything on its prototype chain carries (up to
// Object.prototype, which every object shares) is removed before any candidate byte runs, whatever its
// name: a browser can add a capability this file has never heard of, and it is closed all the same.
// self and globalThis name the global object itself, and constructor resolves to Object.
export const ALLOWED_GLOBALS = [
  "globalThis", "self", "constructor", "undefined", "NaN", "Infinity",
  "Object", "Function", "Array", "Boolean", "Number", "BigInt", "String", "Symbol", "Date", "RegExp",
  "Promise", "Proxy", "Reflect", "JSON", "Math", "Intl", "Iterator",
  "Error", "AggregateError", "EvalError", "RangeError", "ReferenceError", "SyntaxError", "TypeError", "URIError",
  "Map", "Set", "WeakMap", "WeakSet",
  "ArrayBuffer", "DataView", "Int8Array", "Uint8Array", "Uint8ClampedArray", "Int16Array", "Uint16Array",
  "Int32Array", "Uint32Array", "Float16Array", "Float32Array", "Float64Array", "BigInt64Array", "BigUint64Array",
  "parseInt", "parseFloat", "isNaN", "isFinite", "encodeURI", "encodeURIComponent", "decodeURI", "decodeURIComponent",
  "escape", "unescape", "eval",
  "TextEncoder", "TextDecoder", "URL", "URLSearchParams",
  "setTimeout", "clearTimeout", "setInterval", "clearInterval", "queueMicrotask",
];

// Names that read as a function throwing a named refusal, so a candidate that calls one learns why it
// failed instead of meeting "is not a function": every network primitive and every way to start a
// second worker. fetch is the exception: it is the routed fetch, which reaches only the declared
// destinations, by message, and refuses everything when none are declared.
export const REFUSED_GLOBALS = [
  "fetch", "XMLHttpRequest", "WebSocket", "EventSource", "WebTransport", "importScripts",
  "Worker", "SharedWorker", "BroadcastChannel",
];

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
// Exported for build/check-sandbox-storage.mjs and build/check-sandbox-allowlist.mjs, which run this harness in a worker whose global object
//   they first fill with stand-ins for what a browser worker carries and node:worker_threads lacks.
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
    `  var ALLOWED = ${JSON.stringify(ALLOWED_GLOBALS)};`,
    `  var REFUSED = ${JSON.stringify(REFUSED_GLOBALS)};`,
    "  var makeFunction = g.Function;",
    // Under Node, reading Response loads Node's HTTP client, which then compiles its parser with the
    // global WebAssembly on a later turn; the allowlist removes WebAssembly, so the harness never reads
    // Response there and answers a routed fetch with a plain reply object (status, ok, statusText,
    // headers, text, json, arrayBuffer) built from the host's message. A browser worker keeps its own
    // Response, captured here before the global object is stripped.
    "  var ResponseCtor = isNode ? null : g.Response;",
    "  var Decoder = g.TextDecoder;",
    "  var PromiseCtor = g.Promise;",
    // The harness's own calls never go through Function.prototype.apply or .call, or through an array
    // method, after candidate code exists: a candidate may replace any of them (ef19v, escapes 1, 2 and 4).
    // Reflect.apply and String are captured here, before any candidate byte, and used directly.
    "  var rApply = Reflect.apply;",
    "  var Str = String;",
    "  function listed(list, x) { for (var li = 0; li < list.length; li++) { if (list[li] === x) return true; } return false; }",
    '  var post = port ? (function (pp) { return function (m) { rApply(pp, port, [m]); }; })(port.postMessage) : (function (pm) { return function (m) { rApply(pm, g, [m]); }; })(g.postMessage);',
    "  var listen = port ? function (h) { port.on(\"message\", h); } : (function (add) { return function (h) { rApply(add, g, [\"message\", function (e) { h(e.data); }]); }; })(g.addEventListener);",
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
    "    var u = Str(url);",
    '    if (DECLARED_DESTINATIONS.length === 0) { throw new Error("extension-sandbox: fetch is not available"); }',
    '    if (!listed(DECLARED_DESTINATIONS, u)) { throw new Error("extension-sandbox: destination not declared: " + u); }',
    "    var i = init || {};",
    "    var req = { kind: \"fetch\", id: nextId++, url: u, init: { method: i.method, headers: plainHeaders(i.headers), body: i.body, redirect: i.redirect } };",
    "    return new PromiseCtor(function (resolve, reject) {",
    "      pending[req.id] = { resolve: resolve, reject: reject };",
    "      try { post(req); } catch (e) { delete pending[req.id]; reject(e); }",
    "    });",
    "  }",
    "  function plainReply(m, noBody) {",
    "    var body = noBody || !m.body ? new ArrayBuffer(0) : m.body;",
    "    var list = (m.headers || []).map(function (h) { return [String(h[0]).toLowerCase(), String(h[1])]; });",
    "    function find(k) { k = String(k).toLowerCase(); for (var i = 0; i < list.length; i++) { if (list[i][0] === k) return list[i][1]; } return null; }",
    "    var used = false;",
    '    function take() { if (used) return PromiseCtor.reject(new TypeError("extension-sandbox: body already read")); used = true; return PromiseCtor.resolve(body.slice(0)); }',
    "    var headers = { get: find, has: function (k) { return find(k) !== null; }, forEach: function (fn) { list.forEach(function (h) { fn(h[1], h[0]); }); } };",
    "    return {",
    "      status: m.status, statusText: m.statusText, ok: m.status >= 200 && m.status < 300, headers: headers,",
    "      get bodyUsed() { return used; },",
    "      arrayBuffer: function () { return take(); },",
    "      text: function () { return take().then(function (b) { return new Decoder().decode(b); }); },",
    "      json: function () { return take().then(function (b) { return JSON.parse(new Decoder().decode(b)); }); },",
    "    };",
    "  }",
    "  function answer(m) {",
    "    var p = pending[m.id];",
    "    if (!p) return;",
    "    delete pending[m.id];",
    "    if (!m.ok) { p.reject(new Error(m.error)); return; }",
    "    var noBody = m.status === 101 || m.status === 204 || m.status === 205 || m.status === 304;",
    "    p.resolve(ResponseCtor ? new ResponseCtor(noBody ? null : m.body, { status: m.status, statusText: m.statusText, headers: m.headers }) : plainReply(m, noBody));",
    "  }",
    // strip the global object before any candidate byte exists in this realm. The navigator goes first,
    // property by property, own and inherited, in case some path still hands it out; then every name on
    // the global object and its prototype chain outside the allowlist; then the named refusals.
    "  var objProto = Object.prototype;",
    "  function chainNames(obj) {",
    "    var out = [];",
    "    for (var o = obj; o && o !== objProto; o = Object.getPrototypeOf(o)) {",
    "      var own = Object.getOwnPropertyNames(o);",
    "      for (var k = 0; k < own.length; k++) { if (out.indexOf(own[k]) === -1) out.push(own[k]); }",
    "    }",
    "    return out;",
    "  }",
    "  var nav = g.navigator;",
    '  if (nav && (typeof nav === "object" || typeof nav === "function")) {',
    "    var navNames = chainNames(nav);",
    "    for (var nn = 0; nn < navNames.length; nn++) { if (navNames[nn] !== \"constructor\") { try { pin(nav, navNames[nn], undefined); } catch (e) { void e; } } }",
    "  }",
    "  var names = chainNames(g);",
    "  for (var ni = 0; ni < names.length; ni++) {",
    "    if (ALLOWED.indexOf(names[ni]) === -1 && REFUSED.indexOf(names[ni]) === -1) { try { pin(g, names[ni], undefined); } catch (e) { void e; } }",
    "  }",
    "  for (var d = 0; d < REFUSED.length; d++) { pin(g, REFUSED[d], REFUSED[d] === \"fetch\" ? routedFetch : deny(REFUSED[d])); }",
    // Node's HTTP client keeps its dispatcher on the global object under a registered symbol once
    // Response has been read (as above), and its request() reaches any address. Every symbol-keyed
    // property of the global object and its prototypes but the toStringTag is pinned to undefined, and
    // the dispatcher's name is pinned even where it is not set yet, so a later set cannot bring it back.
    "  for (var so = g; so && so !== objProto; so = Object.getPrototypeOf(so)) {",
    "    var syms = Object.getOwnPropertySymbols(so);",
    "    for (var sy = 0; sy < syms.length; sy++) { if (syms[sy] !== Symbol.toStringTag) { try { pin(g, syms[sy], undefined); } catch (e) { void e; } } }",
    "  }",
    '  try { pin(g, Symbol.for("undici.globalDispatcher.1"), undefined); } catch (e) { void e; }',
    // fail closed: a name outside the allowlist that still reads as something stops the run
    "  var stillOpen = [];",
    "  var after = chainNames(g);",
    "  for (var ai = 0; ai < after.length; ai++) {",
    "    if (ALLOWED.indexOf(after[ai]) !== -1 || REFUSED.indexOf(after[ai]) !== -1) continue;",
    // read each object of the chain by descriptor: a value read through the global object sees the
    // pinned own undefined and misses an accessor left on a prototype (ef19v, escape 3)
    "    for (var co = g; co && co !== objProto; co = Object.getPrototypeOf(co)) {",
    "      var cd; try { cd = Object.getOwnPropertyDescriptor(co, after[ai]); } catch (e) { cd = undefined; }",
    "      if (cd && (cd.get || cd.set || cd.value !== undefined)) { stillOpen.push(after[ai]); break; }",
    "    }",
    "  }",
    // compile the candidate, close code generation, and only then run its top level: top-level code
    // runs when the compiled function is called, and must not find eval or a function constructor open
    "  var built, factory;",
    '  if (stillOpen.length) { built = new Error("extension-sandbox: could not close " + stillOpen.join(", ")); }',
    "  else try {",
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
    "    pin(g, name, function (fn) { if (typeof fn !== \"function\") { throw new Error(\"extension-sandbox: \" + name + \" with a string is not available\"); } return rApply(orig, g, arguments); });",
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
const MAX_REDIRECTS = 20;
const FOLLOWED = [301, 302, 303, 307, 308];
// The headers without Authorization, in the shape they came in: a plain object, or a list of pairs.
function withoutAuthorization(h) {
  if (!h) return h;
  if (Array.isArray(h)) return h.filter((p) => !(Array.isArray(p) && String(p[0]).toLowerCase() === "authorization"));
  const out = {};
  for (const k of Object.keys(h)) if (k.toLowerCase() !== "authorization") out[k] = h[k];
  return out;
}

async function hostFetch(m, declaredDestinations) {
  if (!m || typeof m.url !== "string" || declaredDestinations.indexOf(m.url) === -1) {
    return { kind: "fetch-reply", id: m && m.id, ok: false, error: "extension-sandbox: destination not declared: " + (m && m.url) };
  }
  if (typeof globalThis.fetch !== "function") {
    return { kind: "fetch-reply", id: m.id, ok: false, error: "extension-sandbox: fetch is not available in this environment" };
  }
  try {
    const init = {};
    for (const k of ["method", "headers", "body"]) if (m.init && m.init[k] !== undefined) init[k] = m.init[k];
    const mode = m.init && m.init.redirect !== undefined ? m.init.redirect : "follow";
    // Redirects are never left to fetch: each hop is checked against the declared list, so a declared address
    // cannot hand the request on to one the extension did not declare (ef19f2).
    let url = m.url, res;
    for (let hop = 0; ; hop++) {
      res = await globalThis.fetch(url, { ...init, redirect: "manual" });
      if (res.type === "opaqueredirect") {
        // a browser hides the next address of a manual redirect, so it cannot be checked: refuse it
        return { kind: "fetch-reply", id: m.id, ok: false, error: "extension-sandbox: a redirect could not be checked against the declared destinations" };
      }
      // as fetch does, only these statuses are redirects; a 300 or a 304 with a Location reaches the candidate (ef19f3)
      const location = FOLLOWED.indexOf(res.status) !== -1 ? res.headers.get("location") : null;
      if (location === null || mode === "manual") break;
      if (mode === "error") return { kind: "fetch-reply", id: m.id, ok: false, error: "extension-sandbox: redirected, and redirect is \"error\"" };
      if (hop >= MAX_REDIRECTS) return { kind: "fetch-reply", id: m.id, ok: false, error: "extension-sandbox: too many redirects" };
      let next;
      try { next = new URL(location, url).href; } catch (e) { next = null; }
      if (next === null || declaredDestinations.indexOf(next) === -1) {
        return { kind: "fetch-reply", id: m.id, ok: false, error: "extension-sandbox: redirect to a destination not declared: " + next };
      }
      // as fetch does: 303, and 301 or 302 after a POST, go on as a GET without a body
      if (res.status === 303 || ((res.status === 301 || res.status === 302) && String(init.method || "GET").toUpperCase() === "POST")) {
        if (String(init.method || "GET").toUpperCase() !== "HEAD") init.method = "GET";
        delete init.body;
      }
      // as fetch does, an Authorization header goes no further than the origin it was set for (ef19f3)
      if (new URL(next).origin !== new URL(url).origin) init.headers = withoutAuthorization(init.headers);
      try { await res.arrayBuffer(); } catch (e) { void e; }
      url = next;
    }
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
