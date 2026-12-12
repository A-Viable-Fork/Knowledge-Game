// Role: reads and writes the block-YAML subset that paper.yaml uses, so the CLI needs no dependency
//   (this repository carries no package manager). Maps, lists, double-quoted strings, plain words,
//   numbers, true, false, null, and the empty forms [] and {}; full-line and trailing comments.
// Contract: emit(value) returns text; parse(text) returns the value or throws an Error naming the
//   line. parse(emit(v)) deep-equals v for every value built from the supported types.
// Invariant: anything outside the subset (anchors, flow collections with content, block scalars,
//   tabs, lists of lists) is refused loudly, never guessed at.
"use strict";

const BARE_KEY = /^[A-Za-z_][A-Za-z0-9_.-]*$/;
const NUMBER = /^-?(0|[1-9][0-9]*)(\.[0-9]+)?([eE][+-]?[0-9]+)?$/;
const PLAIN_UNSAFE = /^[\s\-?:,\[\]{}#&*!|>'"%@`]|:\s|\s#|:$|\s$/;

const isMap = (v) => v !== null && typeof v === "object" && !Array.isArray(v);

function scalar(v) {
  if (v === null) return "null";
  if (typeof v === "boolean") return String(v);
  if (typeof v === "number") {
    if (!Number.isFinite(v)) throw new Error(`yaml-subset: cannot write ${v}`);
    return String(v);
  }
  if (typeof v === "string") return JSON.stringify(v);
  throw new Error(`yaml-subset: cannot write a ${typeof v}`);
}
const key = (k) => (BARE_KEY.test(k) ? k : JSON.stringify(k));

function emitInto(v, indent, out) {
  const pad = " ".repeat(indent);
  if (isMap(v)) {
    for (const [k, x] of Object.entries(v)) {
      if (Array.isArray(x) && x.length === 0) out.push(`${pad}${key(k)}: []`);
      else if (isMap(x) && Object.keys(x).length === 0) out.push(`${pad}${key(k)}: {}`);
      else if (Array.isArray(x) || isMap(x)) { out.push(`${pad}${key(k)}:`); emitInto(x, indent + 2, out); }
      else out.push(`${pad}${key(k)}: ${scalar(x)}`);
    }
  } else if (Array.isArray(v)) {
    for (const x of v) {
      if (Array.isArray(x)) throw new Error("yaml-subset: a list of lists is outside the subset");
      if (isMap(x) && Object.keys(x).length > 0) {
        const inner = [];
        emitInto(x, indent + 2, inner);
        out.push(`${pad}- ${inner[0].slice(indent + 2)}`, ...inner.slice(1));
      } else if (isMap(x)) out.push(`${pad}- {}`);
      else out.push(`${pad}- ${scalar(x)}`);
    }
  } else throw new Error("yaml-subset: the top level must be a map or a list");
}

export function emit(value) {
  const out = [];
  emitInto(value, 0, out);
  return out.join("\n") + "\n";
}

// ---- parse ----

// the end index (exclusive) of a JSON string starting at s[i] === '"'
function stringEnd(s, i) {
  for (let j = i + 1; j < s.length; j++) {
    if (s[j] === "\\") { j++; continue; }
    if (s[j] === '"') return j + 1;
  }
  return -1;
}

function parseScalar(raw, ln) {
  const s = raw.trim();
  if (s.startsWith('"')) {
    const end = stringEnd(s, 0);
    if (end < 0) throw new Error(`yaml-subset: line ${ln}: unterminated string`);
    const rest = s.slice(end).trim();
    if (rest && !rest.startsWith("#")) throw new Error(`yaml-subset: line ${ln}: text after a string`);
    return JSON.parse(s.slice(0, end));
  }
  const hash = s.search(/\s#/);
  const v = (hash >= 0 ? s.slice(0, hash) : s).trim();
  if (v === "[]") return [];
  if (v === "{}") return {};
  if (v === "null" || v === "~") return null;
  if (v === "true") return true;
  if (v === "false") return false;
  if (NUMBER.test(v)) return Number(v);
  if (v === "" || PLAIN_UNSAFE.test(v)) throw new Error(`yaml-subset: line ${ln}: "${v}" needs double quotes`);
  return v;
}

// splits "key: rest" into [key, rest], or returns null when the text is not a map entry
function splitKey(text, ln) {
  if (text.startsWith('"')) {
    const end = stringEnd(text, 0);
    if (end < 0 || text[end] !== ":") return null;
    return [JSON.parse(text.slice(0, end)), text.slice(end + 1)];
  }
  const m = text.match(/^([A-Za-z_][A-Za-z0-9_.-]*):(\s|$)/);
  if (!m) return null;
  return [m[1], text.slice(m[1].length + 1)];
}

export function parse(text) {
  const lines = [];
  text.split(/\r?\n/).forEach((l, n) => {
    if (/^\s*(#.*)?$/.test(l)) return;
    if (/^\s*\t/.test(l)) throw new Error(`yaml-subset: line ${n + 1}: tab indentation`);
    const indent = l.match(/^ */)[0].length;
    lines.push({ indent, text: l.slice(indent).replace(/\s+$/, ""), ln: n + 1 });
  });
  let i = 0;

  function block(indent) {
    const L = lines[i];
    return L.text === "-" || L.text.startsWith("- ") ? list(indent) : map(indent);
  }
  function child(parentIndent, ln) {
    // "key:" followed by "- item" at the key's own indentation is a list, as YAML reads it
    if (i < lines.length && lines[i].indent === parentIndent && (lines[i].text === "-" || lines[i].text.startsWith("- "))) return list(parentIndent);
    if (i >= lines.length || lines[i].indent <= parentIndent) throw new Error(`yaml-subset: line ${ln}: an empty value needs [] , {} or null`);
    return block(lines[i].indent);
  }
  function map(indent) {
    const out = {};
    while (i < lines.length && lines[i].indent === indent) {
      const L = lines[i];
      if (L.text === "-" || L.text.startsWith("- ")) throw new Error(`yaml-subset: line ${L.ln}: a list item inside a map`);
      const kv = splitKey(L.text, L.ln);
      if (!kv) throw new Error(`yaml-subset: line ${L.ln}: expected "key: value"`);
      const [k, rest] = kv;
      if (Object.prototype.hasOwnProperty.call(out, k)) throw new Error(`yaml-subset: line ${L.ln}: duplicate key ${k}`);
      i++;
      out[k] = rest.trim() === "" || rest.trim().startsWith("#") ? child(indent, L.ln) : parseScalar(rest, L.ln);
    }
    if (i < lines.length && lines[i].indent > indent) throw new Error(`yaml-subset: line ${lines[i].ln}: unexpected indentation`);
    return out;
  }
  function list(indent) {
    const out = [];
    while (i < lines.length && lines[i].indent === indent && (lines[i].text === "-" || lines[i].text.startsWith("- "))) {
      const L = lines[i];
      const rest = L.text === "-" ? "" : L.text.slice(2);
      if (rest.trim() === "") { i++; out.push(child(indent, L.ln)); continue; }
      if (rest.startsWith("- ") || rest === "-") throw new Error(`yaml-subset: line ${L.ln}: a list of lists is outside the subset`);
      if (splitKey(rest, L.ln)) {
        // a map that starts on the item's line: re-read that line as the map's first entry
        lines[i] = { indent: indent + 2, text: rest, ln: L.ln };
        out.push(map(indent + 2));
      } else { i++; out.push(parseScalar(rest, L.ln)); }
    }
    if (i < lines.length && lines[i].indent > indent) throw new Error(`yaml-subset: line ${lines[i].ln}: unexpected indentation`);
    return out;
  }

  if (lines.length === 0) return {};
  const v = block(lines[0].indent);
  if (i < lines.length) throw new Error(`yaml-subset: line ${lines[i].ln}: unexpected indentation`);
  return v;
}
