// Role: the paper bank (paper.yaml) as data: a new paper, adding a kernel at a pin, making a kernel
//   pack, and validating the whole against trellising/schema/paper.schema.json's rules.
// Contract: newPaper, addKernel, makePack each take a paper and arguments and return a new paper or
//   throw an Error whose message says what to fix; validate(paper) returns a list of problems,
//   empty when the paper is well formed. Pure: no file, clock or network access.
// Invariant: the paper holds references, order and roles only. Claim text stays in the kernels at
//   their pins; no claim or link shape is defined here (Knowledge-Game G0-2).
"use strict";
import { ACTORS, CELLS, FUNCTIONS } from "./permissions.mjs";

export const FORMAT_VERSION = 1;
export const SHAPES = ["single", "bottom-up", "top-down"];
export const JOINS = ["federation", "compose", "composite"];
const NAME = /^[a-z][a-z0-9-]{0,31}$/;
const ID = /^[a-z0-9][a-z0-9._-]{0,63}$/;
const PIN = /^[0-9a-f]{40}$/;
const REPO = /^[A-Za-z0-9_.-]+\/[A-Za-z0-9_.-]+$/;

const clone = (v) => JSON.parse(JSON.stringify(v));
const need = (cond, msg) => { if (!cond) throw new Error(msg); };

export function newPaper({ id, title }) {
  need(typeof id === "string" && ID.test(id), `id must match ${ID} (lowercase, digits, . _ -)`);
  need(typeof title === "string" && title.trim() !== "", "title is required");
  return {
    trellising: FORMAT_VERSION,
    paper: { id, title },
    kernels: [],
    packs: [],
    document: { document_id: id, title, parts: [] },
    fixed: [],
    excluded: [],
    permissions: { actors: [...ACTORS], cells: {} },
    ledger: "links.ndjson",
  };
}

export function addKernel(paper, { name, repo, pin, entry = "claims/claims.yaml", shape = "single", bank, site }) {
  need(typeof name === "string" && NAME.test(name), `name must match ${NAME}; it becomes the namespace, as race in race:QN6`);
  need(typeof repo === "string" && REPO.test(repo), "repo must be owner/name");
  need(typeof pin === "string" && PIN.test(pin), "pin must be a full 40-character commit hash");
  need(typeof entry === "string" && entry !== "" && !entry.startsWith("/") && !entry.split("/").includes(".."), "entry must be a path inside the kernel repository");
  need(SHAPES.includes(shape), `shape must be one of ${SHAPES.join(", ")}`);
  need(!paper.kernels.some((k) => k.name === name), `a kernel named ${name} is already in this paper`);
  need(bank === undefined || (typeof bank === "string" && bank !== "" && !bank.startsWith("/") && !bank.split("/").includes("..")), "bank must be a path inside the kernel repository");
  need(site === undefined || (typeof site === "string" && /^https:\/\/\S+$/.test(site) && site.includes("{id}")), "site must be an https URL template holding {id}");
  const next = clone(paper);
  next.kernels.push({ name, repo, pin, entry, shape, ...(bank !== undefined ? { bank } : {}), ...(site !== undefined ? { site } : {}) });
  return next;
}

export function makePack(paper, { id, members, join = "federation", host, schema }) {
  need(typeof id === "string" && ID.test(id), `pack id must match ${ID}`);
  need(Array.isArray(members) && members.length > 0, "members must name at least one kernel");
  need(new Set(members).size === members.length, "members must not repeat");
  for (const m of members) need(paper.kernels.some((k) => k.name === m), `no kernel named ${m}; add it first with kernel add`);
  need(JOINS.includes(join), `join must be one of ${JOINS.join(", ")}`);
  need(!paper.packs.some((p) => p.id === id), `a pack named ${id} is already in this paper`);
  const pack = { id, members: [...members], join };
  if (join === "compose") {
    need(typeof host === "string" && members.includes(host), "compose needs --host, one of the members; every other member floors to ungraded");
    pack.host = host;
  } else need(host === undefined, "only compose takes a host");
  if (join === "composite") {
    need(typeof schema === "string" && schema !== "", "composite needs --schema, the shared schema its members are regions of");
    pack.schema = schema;
  } else need(schema === undefined, "only composite takes a schema");
  const next = clone(paper);
  next.packs.push(pack);
  return next;
}

