// Role: the Trellising desk in the browser: sections, the manuscript editor, @ to link a claim at
//   the cursor, flags beside the passages they concern, the claim views catalogue and exports.
// Contract: every action is one POST /run {command, args} to serve.mjs, which runs the Trellising CLI;
//   the status line echoes each as the shell command an agent would type, so the desk and an agent
//   have the same powers under the same permission table.
// Invariant: no state outside this page's memory and the paper on disk (no storage API, no network
//   beyond this machine's server). Prose is saved only through prose.write, and links change only
//   through link and fixed commands, so a link is never a prose write.
"use strict";
import { markSvg, shapeFor } from "/design-contract.js";
import { VIEWS, viewById } from "/views.js";
import { installNotes } from "/periphery/ui-notes.js";

const $ = (id) => document.getElementById(id);
const esc = (s) => String(s ?? "").replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;").replace(/"/g, "&quot;");
const ctx = { mark: (state, size) => markSvg(shapeFor(state) || "ring", { size, title: state }) };
const REF = /\[@([a-z][a-z0-9-]{0,31}:[A-Za-z0-9_.:-]+)\]/g;
const FIXED = /\{\{([a-z][a-z0-9-]{0,31}:[A-Za-z0-9_.:-]+)\}\}/g;

const S = { paper: null, sections: [], current: null, saved: "", claims: new Map(), fixed: new Map(), flags: [], view: "sign-id", profiles: [], picker: null, timer: null, mode: "write" };

// ---- the one channel: a Trellising command ----

const shellQuote = (v) => (/^[A-Za-z0-9_.:=,/@+-]+$/.test(String(v)) ? String(v) : `'${String(v).replace(/'/g, "'\\''")}'`);
function echo(command, args) {
  const shown = Object.entries(args).filter(([k]) => k !== "clones").map(([k, v]) => (k === "text" ? `--from <section text>` : `--${k} ${shellQuote(v && typeof v === "object" ? JSON.stringify(v) : v)}`));
  $("echo").textContent = `trellising ${command.replace(".", " ")} ${shown.join(" ")}`.trim();
}
async function run(command, args = {}) {
  echo(command, args);
  const r = await fetch("/run", { method: "POST", headers: { "content-type": "application/json" }, body: JSON.stringify({ command, args }) });
  const out = await r.json();
  if (!out.ok) $("echo").textContent += `  → refused: ${out.error}`;
  return out;
}

// ---- loading ----

async function loadAll(keep) {
  const shown = await run("paper.show");
  if (!shown.ok) { showBanner(esc(shown.error)); return; }
  S.paper = shown.result.paper;
  S.sections = shown.result.sections;
  $("title").textContent = S.paper.document.title || S.paper.paper.title;
  if (!S.current || !S.sections.some((s) => s.id === S.current)) S.current = S.sections.length ? S.sections[0].id : null;
  const sec = S.sections.find((s) => s.id === S.current);
  S.saved = sec ? sec.text : "";
  if (!keep) $("editor").value = S.saved;
  $("editor").disabled = !sec;
  renderSections();
  await loadFlags();
  if (S.mode === "read") renderReader();
}
async function loadClaims() {
  const r = await run("claim.list");
  if (!r.ok) return;
  for (const k of r.result.kernels) {
    if (!k.read) continue;
    for (const c of k.claims) S.claims.set(c.ref, c);
    for (const f of k.fixed) S.fixed.set(f.ref, f);
  }
  renderClaims();
}
async function loadFlags() {
  const r = await run("flag.list");
  S.flags = r.ok ? r.result.flags : [];
  renderFlags();
}
async function loadProfiles() {
  const r = await run("export.list");
  S.profiles = r.ok ? r.result.filter((p) => p.ok) : [];
  $("profile").innerHTML = S.profiles.map((p) => `<option value="${esc(p.name)}">${esc(p.name)}${p.where === "paper" ? " (this paper)" : ""}</option>`).join("");
  if (S.profiles.some((p) => p.name === "substack")) $("profile").value = "substack";
  showProfileAbout();
}

