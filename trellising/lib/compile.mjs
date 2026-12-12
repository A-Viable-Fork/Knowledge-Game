// Role: compiles a paper's manuscript through an export profile. A profile is one JSON file that says
//   how a claim reference renders (its sign, the mark drawn as a character, linked to the claim's
//   page), how a fixed statement renders, whether the piece closes with a claim key and a disclosure
//   of fixed statements, and whether the output is HTML or Markdown. Anyone can write a profile.
// Contract: scalarFields(block) reads one claims-file item; markOf(fields, standing) returns a design
//   contract state; claimUrl(kernel, id, line, sites) returns the claim's page; checkProfile(p) returns
//   a list of errors; compile({paper, sections, kernels, profile}) returns {output, claims, fixed,
//   unresolved}. kernels maps a kernel name to {claims, standing, bank, lines} read at its pin.
// Invariant: the sign is derived at compile from the kernel at its pin, never stored in the paper
//   (SK-31). Prose passes through unchanged apart from the format's own markup; a reference that does
//   not resolve renders through the profile's unresolved template, never silently dropped.
"use strict";

// Signs as plain characters: Substack's editor strips SVG and CSS on paste, so a mark has to be text.
// Each mirrors a shape in design/contract.json marks.states (disc, half-disc left, ring, cross, diamond).
export const SIGNS = { read: "●", secondary: "◐", conjecture: "○", killed: "✕", question: "◇" };

// ---- a narrow reader for one claims-file item (the layout The_Race and A_Thermodynamic_Trap share) ----

function scalar(raw) {
  const s = raw.trim();
  if (s.startsWith('"')) {
    const end = s.lastIndexOf('"');
    return JSON.parse(s.slice(0, end + 1).replace(/\\'/g, "'"));
  }
  if (s.startsWith("'")) return s.slice(1, s.lastIndexOf("'")).replace(/''/g, "'");
  return s.replace(/\s+#.*$/, "");
}

// a one-line flow list, [a, "b, c", 'd'], split on commas outside quotes
function flowList(v) {
  const inner = v.slice(1, v.lastIndexOf("]"));
  const items = [];
  let cur = "";
  let q = null;
  for (let i = 0; i < inner.length; i++) {
    const ch = inner[i];
    if (q) {
      cur += ch;
      if (q === '"' && ch === "\\") { cur += inner[++i] || ""; continue; }
      if (ch === q) { if (q === "'" && inner[i + 1] === "'") { cur += inner[++i]; continue; } q = null; }
    } else if (ch === '"' || ch === "'") { q = ch; cur += ch; }
    else if (ch === ",") { items.push(cur); cur = ""; }
    else cur += ch;
  }
  items.push(cur);
  return items.map((x) => x.trim()).filter(Boolean).map(scalar);
}

// fields of an item block ("  - id: X\n    key: value ..."): scalars as strings, block lists as arrays,
// flow lists [a, b] as arrays; a plain or quoted scalar may continue on more-indented lines.
export function scalarFields(block) {
  const lines = block.split(/\r?\n/);
  const out = {};
  let key = null;
  let buf = null;
  const flush = () => { if (key !== null && buf !== null) out[key] = scalar(buf); key = null; buf = null; };
  for (const line0 of lines) {
    const line = line0.replace(/^  - /, "    ");
    const m = line.match(/^    ([a-z_]+):(?:\s(.*))?$/);
    if (m) {
      flush();
      const v = (m[2] || "").trim();
      if (v === "") { out[m[1]] = []; key = m[1]; buf = null; continue; }
      if (v.startsWith("[")) { out[m[1]] = flowList(v); continue; }
      if (v === ">" || v === "|" || v === ">-" || v === "|-") { key = m[1]; buf = ""; continue; }
      key = m[1];
      buf = v;
      continue;
    }
    const item = line.match(/^ {6}- (.*)$/);
    if (item && key !== null && buf === null && Array.isArray(out[key])) { out[key].push(scalar(item[1])); continue; }
    if (key !== null && buf !== null && /^ {6,}\S/.test(line)) buf += (buf === "" ? "" : " ") + line.trim();
  }
  flush();
  return out;
}

// The mark a claim shows, derived from the kernel at its pin [generation, 2026-12-12; TF-1's glyph rule
// applied to the kernels' own fields; the author's to keep or change]:
//   killed      standing says killed or dead
//   question    the claim text ends in a question mark
//   conjecture  register conjecture
//   secondary   evidence or design that still owes a source: a missing terminal not marked (read ...);
//               A_Thermodynamic_Trap's header reads an unmarked missing as recalled
//   read        everything else: grounded at its source or settled by a ruling
export function markOf(fields, standing) {
  const st = (standing && standing.standing) || "";
  if (/^(killed|dead)$/.test(st)) return "killed";
  if (/\?\s*$/.test(fields.claim || "")) return "question";
  if (fields.register === "conjecture") return "conjecture";
  const terms = Array.isArray(fields.terminals) ? fields.terminals : [];
  if (terms.some((t) => /^missing:/.test(t) && !/\(read\b[^()]*\)\s*$/.test(t))) return "secondary";
  return "read";
}

// A kernel's claim page: its site template when it has one ({id} is replaced), else the claim's line in
// the claims file at the pin on GitHub, which every pinned kernel has.
export function claimUrl(kernel, id, line, sites = {}) {
  const t = sites[kernel.name];
  if (typeof t === "string" && t.includes("{id}")) return t.replace(/\{id\}/g, encodeURIComponent(id));
  if (typeof kernel.site === "string" && kernel.site.includes("{id}")) return kernel.site.replace(/\{id\}/g, encodeURIComponent(id));
  return `https://github.com/${kernel.repo}/blob/${kernel.pin}/${kernel.entry}${line ? `#L${line}` : ""}`;
}

// ---- Markdown to HTML: the subset an article needs, nothing more ----

const esc = (s) => s.replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;").replace(/"/g, "&quot;");

function inline(text) {
  // text is already escaped; links first, then strong, then emphasis
  return text
    .replace(/\[([^\]]+)\]\((https?:\/\/[^\s)]+)\)/g, (_, t, u) => `<a href="${u}">${t}</a>`)
    .replace(/\*\*([^*]+)\*\*/g, "<strong>$1</strong>")
    .replace(/(^|[^*])\*([^*\s][^*]*)\*/g, "$1<em>$2</em>")
    .replace(/(^|[^_\w])_([^_\s][^_]*)_(?!\w)/g, "$1<em>$2</em>");
}

