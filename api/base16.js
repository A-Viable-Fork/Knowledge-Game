// Role: imports a Base16 colour scheme as a skin. Base16 names sixteen slots, base00 to base0F: four
//   background shades, four foreground shades, eight accents. This module maps them onto the skin's
//   token roles and installs the result only through api/skins.js's installSkin, which runs
//   api/skin-conformance.js's checkSkinConformance itself.
// Contract: BASE16_SLOTS (the sixteen slot names, in order). parseBase16(input) -> {ok, slots, error}:
//   input is a Base16 YAML text (lines `base00: "rrggbb"`, other keys ignored) or an object of slots;
//   each slot becomes "#rrggbb". base16ToSkin(slots, {id, label}) -> a skin {id, label, gradeAxis,
//   variants: {light, dark}}. installBase16(input, {id, label}) -> {installed, skin, failing,
//   checks}: failing lists every contract check the skin missed, by name and measured value.
// Invariant: pure apart from installSkin's session list; no DOM, no storage, no network. Mapping:
//   card-bg base00 (the default background, where body text sits), paper base01, line base02, ink
//   base05, ink-muted base04, focus base0D, danger base08, on-accent whichever of base00 and base07
//   reads better on base0D. The seven grade roles are an L* ramp from base03 (ungraded) to base0D
//   (constitutive): straight-line steps in CIELAB, so L* moves the same way at every step, and
//   gradeDirection follows it. A scheme is one appearance, so light and dark carry the same tokens.
//   Radius, motion, padding and font come from the Ledger skin.
"use strict";
import { GRADE_ROLES, tokensFor, installSkin, hexToRgb, rgbToHex, contrastRatio } from "./skins.js";

export const BASE16_SLOTS = [
  "base00", "base01", "base02", "base03", "base04", "base05", "base06", "base07",
  "base08", "base09", "base0A", "base0B", "base0C", "base0D", "base0E", "base0F",
];

export function parseBase16(input) {
  let raw = {};
  if (typeof input === "string") {
    for (const line of input.split(/\r?\n/)) {
      const m = /^\s*(base0[0-9A-Fa-f])\s*:\s*["']?#?([0-9A-Fa-f]{6})["']?\s*(#.*)?$/.exec(line);
      if (m) raw[`base0${m[1].slice(5).toUpperCase()}`] = m[2];
    }
  } else if (input && typeof input === "object") {
    raw = input;
  } else {
    return { ok: false, slots: null, error: "a Base16 scheme is a YAML text or an object of slots" };
  }
  const slots = {};
  const missing = [];
  for (const slot of BASE16_SLOTS) {
    const v = raw[slot];
    const m = typeof v === "string" ? /^#?([0-9A-Fa-f]{6})$/.exec(v.trim()) : null;
    if (m) slots[slot] = `#${m[1].toLowerCase()}`; else missing.push(slot);
  }
  if (missing.length) return { ok: false, slots: null, error: `missing or unreadable: ${missing.join(", ")}` };
  return { ok: true, slots, error: null };
}

// ---- sRGB <-> CIELAB (D65), for the grade ramp ----
const lin = (c) => { const v = c / 255; return v <= 0.04045 ? v / 12.92 : Math.pow((v + 0.055) / 1.055, 2.4); };
const unlin = (v) => 255 * (v <= 0.0031308 ? 12.92 * v : 1.055 * Math.pow(v, 1 / 2.4) - 0.055);
const WHITE = [0.95047, 1, 1.08883];
const f = (t) => (t > 216 / 24389 ? Math.cbrt(t) : (24389 / 27 * t + 16) / 116);
const fInv = (t) => (t * t * t > 216 / 24389 ? t * t * t : (116 * t - 16) / (24389 / 27));

function toLab(hex) {
  const { r, g, b } = hexToRgb(hex);
  const R = lin(r), G = lin(g), B = lin(b);
  const X = (0.4124564 * R + 0.3575761 * G + 0.1804375 * B) / WHITE[0];
  const Y = (0.2126729 * R + 0.7151522 * G + 0.072175 * B) / WHITE[1];
  const Z = (0.0193339 * R + 0.119192 * G + 0.9503041 * B) / WHITE[2];
  return [116 * f(Y) - 16, 500 * (f(X) - f(Y)), 200 * (f(Y) - f(Z))];
}

function fromLab([L, a, bb]) {
  const fy = (L + 16) / 116, fx = fy + a / 500, fz = fy - bb / 200;
  const X = fInv(fx) * WHITE[0], Y = fInv(fy) * WHITE[1], Z = fInv(fz) * WHITE[2];
  const R = 3.2404542 * X - 1.5371385 * Y - 0.4985314 * Z;
  const G = -0.969266 * X + 1.8760108 * Y + 0.041556 * Z;
  const B = 0.0556434 * X - 0.2040259 * Y + 1.0572252 * Z;
  const c = (v) => unlin(Math.max(0, Math.min(1, v)));
  return rgbToHex({ r: c(R), g: c(G), b: c(B) });
}

function gradeRamp(from, to) {
  const a = toLab(from), b = toLab(to);
  const n = GRADE_ROLES.length - 1;
  return GRADE_ROLES.map((_, i) => (i === 0 ? from : i === n ? to : fromLab(a.map((v, k) => v + ((b[k] - v) * i) / n))));
}

function shadowOf(hex) {
  const { r, g, b } = hexToRgb(hex);
  return `0 0 0 3px rgba(${r}, ${g}, ${b}, 0.25)`;
}

export function base16ToSkin(slots, { id, label } = {}) {
  const s = slots;
  const ledger = tokensFor("ledger", "light");
  const ramp = gradeRamp(s.base03, s.base0D);
  const onAccent = contrastRatio(s.base00, s.base0D) >= contrastRatio(s.base07, s.base0D) ? s.base00 : s.base07;
  const tokens = {
    paper: s.base01, ink: s.base05, "ink-muted": s.base04, line: s.base02, "card-bg": s.base00,
    focus: s.base0D, danger: s.base08, "on-accent": onAccent,
    ...Object.fromEntries(GRADE_ROLES.map((role, i) => [role, ramp[i]])),
    radius: ledger.radius, motion: ledger.motion, "card-padding": ledger["card-padding"],
    "focus-ring-shadow": shadowOf(s.base0D), "font-family": ledger["font-family"],
    gradeDirection: toLab(s.base0D)[0] >= toLab(s.base03)[0] ? "increasing" : "decreasing",
  };
  return {
    id, label,
    gradeAxis: "an L* ramp from the scheme's base03 to its base0D, imported from a Base16 scheme",
    variants: { light: { ...tokens }, dark: { ...tokens } },
  };
}

export function installBase16(input, { id, label } = {}) {
  const parsed = parseBase16(input);
  if (!parsed.ok) return { installed: false, skin: null, failing: [{ name: "parse", detail: parsed.error }], checks: [] };
  const skin = base16ToSkin(parsed.slots, { id, label });
  const result = installSkin(skin);
  const failing = result.verdict.checks.filter((c) => !c.pass).map((c) => ({ name: c.name, detail: c.detail }));
  if (!result.installed && failing.length === 0) failing.push({ name: "id", detail: result.reason });
  return { installed: result.installed, skin, failing, checks: result.verdict.checks };
}