// ---- validation, mirroring paper.schema.json; build/check-trellising.mjs checks the two agree ----

export const REQUIRED = ["trellising", "paper", "kernels", "packs", "document", "fixed", "excluded", "permissions", "ledger"];

export function validate(p) {
  const errs = [];
  const err = (m) => errs.push(m);
  if (p === null || typeof p !== "object" || Array.isArray(p)) return ["paper.yaml must hold a map"];
  for (const k of REQUIRED) if (!(k in p)) err(`missing ${k}`);
  for (const k of Object.keys(p)) if (!REQUIRED.includes(k)) err(`unknown field ${k}`);
  if (errs.length) return errs;
  if (p.trellising !== FORMAT_VERSION) err(`trellising must be ${FORMAT_VERSION}`);
  if (!p.paper || !ID.test(p.paper.id || "") || typeof p.paper.title !== "string") err("paper needs an id and a title");
  const names = new Set();
  if (!Array.isArray(p.kernels)) err("kernels must be a list");
  else p.kernels.forEach((k, i) => {
    if (!k || !NAME.test(k.name || "")) err(`kernels[${i}].name is invalid`);
    else if (names.has(k.name)) err(`kernels[${i}].name ${k.name} repeats`);
    else names.add(k.name);
    if (!REPO.test((k && k.repo) || "")) err(`kernels[${i}].repo is invalid`);
    if (!PIN.test((k && k.pin) || "")) err(`kernels[${i}].pin is not a full commit hash`);
    if (!k || typeof k.entry !== "string") err(`kernels[${i}].entry is missing`);
    if (!k || !SHAPES.includes(k.shape)) err(`kernels[${i}].shape is invalid`);
    if (k && "bank" in k && typeof k.bank !== "string") err(`kernels[${i}].bank must be a path`);
    if (k && "site" in k && (typeof k.site !== "string" || !k.site.includes("{id}"))) err(`kernels[${i}].site must be a URL template holding {id}`);
    for (const f of Object.keys(k || {})) if (!["name", "repo", "pin", "entry", "shape", "bank", "site"].includes(f)) err(`kernels[${i}] has unknown field ${f}`);
  });
  if (!Array.isArray(p.packs)) err("packs must be a list");
  else p.packs.forEach((pk, i) => {
    if (!pk || !ID.test(pk.id || "")) err(`packs[${i}].id is invalid`);
    if (!pk || !Array.isArray(pk.members) || pk.members.length === 0) err(`packs[${i}].members is empty`);
    else for (const m of pk.members) if (!names.has(m)) err(`packs[${i}] names unknown kernel ${m}`);
    if (!pk || !JOINS.includes(pk.join)) err(`packs[${i}].join is invalid`);
    else if (pk.join === "compose" && !(pk.members || []).includes(pk.host)) err(`packs[${i}] composes with no member as host`);
    else if (pk.join === "composite" && typeof pk.schema !== "string") err(`packs[${i}] is a composite with no schema`);
  });
  const d = p.document;
  if (!d || typeof d.document_id !== "string" || typeof d.title !== "string" || !Array.isArray(d.parts)) err("document needs document_id, title and parts");
  for (const k of ["fixed", "excluded"]) if (!Array.isArray(p[k])) err(`${k} must be a list`);
  const perm = p.permissions;
  if (!perm || !Array.isArray(perm.actors) || typeof perm.cells !== "object" || perm.cells === null) err("permissions needs actors and cells");
  else for (const [fn, row] of Object.entries(perm.cells)) {
    if (!FUNCTIONS.includes(fn)) err(`permissions.cells names unknown function ${fn}`);
    for (const [actor, cell] of Object.entries(row || {})) {
      if (!ACTORS.includes(actor)) err(`permissions.cells.${fn} names unknown actor ${actor}`);
      if (!CELLS.includes(cell)) err(`permissions.cells.${fn}.${actor} is ${cell}, not one of ${CELLS.join(", ")}`);
    }
  }
  if (typeof p.ledger !== "string") err("ledger must be a path");
  return errs;
}