// ---- rendering ----

const sectionFile = () => `manuscript/${S.current}.md`;
function renderSections() {
  $("sections").innerHTML = S.sections.map((s) => {
    const part = S.paper.document.parts.find((p) => p.part_id === s.id);
    const units = (part && part.units) || [];
    return `<li aria-current="${s.id === S.current}"><button data-section="${esc(s.id)}">${esc(s.title)}</button>${units.length ? `<ul class="units">${units.map((u) => `<li>${claimHtml(u.claim)}</li>`).join("")}</ul>` : ""}</li>`;
  }).join("");
}
function claimHtml(ref, inline = false) {
  const c = S.claims.get(ref);
  const v = viewById(S.view);
  return c ? (inline && !v.inline ? viewById("sign") : v).render(c, ctx) : `<code>${esc(ref)}</code>`;
}
function renderClaims() {
  const q = $("search").value.trim().toLowerCase();
  const fixedMode = $("show-fixed").checked;
  const items = [...(fixedMode ? S.fixed : S.claims).values()].filter((c) => !q || c.ref.toLowerCase().includes(q) || c.text.toLowerCase().includes(q)).slice(0, 200);
  $("claims").innerHTML = items.map((c) => fixedMode
    ? `<li><span><code>${esc(c.ref)}</code> <small class="muted">${esc(c.source)}</small><br>${esc(c.text)}</span><button data-place="${esc(c.ref)}" title="Place this statement at the cursor">Place</button></li>`
    : `<li><span>${viewById(S.view).render(c, ctx)}</span><button data-link="${esc(c.ref)}" title="Link this claim at the cursor">Link</button></li>`).join("");
}
function renderFlags() {
  const mine = S.flags.filter((f) => f.file === sectionFile());
  $("flags").innerHTML = mine.length ? mine.map((f) => `<li><strong>${esc(f.kind)}</strong> ¶${f.paragraph ?? "?"} ${claimHtml(f.ref)}<br><span class="muted small">${esc(f.why)}</span>${f.kind === "token-removed" ? "" : `<div class="row"><button data-keep="yes" data-ref="${esc(f.ref)}" data-occ="${f.occurrence}">Still carries it</button><button data-keep="no" data-ref="${esc(f.ref)}" data-occ="${f.occurrence}">Unlink</button>${f.paragraph !== undefined ? `<button data-goto="${f.paragraph}">Show</button>` : ""}</div>`}</li>`).join("") : `<li class="muted">No flags in this section.</li>`;
}
function paragraphsOf(text) {
  const out = [];
  const re = /(?:^|\n)((?:[^\n]*\S[^\n]*(?:\n|$))+)/g;
  let m;
  while ((m = re.exec(text)) !== null) { const start = m.index + (m[0].startsWith("\n") ? 1 : 0); out.push({ start, text: m[1].replace(/\n$/, "") }); }
  return out;
}
function renderReader() {
  const text = $("editor").value;
  const flagged = new Map();
  for (const f of S.flags) if (f.file === sectionFile() && f.paragraph !== undefined) flagged.set(f.paragraph, (flagged.get(f.paragraph) || 0) + 1);
  $("reader").innerHTML = paragraphsOf(text).map((p, i) => {
    const body = esc(p.text).replace(/\[@([a-z][a-z0-9-]{0,31}:[A-Za-z0-9_.:-]+)\]/g, (_, r) => ` ${claimHtml(r, true)}`).replace(/\{\{([a-z][a-z0-9-]{0,31}:[A-Za-z0-9_.:-]+)\}\}/g, (_, r) => {
      const f = S.fixed.get(r);
      return f ? `<span class="fixed" title="${esc(`${r} (source: ${f.source})`)}">${esc(f.text)}</span>` : `<code>${esc(r)}</code>`;
    });
    return `<p data-p="${i}">${flagged.has(i) ? `<span class="margin" title="${flagged.get(i)} flag(s)">▲${flagged.get(i)}</span>` : ""}${body}</p>`;
  }).join("");
}
function showBanner(html) { $("banner").innerHTML = html; $("banner").hidden = !html; }
function showProfileAbout() { const p = S.profiles.find((x) => x.name === $("profile").value); $("profile-about").textContent = p ? p.about || "" : ""; }
function setSave(t) { $("save").textContent = t; }