// ---- export profiles ----

export const PROFILE_FIELDS = ["export", "name", "about", "format", "signs", "types", "marks", "sites", "link", "community", "identities", "legend", "claim", "fixed", "unresolved", "section", "key", "disclosure", "page", "email"];
const LINK_KEYS = ["identity", "community", "ref", "kernel", "id"];
// Shape families for the typed mode: fill carries the mark (full read, half secondary, empty
// conjecture), the shape carries the claim's type, and color repeats the type, so a client that strips
// color still shows both. Killed and question keep the profile's own signs.
export const SHAPES = {
  circle: { read: "\u25CF", secondary: "\u25D0", conjecture: "\u25CB" },
  square: { read: "\u25A0", secondary: "\u25E7", conjecture: "\u25A1" },
  diamond: { read: "\u25C6", secondary: "\u2B16", conjecture: "\u25C7" },
  triangle: { read: "\u25B2", secondary: "\u25ED", conjecture: "\u25B3" },
};
const TEMPLATE_KEYS = { claim: ["url", "ref", "kernel", "id", "mark", "sign", "text", "type", "color"], fixed: ["ref", "kernel", "id", "source", "text"], unresolved: ["ref", "kind"] };

export function checkProfile(p) {
  const errs = [];
  const err = (m) => errs.push(m);
  if (!p || typeof p !== "object" || Array.isArray(p)) return ["a profile is a JSON object"];
  for (const k of Object.keys(p)) if (!PROFILE_FIELDS.includes(k)) err(`unknown field ${k}`);
  if (p.export !== 1) err("export must be 1, the profile format version");
  if (typeof p.name !== "string" || !/^[a-z][a-z0-9-]{0,31}$/.test(p.name)) err("name must be lowercase letters, digits and -");
  if (!["html", "markdown"].includes(p.format)) err("format must be html or markdown");
  if (p.signs !== undefined) {
    if (typeof p.signs !== "object" || Array.isArray(p.signs)) err("signs must map a mark to a string");
    else for (const [m, v] of Object.entries(p.signs)) {
      if (!(m in SIGNS)) err(`signs.${m}: marks are ${Object.keys(SIGNS).join(", ")}`);
      if (typeof v !== "string") err(`signs.${m} must be a string`);
    }
  }
  if (p.sites !== undefined && (typeof p.sites !== "object" || Object.values(p.sites).some((v) => typeof v !== "string" || !v.includes("{id}")))) err("sites maps a kernel name to a URL template holding {id}");
  for (const [k, keys] of Object.entries(TEMPLATE_KEYS)) {
    if (typeof p[k] !== "string") { err(`${k} must be a template string`); continue; }
    for (const m of p[k].matchAll(/\{([a-z]+)\}/g)) if (!keys.includes(m[1])) err(`${k} uses {${m[1]}}; it may use ${keys.map((x) => `{${x}}`).join(" ")}`);
  }
  if (p.marks !== undefined && (!Array.isArray(p.marks) || p.marks.some((m) => !(m in SIGNS)))) err(`marks lists the marks this profile draws, from ${Object.keys(SIGNS).join(", ")}`);
  if (p.link !== undefined) {
    if (typeof p.link !== "string" || !/^https:\/\//.test(p.link)) err("link must be an https URL template");
    else for (const m of p.link.matchAll(/\{([a-z]+)\}/g)) if (!LINK_KEYS.includes(m[1])) err(`link uses {${m[1]}}; it may use ${LINK_KEYS.map((x) => `{${x}}`).join(" ")}`);
    if (typeof p.link === "string" && p.link.includes("{community}") && typeof p.community !== "string") err("link uses {community}, so community must be set");
  }
  if (p.identities !== undefined && (typeof p.identities !== "string" || p.identities.startsWith("/") || p.identities.split("/").includes(".."))) err("identities is a file path inside the paper");
  if (p.types !== undefined && p.types !== null) {
    const t = p.types;
    if (typeof t !== "object" || typeof t.field !== "string" || typeof t.map !== "object" || t.map === null) err("types must be null or {field, map: {type: {shape, color, label?}}, default?}");
    else {
      const entries = [...Object.entries(t.map), ...(t.default ? [["default", t.default]] : [])];
      const shapes = new Set();
      for (const [k, v] of entries) {
        if (!v || !(v.shape in SHAPES)) err(`types.${k}.shape must be one of ${Object.keys(SHAPES).join(", ")}`);
        if (!v || typeof v.color !== "string" || !/^#[0-9a-fA-F]{6}$/.test(v.color)) err(`types.${k}.color must be a #rrggbb color`);
        if (k !== "default" && v && shapes.has(v.shape)) err(`types.${k} repeats shape ${v.shape}: each type needs its own shape, so it survives without color`);
        if (v) shapes.add(v.shape);
      }
    }
  }
  if (p.legend !== undefined && p.legend !== null) {
    const l = p.legend;
    if (typeof l !== "object" || !["top", "bottom"].includes(l.position) || typeof l.text !== "string" || !l.text.includes("{entries}")) err("legend must be null or {position: top|bottom, text holding {entries}, labels?}");
    else if (l.labels !== undefined && (typeof l.labels !== "object" || Object.keys(l.labels).some((m) => !(m in SIGNS)))) err("legend.labels maps a mark to its word");
  }
  if (p.section !== undefined && (typeof p.section !== "string" || !p.section.includes("{title}"))) err("section must be a template holding {title}, or absent for no section headings");
  for (const k of ["key", "disclosure"]) {
    if (p[k] === undefined || p[k] === null) continue;
    if (typeof p[k] !== "object" || typeof p[k].title !== "string" || typeof p[k].item !== "string") err(`${k} must be null or {title, item${k === "key" ? ", legend" : ""}}`);
  }
  if (p.email !== undefined && p.email !== null) {
    const m = p.email;
    if (typeof m !== "object" || ["clip_bytes", "link_bytes", "template_bytes"].some((k) => m[k] !== undefined && !(Number.isInteger(m[k]) && m[k] >= 0))) err("email must be null or {clip_bytes, link_bytes, template_bytes}, each a whole number of bytes");
    if (p.format !== "html") err("email applies to html profiles only");
  }
  if (p.page !== undefined && typeof p.page !== "boolean") err("page must be true or false");
  return errs;
}

const fill = (t, v, escape) => t.replace(/\{([a-z]+)\}/g, (_, k) => (k in v ? escape(String(v[k])) : `{${k}}`));
const REF = /\[@([a-z][a-z0-9-]{0,31}):([A-Za-z0-9_.:-]+)\]/g;
const FIXED = /\{\{([a-z][a-z0-9-]{0,31}):([A-Za-z0-9_.:-]+)\}\}/g;

// a claim's type under the profile's types section: {type, shape, color}, or null without one
function typeOf(profile, fields) {
  if (!profile.types) return null;
  const type = String(fields[profile.types.field] ?? "");
  const v = profile.types.map[type] || profile.types.default;
  return v ? { type: type || "unknown", shape: v.shape, color: v.color } : null;
}

// The claim's link: the profile's link template when it needs nothing missing (an {identity} needs the
// claim's identity in the identities map), else the site chain claimUrl follows.
function linkFor(profile, k, id, line, identities) {
  const ref = `${k.name}:${id}`;
  if (typeof profile.link === "string") {
    const needsIdentity = profile.link.includes("{identity}");
    const identity = identities && identities.get(ref);
    if (!needsIdentity || identity) {
      const v = { identity: identity || "", community: profile.community || "", ref, kernel: k.name, id };
      return { url: profile.link.replace(/\{([a-z]+)\}/g, (_, x) => encodeURIComponent(v[x])), via: "link" };
    }
  }
  return { url: claimUrl(k, id, line, profile.sites), via: "fallback" };
}

export function compile({ paper, sections, kernels, profile, identities = new Map() }) {
  const errs = checkProfile(profile);
  if (errs.length) throw new Error(`export profile ${profile && profile.name}: ${errs.join("; ")}`);
  const html = profile.format === "html";
  const e = html ? esc : (s) => s;
  const signs = { ...SIGNS, ...(profile.signs || {}) };
  const used = new Map();
  const fixedUsed = new Map();
  const unresolved = [];
  const byName = Object.fromEntries(paper.kernels.map((k) => [k.name, k]));

  const claimRef = (name, id) => {
    const ref = `${name}:${id}`;
    if (used.has(ref)) return used.get(ref);
    const k = byName[name];
    const data = kernels[name];
    const fields = data && data.claims.get(id);
    if (!k || !fields) { used.set(ref, null); unresolved.push({ ref, kind: "claim", why: !k ? `no kernel named ${name}` : data ? `${id} is not in ${name} at its pin` : `${name} was not read` }); return null; }
    const mark = markOf(fields, data.standing.get(id));
    const l = linkFor(profile, k, id, data.lines.get(id), identities);
    const drawn = !Array.isArray(profile.marks) || profile.marks.includes(mark);
    const t = typeOf(profile, fields);
    const sign = t && SHAPES[t.shape][mark] ? SHAPES[t.shape][mark] : signs[mark];
    const c = { ref, kernel: name, id, mark, sign, type: t ? t.type : "", color: t ? t.color : "inherit", url: l.url, link: l.via, drawn, text: fields.claim || "" };
    used.set(ref, c);
    return c;
  };

  const renderLine = (raw) => {
    const all = [];
    for (const [re, kind] of [[REF, "claim"], [FIXED, "fixed"]]) {
      re.lastIndex = 0;
      let m;
      while ((m = re.exec(raw)) !== null) all.push({ kind, at: m.index, len: m[0].length, name: m[1], id: m[2] });
    }
    all.sort((a, b) => a.at - b.at);
    let out = "";
    let last = 0;
    const text = (s) => (html ? inline(esc(s)) : s);
    for (const t of all) {
      let before = raw.slice(last, t.at);
      if (t.kind === "claim" && claimRef(t.name, t.id)) before = before.replace(/\s+$/, "");
      out += text(before);
      const ref = `${t.name}:${t.id}`;
      if (t.kind === "claim") {
        const c = claimRef(t.name, t.id);
        out += c ? fill(profile.claim, c, e) : fill(profile.unresolved, { ref, kind: "claim" }, e);
      } else {
        const b = kernels[t.name] && kernels[t.name].bank.get(t.id);
        if (!b || typeof b.text !== "string") {
          unresolved.push({ ref, kind: "fixed", why: kernels[t.name] ? `${t.id} is not in ${t.name}'s bank at its pin` : `${t.name} was not read` });
          out += fill(profile.unresolved, { ref, kind: "fixed" }, e);
        } else {
          const f = { ref, kernel: t.name, id: t.id, source: b.source || "unknown", text: b.text };
          fixedUsed.set(ref, f);
          out += fill(profile.fixed, f, e);
        }
      }
      last = t.at + t.len;
    }
    return out + text(raw.slice(last));
  };

  const body = [];
  const bodyLabels = [];
  for (const s of sections) {
    const firstPart = body.length;
    const blocks = s.text.split(/\n\s*\n/).map((b) => b.trim()).filter(Boolean);
    if (profile.section && s.title && !/^#\s/.test(blocks[0] || "")) body.push(fill(profile.section, { title: s.title }, e));
    for (const b of blocks) {
      if (!html) { body.push(renderLine(b)); continue; }
      const h = b.match(/^(#{1,4})\s+(.*)$/);
      if (h && !b.includes("\n")) { const n = Math.min(4, h[1].length + 1); body.push(`<h${n}>${renderLine(h[2])}</h${n}>`); continue; }
      if (/^>\s?/.test(b)) { body.push(`<blockquote><p>${renderLine(b.split("\n").map((l) => l.replace(/^>\s?/, "")).join(" "))}</p></blockquote>`); continue; }
      if (/^[-*]\s/.test(b)) { body.push(`<ul>${b.split(/\n(?=[-*]\s)/).map((l) => `<li>${renderLine(l.replace(/^[-*]\s+/, "").replace(/\n\s*/g, " "))}</li>`).join("")}</ul>`); continue; }
      body.push(`<p>${renderLine(b.replace(/\n\s*/g, " "))}</p>`);
    }
    for (let i = firstPart; i < body.length; i++) bodyLabels.push(`section ${s.title || s.id}`);
  }

  const claims = [...used.values()].filter(Boolean);
  const fixed = [...fixedUsed.values()];
  const tail = [];
  const heading = (t) => (html ? `<h3>${esc(t)}</h3>` : `### ${t}`);
  const list = (items) => (html ? `<ul>${items.map((i) => `<li>${i}</li>`).join("")}</ul>` : items.map((i) => `- ${i}`).join("\n"));
  const head = [];
  const tailLabels = [];
  const labelTail = (label) => { while (tailLabels.length < tail.length) tailLabels.push(label); };
  if (profile.legend && claims.length) {
    const order = Array.isArray(profile.marks) ? profile.marks : Object.keys(SIGNS).filter((m) => claims.some((c) => c.mark === m));
    const labels = { ...Object.fromEntries(Object.keys(SIGNS).map((m) => [m, m])), ...(profile.legend.labels || {}) };
    const entries = order.map((m) => `${e(signs[m])} ${e(labels[m])}`).join(" \u00B7 ");
    const typed = profile.types && profile.types.map ? Object.entries(profile.types.map).map(([k, v]) => `${html ? `<span style="color:${v.color}">${SHAPES[v.shape].read}</span>` : SHAPES[v.shape].read} ${e(v.label || k)}`).join(" \u00B7 ") : "";
    const shown = profile.types ? order.map((m) => `${e(SHAPES.circle[m] || signs[m])} ${e(labels[m])}`).join(" \u00B7 ") : entries;
    const text = profile.legend.text.replace("{entries}", shown).replace("{types}", typed);
    (profile.legend.position === "top" ? head : tail).push(html ? `<blockquote><p>${text}</p></blockquote>` : `> ${text}`);
    labelTail("legend");
  }
  if (profile.key && claims.length) {
    tail.push(html ? "<hr>" : "---", heading(profile.key.title));
    if (profile.key.legend) tail.push((html ? (x) => `<p>${x}</p>` : (x) => x)(Object.keys(SIGNS).filter((m) => claims.some((c) => c.mark === m)).map((m) => `${e(signs[m])} ${m}`).join(" \u00B7 ")));
    tail.push(list(claims.map((c) => fill(profile.key.item, c, e))));
    labelTail("claim key");
  }
  if (profile.disclosure && fixed.length) tail.push(heading(profile.disclosure.title), list(fixed.map((f) => fill(profile.disclosure.item, f, e))));
  labelTail("fixed-statement disclosure");
  const title = paper.document.title || paper.paper.title || "";
  const parts = [...head, ...body, ...tail];
  let output;
  if (html) {
    const inner = `<h1>${esc(title)}</h1>\n${parts.join("\n")}\n`;
    output = profile.page === false ? inner : `<!DOCTYPE html>\n<html lang="en"><head><meta charset="utf-8"><title>${esc(title)}</title></head>\n<body>\n<!-- Open in a browser, select all, copy, and paste into the editor. -->\n${inner}</body></html>\n`;
  } else output = `# ${title}\n\n${parts.join("\n\n")}\n`;
  // marks the profile does not draw, and claims whose link fell back from the profile's link: both are
  // reported, never hidden, so the person decides the glyph set and the site
  const undrawn = claims.filter((c) => !c.drawn).map((c) => ({ ref: c.ref, mark: c.mark }));
  const fallback = claims.filter((c) => c.link === "fallback" && typeof profile.link === "string").map((c) => c.ref);
  const labels = [...head.map(() => "legend"), ...bodyLabels, ...tailLabels];
  const email = html && profile.email ? emailReading({ title, parts, labels, profile }) : null;
  return { output, claims: claims.map(({ text, drawn, ...c }) => c), fixed: fixed.map(({ text, ...f }) => f), unresolved, undrawn, link_fallback: fallback, ...(email ? { email: email.reading, preview: email.preview } : {}) };
}

// ---- the email as sent: an estimate of its size and of where Gmail would clip it ----

// Every number here is an estimate the profile states and the reading repeats: Gmail shows about the
// first 102 KB of a message's HTML (secondary: mail-provider help pages, 2026-12-12); Substack rewrites
// each link into its own tracking redirect (secondary: third-party write-ups), counted as link_bytes
// extra per link; template_bytes stands for Substack's header and footer, counted before the post so
// the estimate errs early. A test email is the measurement; this is the forecast.
export function emailReading({ title, parts, labels, profile }) {
  const m = { clip_bytes: 102000, link_bytes: 300, template_bytes: 25000, ...profile.email };
  const size = (x) => new TextEncoder().encode(x).length + (x.match(/<a\s/g) || []).length * m.link_bytes;
  let total = m.template_bytes + size(`<h1>${title}</h1>`);
  let clipAt = -1;
  parts.forEach((x, i) => { total += size(x); if (clipAt < 0 && total > m.clip_bytes) clipAt = i; });
  const links = parts.reduce((n, x) => n + (x.match(/<a\s/g) || []).length, 0);
  const hidden = clipAt < 0 ? [] : [...new Set(labels.slice(clipAt)), "Substack's footer (unsubscribe link)"];
  const reading = {
    estimated_bytes: total, clip_bytes: m.clip_bytes, links, clips: clipAt >= 0,
    clip_falls_in: clipAt < 0 ? null : labels[clipAt], hidden_behind_clip: hidden,
    essay_blocks_shown: (() => { const essay = labels.map((l, i) => [l, i]).filter(([l]) => l.startsWith("section ")); return `${clipAt < 0 ? essay.length : essay.filter(([, i]) => i < clipAt).length} of ${essay.length}`; })(),
    assumptions: { link_bytes: m.link_bytes, template_bytes: m.template_bytes, note: "estimates; send a test email to measure" },
  };
  const line = `<div class="clip">Gmail clips about here (estimate). Below this line the reader sees \u201C[Message clipped] View entire message\u201D.</div>`;
  const shown = parts.map((x, i) => (i === clipAt ? line + x : x)).join("\n");
  const summary = clipAt < 0
    ? `Estimated ${Math.round(total / 1000)} KB of ${Math.round(m.clip_bytes / 1000)} KB: no clip expected. ${links} link(s).`
    : `Estimated ${Math.round(total / 1000)} KB of ${Math.round(m.clip_bytes / 1000)} KB: Gmail would clip in ${esc(labels[clipAt])}; ${reading.essay_blocks_shown} essay blocks show before it. Hidden: ${hidden.map(esc).join(", ")}. ${links} link(s).`;
  const preview = `<!DOCTYPE html>\n<html lang="en"><head><meta charset="utf-8"><title>Email preview: ${esc(title)}</title><style>
body{margin:0;background:#eceae4;font:16px/1.6 Georgia,serif;color:#16181c}
.note{font:14px/1.4 system-ui,sans-serif;background:#fff8d6;border-bottom:1px solid #d8d4c8;padding:.6rem 1rem}
.mail{max-width:600px;margin:1.5rem auto;background:#fff;padding:1.5rem 2rem;border:1px solid #d8d4c8}
.mail a{color:#2f5fd0;text-decoration:none}
.clip{margin:1.5rem -2rem;padding:.5rem 2rem;border-top:2px dashed #b3392c;border-bottom:2px dashed #b3392c;color:#b3392c;font:13px/1.4 system-ui,sans-serif}
.foot{color:#55595f;font:12px/1.4 system-ui,sans-serif;border-top:1px solid #d8d4c8;margin-top:2rem;padding-top:.75rem}
</style></head><body>
<div class="note">Preview, not the post. ${summary} Sizes are estimates (link ${m.link_bytes} B, template ${Math.round(m.template_bytes / 1000)} KB); Substack's own test email is the measurement.</div>
<div class="mail"><h1>${esc(title)}</h1>
${shown}
<div class="foot">Substack's footer goes here: the publication's name, the unsubscribe link, the app badges.</div></div>
</body></html>
`;
  return { reading, preview };
}