// ---- the scaffold: sections (the document's parts) and the claims placed in them ----

const PART = /^[a-z0-9][a-z0-9._-]{0,63}$/;
const ROLE = /^[a-z][a-z-]{0,31}$/;
const REF = /^([a-z][a-z0-9-]{0,31}):(.+)$/;

// a position: an index from 0, or "end"; out-of-range indices are refused, never clamped
function position(to, length, what) {
  if (to === undefined || to === "end") return length;
  const n = typeof to === "number" ? to : /^[0-9]+$/.test(String(to)) ? Number(to) : NaN;
  need(Number.isInteger(n) && n >= 0 && n <= length, `${what} must be an index from 0 to ${length}, or end`);
  return n;
}
function partIndex(paper, id) {
  const i = paper.document.parts.findIndex((p) => p.part_id === id);
  need(i >= 0, `no section ${id}; add it with section add`);
  return i;
}

export function addSection(paper, { id, title, to }) {
  need(typeof id === "string" && PART.test(id), `section id must match ${PART}`);
  need(typeof title === "string" && title.trim() !== "", "title is required");
  need(!paper.document.parts.some((p) => p.part_id === id), `a section ${id} already exists`);
  const next = clone(paper);
  next.document.parts.splice(position(to, next.document.parts.length, "--to"), 0, { part_id: id, title, units: [] });
  return next;
}

export function moveSection(paper, { id, to }) {
  const next = clone(paper);
  const [part] = next.document.parts.splice(partIndex(next, id), 1);
  next.document.parts.splice(position(to, next.document.parts.length, "--to"), 0, part);
  return next;
}

export function selectClaim(paper, { section, claim, role, to }) {
  const m = typeof claim === "string" && claim.match(REF);
  need(m, "claim must be a reference kernel:id, as race:QN6");
  need(paper.kernels.some((k) => k.name === m[1]), `no kernel named ${m[1]} in this paper`);
  need(role === undefined || ROLE.test(role), `role must match ${ROLE}`);
  const next = clone(paper);
  const part = next.document.parts[partIndex(next, section)];
  need(!part.units.some((u) => u.claim === claim), `${claim} is already in section ${section}`);
  part.units.splice(position(to, part.units.length, "--to"), 0, role ? { claim, role } : { claim });
  next.excluded = next.excluded.filter((x) => x.claim !== claim); // selecting a claim takes it out of the exclusion list
  return next;
}

export function orderClaim(paper, { section, claim, to, into }) {
  const next = clone(paper);
  const from = next.document.parts[partIndex(next, section)];
  const i = from.units.findIndex((u) => u.claim === claim);
  need(i >= 0, `${claim} is not in section ${section}`);
  const target = into === undefined ? from : next.document.parts[partIndex(next, into)];
  need(target === from || !target.units.some((u) => u.claim === claim), `${claim} is already in section ${into}`);
  const [unit] = from.units.splice(i, 1);
  target.units.splice(position(to, target.units.length, "--to"), 0, unit);
  return next;
}

export function setRole(paper, { section, claim, role }) {
  need(role === "none" || ROLE.test(role || ""), `role must match ${ROLE}, or none to clear it`);
  const next = clone(paper);
  const unit = next.document.parts[partIndex(next, section)].units.find((u) => u.claim === claim);
  need(unit, `${claim} is not in section ${section}`);
  if (role === "none") delete unit.role; else unit.role = role;
  return next;
}