// ---- saving prose ----

function tokenList(text) {
  const all = [];
  for (const [re, kind] of [[REF, "claim"], [FIXED, "fixed"]]) { re.lastIndex = 0; let m; while ((m = re.exec(text)) !== null) all.push({ kind, ref: m[1], at: m.index }); }
  return all.sort((a, b) => a.at - b.at);
}
async function save() {
  clearTimeout(S.timer);
  const text = $("editor").value;
  if (!S.current || text === S.saved) return true;
  setSave("saving…");
  const r = await run("prose.write", { section: S.current, text });
  if (r.ok) { S.saved = text; setSave("saved"); showBanner(""); await loadFlags(); return true; }
  setSave("not saved");
  if (r.result && r.result.before) {
    const before = tokenList(S.saved);
    const after = tokenList(text);
    const missing = [];
    let j = 0;
    for (let i = 0; i < before.length; i++) {
      if (j < after.length && after[j].kind === before[i].kind && after[j].ref === before[i].ref) j++;
      else missing.push(i);
    }
    const added = after.length - (before.length - missing.length);
    showBanner(`${esc(r.error)}${missing.length && added === 0 ? ` <button id="unlink-missing">Unlink the ${missing.length} removed</button>` : ""} <button id="revert">Revert to saved</button>`);
    if ($("unlink-missing")) $("unlink-missing").onclick = () => unlinkMissing(before, missing);
    $("revert").onclick = () => { $("editor").value = S.saved; showBanner(""); setSave("saved"); };
  } else showBanner(esc(r.error));
  return false;
}
async function unlinkMissing(before, missing) {
  const text = $("editor").value;
  for (const i of [...missing].reverse()) {
    const t = before[i];
    const occ = before.slice(0, i).filter((x) => x.kind === t.kind && x.ref === t.ref).length;
    const r = t.kind === "claim" ? await run("link.remove", { section: S.current, claim: t.ref, occurrence: occ }) : await run("fixed.remove", { section: S.current, ref: t.ref, occurrence: occ });
    if (!r.ok) { showBanner(esc(r.error)); return; }
  }
  await loadAll(true);
  $("editor").value = text;
  await save();
}
const schedule = () => { clearTimeout(S.timer); setSave("editing"); S.timer = setTimeout(save, 1200); };
// closing the window with words not yet saved: send them as the page goes (keepalive outlives the
// page), and ask the window to wait where the browser allows it, so the last second of typing is kept
const unsaved = () => S.current && $("editor").value !== S.saved;
window.addEventListener("beforeunload", (e) => { if (unsaved()) { e.preventDefault(); e.returnValue = ""; } });
window.addEventListener("pagehide", () => {
  if (!unsaved()) return;
  fetch("/run", { method: "POST", keepalive: true, headers: { "content-type": "application/json" }, body: JSON.stringify({ command: "prose.write", args: { section: S.current, text: $("editor").value } }) });
});

// ---- linking at the cursor ----

async function linkAt(ref, at, kind = "claim") {
  if (!(await save())) return;
  const r = kind === "claim" ? await run("link.add", { section: S.current, at, claim: ref }) : await run("fixed.place", { section: S.current, at, ref });
  if (!r.ok) { showBanner(esc(r.error)); return; }
  const caret = at;
  await loadAll();
  const ed = $("editor");
  const after = ed.value.indexOf("]", caret);
  ed.focus();
  ed.selectionStart = ed.selectionEnd = after >= 0 ? after + 1 : caret;
}

