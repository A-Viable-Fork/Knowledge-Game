#!/usr/bin/env node
// Role: the Trellising desk's local server. Serves the desk page and runs Trellising commands for
//   it, so the person at the desk acts through exactly the command set an agent uses from the shell.
// Contract: `node trellising/desk/serve.mjs --paper <dir> --clones race=<path>[,...] [--actor author]
//   [--actor-id <name>] [--port 4170]`. GET / serves the page; GET /commands lists the command table and the build (this checkout's commit);
//   POST /run with {command, args} runs `cli.mjs` once and answers its JSON. --clones is added to any
//   command that takes it and was not given one.
// Invariant: binds 127.0.0.1 only and answers only requests whose Host is that address or localhost
//   (no DNS rebinding) and whose POST body is JSON; it runs no command outside the CLI's table, and
//   every permission decision stays in the CLI, so the desk can do nothing the actor could not do
//   from the shell.
"use strict";
import { createServer } from "node:http";
import { readFileSync, existsSync } from "node:fs";
import { execFile, execFileSync } from "node:child_process";
import { dirname, join, resolve, extname } from "node:path";
import { fileURLToPath } from "node:url";
import { COMMANDS } from "../cli.mjs";

const HERE = dirname(fileURLToPath(import.meta.url));
const ROOT = resolve(HERE, "..", "..");
const CLI = resolve(HERE, "..", "cli.mjs");

// files the page may load, and nothing else: the desk, the shared tokens and the design contract
const STATIC = {
  "/": join(HERE, "index.html"),
  "/desk.js": join(HERE, "desk.js"),
  "/desk.css": join(HERE, "desk.css"),
  "/views.js": join(HERE, "views.js"),
  "/tokens.css": join(ROOT, "app", "style.css"),
  "/design-contract.js": join(ROOT, "api", "design-contract.js"),
  "/periphery/ui-notes.js": join(ROOT, "periphery", "ui-notes.js"),
  "/api/ui-notes.js": join(ROOT, "api", "ui-notes.js"),
};
// the build a note names: this checkout's commit, read once at start
const BUILD = (() => { try { return execFileSync("git", ["-C", ROOT, "rev-parse", "--short=12", "HEAD"], { encoding: "utf8", stdio: ["ignore", "pipe", "ignore"] }).trim(); } catch { return null; } })();
const TYPES = { ".html": "text/html; charset=utf-8", ".js": "text/javascript; charset=utf-8", ".css": "text/css; charset=utf-8" };

export function parseFlags(argv) {
  const f = {};
  for (let i = 0; i < argv.length; i++) if (argv[i].startsWith("--")) f[argv[i].slice(2)] = argv[i + 1] !== undefined && !argv[i + 1].startsWith("--") ? argv[++i] : true;
  return f;
}

export function runCommand({ paper, clones, actor, actorId }, command, args = {}) {
  return new Promise((done) => {
    if (!Object.prototype.hasOwnProperty.call(COMMANDS, command)) return done({ status: 400, body: { ok: false, command, error: `unknown command ${command}` } });
    const a = { ...args };
    for (const k of ["paper", "actor", "actor-id", "json", "stdin"]) delete a[k];
    if (clones && "clones" in COMMANDS[command].args && a.clones === undefined) a.clones = clones;
    const argv = [CLI, ...command.split("."), "--paper", paper, "--actor", actor, "--actor-id", actorId, "--stdin"];
    const child = execFile(process.execPath, argv, { encoding: "utf8", maxBuffer: 64 * 1024 * 1024 }, (err, stdout) => {
      let body;
      try { body = JSON.parse(stdout); } catch { body = { ok: false, command, error: `the command printed no JSON${err ? `: ${err.message}` : ""}` }; }
      done({ status: 200, body });
    });
    child.stdin.end(JSON.stringify(a));
  });
}

export function makeServer(cfg) {
  return createServer((req, res) => {
    const send = (status, type, body) => { res.writeHead(status, { "content-type": type, "cache-control": "no-store", "x-content-type-options": "nosniff" }); res.end(body); };
    const host = String(req.headers.host || "").replace(/:\d+$/, "");
    if (host !== "127.0.0.1" && host !== "localhost") return send(403, "text/plain", "the desk answers only on this machine");
    const url = new URL(req.url, "http://127.0.0.1");
    if (req.method === "GET" && STATIC[url.pathname]) {
      const f = STATIC[url.pathname];
      if (!existsSync(f)) return send(404, "text/plain", "not found");
      return send(200, TYPES[extname(f)] || "application/octet-stream", readFileSync(f));
    }
    if (req.method === "GET" && url.pathname === "/commands") return send(200, "application/json", JSON.stringify({ actor: cfg.actor, build: BUILD, commands: COMMANDS }));
    if (req.method === "POST" && url.pathname === "/run") {
      if (!/^application\/json\b/.test(String(req.headers["content-type"] || ""))) return send(415, "text/plain", "POST JSON");
      let raw = "";
      req.on("data", (c) => { raw += c; if (raw.length > 32 * 1024 * 1024) req.destroy(); });
      req.on("end", async () => {
        let msg;
        try { msg = JSON.parse(raw); } catch { return send(400, "application/json", JSON.stringify({ ok: false, error: "body is not JSON" })); }
        const r = await runCommand(cfg, String(msg.command || ""), msg.args && typeof msg.args === "object" ? msg.args : {});
        send(r.status, "application/json", JSON.stringify(r.body));
      });
      return;
    }
    send(404, "text/plain", "not found");
  });
}

if (process.argv[1] && resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  const f = parseFlags(process.argv.slice(2));
  const cfg = {
    paper: resolve(typeof f.paper === "string" ? f.paper : "."),
    clones: typeof f.clones === "string" ? f.clones.split(",").map((s) => { const i = s.indexOf("="); return `${s.slice(0, i)}=${resolve(s.slice(i + 1))}`; }).join(",") : undefined,
    actor: typeof f.actor === "string" ? f.actor : "author",
    actorId: typeof f["actor-id"] === "string" ? f["actor-id"] : (typeof f.actor === "string" ? f.actor : "author"),
  };
  const port = f.port === undefined ? 4170 : Number(f.port);
  makeServer(cfg).listen(port, "127.0.0.1", function () {
    process.stdout.write(`Trellising desk for ${cfg.paper} as ${cfg.actor}: http://127.0.0.1:${this.address().port}/\n`);
  });
}
