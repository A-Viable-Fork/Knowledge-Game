// Role: verifies the readiness frontier on the graph object (KG-GRAPH). A gap is on the frontier when
//   its support cone holds no other open gap, so it can be worked now. Exercises api/frontier.js's
//   frontierGaps directly, periphery/graph-screen.js's buildGraphView (the DOM-free resolution the
//   render path uses) and renderGraphScreen (under a minimal stub document) over invented graphs
//   written inside this file, and confirms the screen computes no frontier of its own.
// Contract: `node build/check-frontier.mjs` exits non-zero on any violation, naming it.
// Invariant: read-only. Every fixture here is an invented graph and says so; no community snapshot is
//   read. The open gaps come only from ctx.gaps() and ctx.characterizedGaps(), the stubs of the
//   membrane reads the app passes in (periphery/app.js loadGraphScreen), so the check also confirms
//   the screen derives no gap of its own from the grades it is shown.
"use strict";
import { readFileSync, existsSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { dirname, join, resolve } from "node:path";

const ROOT = resolve(dirname(fileURLToPath(import.meta.url)), "..");
let fails = 0;
const ok = (c, m) => { console.log(`${c ? "  ok  " : " FAIL "} ${m}`); if (!c) fails++; };
const H = "=".repeat(80);
console.log(H); console.log("CHECK-FRONTIER: open gaps whose support cone holds no other open gap"); console.log(H);

// a minimal stub document: enough element surface for renderGraphScreen and renderHelpAsterisk to run,
// so the check can read the classes the render path actually writes.
class StubNode {
  constructor(tag) { this.tag = tag; this.attrs = {}; this.children = []; this.className = ""; this.hidden = false; this._text = ""; }
  setAttribute(k, v) { this.attrs[k] = String(v); if (k === "class") this.className = String(v); }
  getAttribute(k) { return k in this.attrs ? this.attrs[k] : null; }
  appendChild(c) { this.children.push(c); return c; }
  addEventListener() {}
  set innerHTML(_) { this.children = []; }
  get innerHTML() { return ""; }
  set textContent(t) { this._text = String(t); this.children = []; }
  get textContent() { return this._text + this.children.map((c) => c.textContent).join(""); }
}
globalThis.document = {
  createElement: (t) => new StubNode(t),
  createElementNS: (_ns, t) => new StubNode(t),
  createTextNode: (t) => { const n = new StubNode("#text"); n.textContent = t; return n; },
};
const classOf = (n) => n.attrs.class || n.className || "";
function walk(n, f) { f(n); for (const c of n.children || []) walk(c, f); }

const { glossary } = await import(join(ROOT, "vendor", "kernel", "schema", "glossary.mjs"));
const { buildGraphView, renderGraphScreen } = await import(join(ROOT, "periphery", "graph-screen.js"));

// invented claims and links: each fixture is a toy graph with made-up identities, no real community.
const claim = (identity) => ({ identity, kind: "observation", statement: `invented claim ${identity}`, declared_grade: "asserted", earned_grade: "asserted" });
const supports = (from, to) => ({ from_identity: from, to_identity: to, link_kind: "supports" });
function ctxOf({ ids, links, gaps, terminals, focus }) {
  const entries = ids.map(claim);
  return {
    graph: { entries, links },
    focus: focus || null,
    read: () => entries.map((e) => ({ ...e })),
    gaps: () => gaps.map((identity) => ({ identity, statement: `invented claim ${identity}`, kind: "decay" })),
    characterizedGaps: () => terminals.map((identity) => ({ identity, statement: `invented claim ${identity}` })),
    reconciliations: () => [],
    glossary: () => glossary(),
  };
}
const byId = (view) => new Map(view.nodes.map((n) => [n.id, n]));

// =====================================================================================
console.log("\n[1] a gap behind another open gap is not frontier; the gap it waits on is");
// invented chain: c-top (gap) <- c-mid (gap) <- c-base (no gap)
const chain = ctxOf({ ids: ["c-top", "c-mid", "c-base"], links: [supports("c-mid", "c-top"), supports("c-base", "c-mid")], gaps: ["c-top", "c-mid"], terminals: [] });
const chainView = byId(buildGraphView(chain));
ok(chainView.get("c-top") && chainView.get("c-top").frontier === false, "c-top, whose cone holds the open gap c-mid, is not frontier");
ok(chainView.get("c-mid") && chainView.get("c-mid").frontier === true, "c-mid, whose cone holds only c-base (no gap), is frontier");
ok(chainView.get("c-base") && chainView.get("c-base").frontier === false, "c-base, which is no gap, is never frontier");

// =====================================================================================
console.log("\n[2] a gap whose cone is fully discharged is frontier");
// invented fan: d-goal (gap) <- d-left, d-right; d-right <- d-deep; none of the supports is a gap
const fan = ctxOf({ ids: ["d-goal", "d-left", "d-right", "d-deep"], links: [supports("d-left", "d-goal"), supports("d-right", "d-goal"), supports("d-deep", "d-right")], gaps: ["d-goal"], terminals: [] });
const fanView = byId(buildGraphView(fan));
ok(fanView.get("d-goal") && fanView.get("d-goal").frontier === true, "d-goal, whose whole cone (d-left, d-right, d-deep) holds no open gap, is frontier");
ok(["d-left", "d-right", "d-deep"].every((id) => fanView.get(id).frontier === false), "no discharged support is marked frontier");
const lone = byId(buildGraphView(ctxOf({ ids: ["e-lone"], links: [], gaps: ["e-lone"], terminals: [] })));
ok(lone.get("e-lone") && lone.get("e-lone").frontier === true, "a gap with an empty cone is frontier");

// =====================================================================================
console.log("\n[3] a terminal (characterized gap) keeps its terminal reading and counts as an open gap");
// invented: t-claim (gap) <- t-leaf (terminal); t-blocked (terminal) <- t-under (gap)
const term = ctxOf({ ids: ["t-claim", "t-leaf", "t-blocked", "t-under"], links: [supports("t-leaf", "t-claim"), supports("t-under", "t-blocked")], gaps: ["t-claim", "t-under"], terminals: ["t-leaf", "t-blocked"] });
const termView = byId(buildGraphView(term));
ok(termView.get("t-leaf").terminal === true && termView.get("t-blocked").terminal === true, "terminals still carry terminal: true, read from characterizedGaps()");
ok(termView.get("t-claim").frontier === false, "t-claim, whose cone holds the terminal t-leaf, is not frontier");
ok(termView.get("t-leaf").frontier === true, "t-leaf, a terminal whose cone is empty, is frontier");
ok(termView.get("t-blocked").frontier === false, "t-blocked, a terminal whose cone holds the open gap t-under, is not frontier");
ok(termView.get("t-under").frontier === true, "t-under, with an empty cone, is frontier");

// =====================================================================================
console.log("\n[4] membrane: frontier follows only the gaps the API reports");
const noGaps = byId(buildGraphView(ctxOf({ ids: ["c-top", "c-mid", "c-base"], links: chain.graph.links, gaps: [], terminals: [] })));
ok([...noGaps.values()].every((n) => n.frontier === false), "with gaps() and characterizedGaps() empty, no node is frontier (the screen invents no gap)");
const regraded = ctxOf({ ids: ["c-top", "c-mid", "c-base"], links: chain.graph.links, gaps: ["c-top", "c-mid"], terminals: [] });
regraded.read = () => regraded.graph.entries.map((e) => ({ ...e, declared_grade: "established", earned_grade: "ungraded" }));
const regradedView = byId(buildGraphView(regraded));
ok(["c-top", "c-mid", "c-base"].every((id) => regradedView.get(id).frontier === chainView.get(id).frontier), "changing the grades read() shows, with gaps() unchanged, moves no frontier mark");

// =====================================================================================
console.log("\n[5] focus: a focused cone marks the same frontier as the overview");
const focused = byId(buildGraphView({ ...chain, focus: "c-top" }));
ok(["c-top", "c-mid", "c-base"].every((id) => focused.get(id) && focused.get(id).frontier === chainView.get(id).frontier), "focus on c-top marks c-mid frontier and c-top not, as the overview does");

// =====================================================================================
console.log("\n[6] determinism: two builds of the same view are identical");
ok(JSON.stringify(buildGraphView(term)) === JSON.stringify(buildGraphView(term)), "buildGraphView over the same ctx yields identical JSON twice");

// =====================================================================================
console.log("\n[7] render: frontier nodes carry their own class and mark; no other node does");
const root = new StubNode("div");
renderGraphScreen(root, term);
const rendered = new Map();
walk(root, (n) => { if (n.tag === "g" && /graph-node/.test(classOf(n)) && n.attrs["aria-label"]) rendered.set(n.attrs["aria-label"].split(" ")[1], n); });
ok(rendered.size === 4, `every invented node rendered once (${rendered.size} of 4)`);
const hasClass = (id, cls) => rendered.has(id) && classOf(rendered.get(id)).split(/\s+/).includes(cls);
const hasFlag = (id) => { let f = false; if (rendered.has(id)) walk(rendered.get(id), (n) => { if (classOf(n) === "graph-node-frontier-flag") f = true; }); return f; };
for (const id of ["t-claim", "t-leaf", "t-blocked", "t-under"]) {
  const want = termView.get(id).frontier;
  ok(hasClass(id, "graph-node-frontier") === want && hasFlag(id) === want, `${id}: frontier class and mark ${want ? "present" : "absent"}`);
}
ok(hasClass("t-leaf", "graph-node-terminal"), "the frontier terminal t-leaf keeps its terminal class beside the frontier class");

// =====================================================================================
console.log("\n[8] api/frontier.js: frontierGaps computes the candidates from the gap reads and the links");
const frontierPath = join(ROOT, "api", "frontier.js");
let frontierGaps = null;
if (existsSync(frontierPath)) ({ frontierGaps } = await import(frontierPath));
ok(typeof frontierGaps === "function", "api/frontier.js exists and exports frontierGaps");
const apiRun = (c) => frontierGaps({ gaps: c.gaps({}), characterizedGaps: c.characterizedGaps({}), links: c.graph.links });
if (frontierGaps) {
  const chainOut = apiRun(chain);
  ok(JSON.stringify(chainOut.frontier_candidates) === JSON.stringify(["c-mid"]), `chain: candidates are exactly [c-mid] (got ${JSON.stringify(chainOut.frontier_candidates)})`);
  ok(JSON.stringify(chainOut.open_gaps) === JSON.stringify(["c-mid", "c-top"]), `chain: open gaps are [c-mid, c-top], sorted (got ${JSON.stringify(chainOut.open_gaps)})`);
  ok(JSON.stringify(apiRun(fan).frontier_candidates) === JSON.stringify(["d-goal"]), "fan: a gap whose cone is fully discharged is the one candidate");
  const termOut = apiRun(term);
  ok(JSON.stringify(termOut.frontier_candidates) === JSON.stringify(["t-leaf", "t-under"]), `terminals: candidates are [t-leaf, t-under] (got ${JSON.stringify(termOut.frontier_candidates)})`);
  ok(termOut.open_gaps.includes("t-leaf") && termOut.open_gaps.includes("t-blocked"), "terminals: a characterized gap is an open gap");
  ok(apiRun(ctxOf({ ids: ["c-top", "c-mid", "c-base"], links: chain.graph.links, gaps: [], terminals: [] })).frontier_candidates.length === 0, "no gaps reported, no candidates");
  const out = frontierGaps({ gaps: [], characterizedGaps: [], links: [] });
  ok(Array.isArray(out.frontier_candidates) && Array.isArray(out.open_gaps), "the result carries frontier_candidates and open_gaps arrays, even when empty");
  ok(JSON.stringify(apiRun(term)) === JSON.stringify(apiRun(term)), "frontierGaps is deterministic over the same input");
  const shuffled = frontierGaps({ gaps: [...term.gaps({})].reverse(), characterizedGaps: [...term.characterizedGaps({})].reverse(), links: [...term.graph.links].reverse() });
  ok(JSON.stringify(shuffled) === JSON.stringify(termOut), "input order moves nothing: reversed inputs give the identical result");
}

// =====================================================================================
console.log("\n[9] graph-screen.js renders the api result and computes no frontier itself");
const screenSource = readFileSync(join(ROOT, "periphery", "graph-screen.js"), "utf8");
const screenCode = screenSource.replace(/\/\*[\s\S]*?\*\//g, "").split("\n").map((l) => l.replace(/\/\/.*$/, "")).join("\n");
ok(/import\s*\{\s*frontierGaps\s*\}\s*from\s*"\.\.\/api\/frontier\.js"/.test(screenCode), "graph-screen.js imports frontierGaps from ../api/frontier.js");
ok((screenCode.match(/\bfrontierGaps\s*\(/g) || []).length === 1, "graph-screen.js calls frontierGaps exactly once");
ok(!/\b(nodeSetOf|supportCone|supportConeMembers|supportsInto)\b/.test(screenCode), "graph-screen.js walks no cone (no nodeSetOf, supportCone, supportConeMembers or supportsInto in its code)");
ok(!/open_gaps|openGap/.test(screenCode), "graph-screen.js builds no open-gap set of its own");
if (frontierGaps) {
  for (const [name, c] of [["chain", chain], ["fan", fan], ["terminals", term]]) {
    const fromApi = apiRun(c).frontier_candidates;
    const fromView = buildGraphView(c).nodes.filter((n) => n.frontier).map((n) => n.id).sort();
    ok(JSON.stringify(fromApi) === JSON.stringify(fromView), `${name}: the screen marks exactly the api's candidates (${JSON.stringify(fromView)})`);
  }
}

console.log(`\n${fails === 0 ? "PASS" : `FAIL (${fails})`}: check-frontier`);
process.exit(fails === 0 ? 0 : 1);