function openPicker(start) {
  S.picker = { start, index: 0, items: [] };
  updatePicker();
}
function closePicker() { S.picker = null; $("picker").hidden = true; }
function updatePicker() {
  const ed = $("editor");
  const q = ed.value.slice(S.picker.start + 1, ed.selectionStart).toLowerCase();
  if (/\s{2}|\n/.test(q)) return closePicker();
  const words = q.split(/\s+/).filter(Boolean);
  S.picker.items = [...S.claims.values()].filter((c) => words.every((w) => c.ref.toLowerCase().includes(w) || c.text.toLowerCase().includes(w))).slice(0, 30);
  S.picker.index = Math.min(S.picker.index, Math.max(0, S.picker.items.length - 1));
  $("picker").innerHTML = S.picker.items.length
    ? S.picker.items.map((c, i) => `<div role="option" data-pick="${i}" aria-selected="${i === S.picker.index}">${viewById("sign-text").render(c, ctx)} <code class="muted">${esc(c.ref)}</code></div>`).join("")
    : `<div class="muted">No claim matches “${esc(q)}”. Esc closes.</div>`;
  $("picker").hidden = false;
  const sel = $("picker").querySelector('[aria-selected="true"]');
  if (sel) sel.scrollIntoView({ block: "nearest" });
}
async function pick(i) {
  const c = S.picker && S.picker.items[i];
  if (!c) return;
  const ed = $("editor");
  // drop the typed @query and the one space before it: a token brings its own leading space
  let start = S.picker.start;
  if (start > 0 && ed.value[start - 1] === " ") start--;
  ed.value = ed.value.slice(0, start) + ed.value.slice(ed.selectionStart);
  closePicker();
  await linkAt(c.ref, start);
}

// ---- events ----

