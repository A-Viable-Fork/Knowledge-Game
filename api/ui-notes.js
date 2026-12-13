// Role: the place-note record, shared by every surface that takes notes on its own interface: a note
//   the person leaves at a point on the screen (right-click on a desktop, long-press on a phone), with
//   where it was left, so a later reader (the person, a collaborator, an agent) can find the place
//   without asking. periphery/ui-notes.js draws the gesture and the box; a surface supplies the sink.
// Contract: NOTE_VERSION; makeRecord({surface, build, view, target, x, y, viewport, note, now, id})
//   returns a record; validateRecord(r) returns a list of problems (empty when valid); elementPath(el)
//   and snippetOf(el) read an element-like object ({tagName, id, classList, parentElement, children,
//   value, selectionStart, textContent}), so they run in a page or in a check without a DOM.
// Invariant: pure: no DOM globals, no storage, no network. The record carries where and what, and
//   nothing about the person's device beyond the window size; the sink decides where it is kept.
"use strict";

export const NOTE_VERSION = 1;
export const NOTE_MAX = 4000;
const SNIPPET = 80;

const clip = (s, n) => {
  const t = String(s ?? "").replace(/\s+/g, " ").trim();
  return t.length > n ? `${t.slice(0, n - 1)}…` : t;
};

// A short CSS-like path from the nearest element with an id, or from the root: enough to find the
// element again in the same build, and readable by a person.
export function elementPath(el, depth = 6) {
  const parts = [];
  let e = el;
  while (e && e.tagName && parts.length < depth) {
    const tag = String(e.tagName).toLowerCase();
    if (tag === "html" || tag === "body") break;
    if (e.id) { parts.unshift(`#${e.id}`); break; }
    let part = tag;
    const cls = e.classList ? [...e.classList].filter((c) => /^[A-Za-z][\w-]*$/.test(c)).slice(0, 2) : [];
    if (cls.length) part += `.${cls.join(".")}`;
    const parent = e.parentElement;
    if (parent && parent.children) {
      const same = [...parent.children].filter((c) => c.tagName === e.tagName);
      if (same.length > 1) part += `:nth-of-type(${same.indexOf(e) + 1})`;
    }
    parts.unshift(part);
    e = parent;
  }
  return parts.join(" > ") || "body";
}

// The text near the point: for a text field, the words around the caret; otherwise the element's text.
export function snippetOf(el) {
  if (!el) return "";
  if (typeof el.value === "string" && typeof el.selectionStart === "number") {
    const at = el.selectionStart;
    const h = SNIPPET / 2;
    return clip(el.value.slice(Math.max(0, at - h), at + h), SNIPPET);
  }
  return clip(el.textContent, SNIPPET);
}

const ID_RE = /^n-[0-9a-z]{6,40}$/;

export function makeRecord({ surface, build = null, view = null, target = null, x, y, viewport, note, now = new Date(), id }) {
  const w = Math.max(1, Math.round(viewport?.w || 1));
  const h = Math.max(1, Math.round(viewport?.h || 1));
  const px = Math.round(x), py = Math.round(y);
  return {
    v: NOTE_VERSION,
    id: id || `n-${now.getTime().toString(36)}${Math.floor(Math.random() * 36 ** 4).toString(36).padStart(4, "0")}`,
    at: now.toISOString(),
    surface: String(surface),
    build: build === null ? null : String(build),
    view: view === null ? null : String(view),
    target: target ? { path: elementPath(target), text: snippetOf(target) } : null,
    point: { x: px, y: py, fx: +(px / w).toFixed(4), fy: +(py / h).toFixed(4) },
    viewport: { w, h },
    note: String(note ?? "").trim(),
  };
}

export function validateRecord(r) {
  const p = [];
  if (!r || typeof r !== "object" || Array.isArray(r)) return ["a note is an object"];
  const allowed = new Set(["v", "id", "at", "surface", "build", "view", "target", "point", "viewport", "note"]);
  for (const k of Object.keys(r)) if (!allowed.has(k)) p.push(`unknown field ${k}`);
  if (r.v !== NOTE_VERSION) p.push(`v must be ${NOTE_VERSION}`);
  if (typeof r.id !== "string" || !ID_RE.test(r.id)) p.push("id must match n-[0-9a-z]{6,40}");
  if (typeof r.at !== "string" || Number.isNaN(Date.parse(r.at))) p.push("at must be an ISO time");
  if (typeof r.surface !== "string" || !/^[a-z][a-z0-9-]{0,63}$/.test(r.surface)) p.push("surface must be a short lowercase name");
  for (const k of ["build", "view"]) if (r[k] !== null && typeof r[k] !== "string") p.push(`${k} must be a string or null`);
  if (r.target !== null && (typeof r.target !== "object" || typeof r.target.path !== "string" || typeof r.target.text !== "string")) p.push("target must be {path, text} or null");
  const pt = r.point;
  if (!pt || ![pt.x, pt.y, pt.fx, pt.fy].every(Number.isFinite)) p.push("point must carry x, y, fx, fy as numbers");
  const vp = r.viewport;
  if (!vp || !(vp.w >= 1) || !(vp.h >= 1)) p.push("viewport must carry w and h of at least 1");
  if (typeof r.note !== "string" || r.note.trim() === "") p.push("note must be non-empty text");
  else if (r.note.length > NOTE_MAX) p.push(`note is longer than ${NOTE_MAX} characters`);
  return p;
}