function wire() {
  const ed = $("editor");
  ed.addEventListener("input", (e) => {
    if (e.data === "@" && (ed.selectionStart === 1 || /\s|[(“"]/.test(ed.value[ed.selectionStart - 2] || " "))) openPicker(ed.selectionStart - 1);
    else if (S.picker) { if (ed.selectionStart <= S.picker.start) closePicker(); else updatePicker(); }
    if (!S.picker) schedule();
  });
  ed.addEventListener("keydown", (e) => {
    if ((e.ctrlKey || e.metaKey) && e.key === "s") { e.preventDefault(); save(); return; }
    if (!S.picker) return;
    if (e.key === "ArrowDown") { e.preventDefault(); S.picker.index = Math.min(S.picker.index + 1, S.picker.items.length - 1); updatePicker(); }
    else if (e.key === "ArrowUp") { e.preventDefault(); S.picker.index = Math.max(S.picker.index - 1, 0); updatePicker(); }
    else if (e.key === "Enter" || e.key === "Tab") { e.preventDefault(); pick(S.picker.index); }
    else if (e.key === "Escape") { e.preventDefault(); closePicker(); schedule(); }
  });
  ed.addEventListener("blur", () => { if (!S.picker) save(); });
  $("picker").addEventListener("mousedown", (e) => { const o = e.target.closest("[data-pick]"); if (o) { e.preventDefault(); pick(Number(o.dataset.pick)); } });
  $("sections").addEventListener("click", async (e) => {
    const b = e.target.closest("[data-section]");
    if (!b || b.dataset.section === S.current) return;
    if (!(await save())) return;
    S.current = b.dataset.section;
    await loadAll();
  });
  $("add-section").addEventListener("submit", async (e) => {
    e.preventDefault();
    const title = e.target.title.value.trim();
    const id = title.toLowerCase().replace(/[^a-z0-9]+/g, "-").replace(/^-+|-+$/g, "").slice(0, 40) || `s${S.sections.length + 1}`;
    const r = await run("section.add", { id, title });
    if (r.ok) { e.target.reset(); if (await save()) { S.current = id; await loadAll(); } }
  });
  $("claims").addEventListener("click", (e) => {
    const l = e.target.closest("[data-link]");
    const p = e.target.closest("[data-place]");
    if (l) linkAt(l.dataset.link, $("editor").selectionStart);
    if (p) linkAt(p.dataset.place, $("editor").selectionStart, "fixed");
  });
  $("flags").addEventListener("click", async (e) => {
    const k = e.target.closest("[data-keep]");
    const g = e.target.closest("[data-goto]");
    if (k) {
      if (!(await save())) return;
      const r = await run("flag.clear", { section: S.current, claim: k.dataset.ref, occurrence: Number(k.dataset.occ), keep: k.dataset.keep });
      if (r.ok) await loadAll();
    }
    if (g) {
      const p = paragraphsOf($("editor").value)[Number(g.dataset.goto)];
      if (p) { setMode("write"); ed.focus(); ed.setSelectionRange(p.start, p.start + p.text.length); }
    }
  });
  $("search").addEventListener("input", renderClaims);
  $("show-fixed").addEventListener("change", renderClaims);
  $("view").innerHTML = VIEWS.map((v) => `<option value="${v.id}" title="${esc(v.about)}">${esc(v.name)}</option>`).join("");
  $("view").value = S.view;
  $("view").addEventListener("change", () => { S.view = $("view").value; renderClaims(); renderSections(); renderFlags(); if (S.mode === "read") renderReader(); });
  $("profile").addEventListener("change", showProfileAbout);
  $("compile").addEventListener("click", async () => {
    if (!(await save())) return;
    const r = await run("compile", { export: $("profile").value });
    if (!r.ok) { showBanner(esc(r.error)); return; }
    const type = r.result.format === "html" ? "text/html" : "text/markdown";
    const url = URL.createObjectURL(new Blob([r.result.output], { type: `${type};charset=utf-8` }));
    const name = `${S.paper.paper.id}.${r.result.format === "html" ? "html" : "md"}`;
    showBanner(`Compiled with ${esc(r.result.export)}: ${r.result.claims.length} claim(s), ${r.result.fixed.length} fixed statement(s)${r.result.unresolved.length ? `, <strong>${r.result.unresolved.length} unresolved</strong>` : ""}. <a href="${url}" target="_blank" rel="noopener">Open</a> · <a href="${url}" download="${esc(name)}">Download</a>`);
  });
  const setMode = (m) => {
    S.mode = m;
    $("tab-write").setAttribute("aria-selected", String(m === "write"));
    $("tab-read").setAttribute("aria-selected", String(m === "read"));
    $("editor").hidden = m !== "write";
    $("reader").hidden = m !== "read";
    if (m === "read") renderReader();
  };
  $("tab-write").addEventListener("click", () => setMode("write"));
  $("tab-read").addEventListener("click", async () => { await save(); setMode("read"); });
}

(async () => {
  const meta = await (await fetch("/commands")).json();
  $("actor").textContent = `as ${meta.actor}`;
  wire();
  // right-click (long-press on a phone) anywhere leaves a note at that place, through note.add
  const notes = installNotes({
    surface: "trellising-desk",
    build: meta.build || null,
    view: () => `${S.mode}:${S.current || "-"}`,
    save: (record) => run("note.add", { record }),
    list: async () => { const r = await run("note.list", { surface: "trellising-desk" }); return r.ok ? r.result.notes : []; },
    onChange: (n) => { $("notes").textContent = `Notes (${n})`; },
  });
  const showCount = () => notes.refresh();
  $("notes").addEventListener("click", async () => {
    const on = notes.toggle();
    $("notes").setAttribute("aria-pressed", String(on));
    await showCount();
  });
  $("tab-write").addEventListener("click", () => notes.redraw());
  $("tab-read").addEventListener("click", () => setTimeout(() => notes.redraw(), 0));
  $("sections").addEventListener("click", () => setTimeout(() => notes.redraw(), 200));
  await showCount();
  await loadClaims();
  await loadAll();
  await loadProfiles();
})();
