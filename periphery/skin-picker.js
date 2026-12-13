// Role: the skin picker (Phase KG-8), on the vault/settings page. Lists every registered skin with a
//   live preview swatch row (surface, text, the grade scale, the accent) drawn from its own light
//   variant's real tokens, never a separate description of them.
// Contract: renderSkinPicker(container, { currentSkin, onChange }). onChange(skinId) persists the
//   choice and re-applies it instantly (periphery/app.js wires the actual DOM application).
//   Under the skins, a density and a motion select offer api/skins.js's DENSITY_PRESETS and
//   MOTION_PRESETS and apply the choice at once through periphery/skin-apply.js's setPresets (kept for
//   the session; nothing here persists it). Below them, a Base16 field takes a pasted scheme and
//   installs it through api/base16.js's installBase16; a refusal shows every contract check it missed,
//   with the measured value. Installed skins are listed with the shipped ones (api/skins.js's
//   allSkins) for the session.
// Invariant: the preview swatches are the skin's own api/skins.js token values, read directly, so a
//   drift between a skin's real colors and its preview is structurally impossible.
"use strict";
import { allSkins, DENSITY_PRESETS, MOTION_PRESETS } from "../api/skins.js";
import { installBase16 } from "../api/base16.js";
import { getPresets, setPresets } from "./skin-apply.js";

function el(tag, attrs, ...children) {
  const node = document.createElement(tag);
  for (const [k, v] of Object.entries(attrs || {})) {
    if (k === "class") node.className = v;
    else if (k.startsWith("on") && typeof v === "function") node.addEventListener(k.slice(2), v);
    else if (v !== undefined && v !== null && v !== false) node.setAttribute(k, v === true ? "" : v);
  }
  for (const c of children) {
    if (c === undefined || c === null || c === false) continue;
    node.appendChild(typeof c === "string" ? document.createTextNode(c) : c);
  }
  return node;
}

const PRESET_LABELS = {
  compact: "Compact", regular: "Regular", comfortable: "Comfortable",
  full: "Full", reduced: "Reduced", none: "None",
};

function renderPresetSelect(label, key, values, current) {
  return el(
    "label",
    { class: "skin-preset" },
    el("span", { class: "skin-preset-label" }, label),
    el(
      "select",
      { name: `skin-preset-${key}`, onchange: (e) => setPresets({ [key]: e.target.value }) },
      ...values.map((v) => el("option", { value: v, selected: v === current ? true : undefined }, PRESET_LABELS[v] || v))
    )
  );
}

function schemeName(text) {
  const m = /^\s*(?:scheme|name)\s*:\s*["']?([^"'\n]+?)["']?\s*$/m.exec(text);
  return m ? m[1].trim() : "";
}

function renderBase16Import(rerender) {
  const field = el("textarea", { class: "skin-base16-input", rows: "6", "aria-label": "Base16 scheme", placeholder: 'base00: "rrggbb"\n...\nbase0F: "rrggbb"' });
  const status = el("p", { class: "skin-base16-status", role: "status" });
  const install = () => {
    const text = field.value;
    const name = schemeName(text) || "Imported scheme";
    const id = `base16-${name.toLowerCase().replace(/[^a-z0-9]+/g, "-").replace(/^-|-$/g, "") || "imported"}`;
    const result = installBase16(text, { id, label: name });
    if (result.installed) { rerender(); return; }
    status.textContent = `Not installed. ${result.failing.map((f) => `${f.name}${f.detail ? ` (${f.detail})` : ""}`).join("; ")}`;
  };
  return el(
    "div",
    { class: "skin-base16" },
    el("h4", {}, "Import a Base16 scheme"),
    el("p", {}, "Paste the sixteen slots, base00 to base0F. The scheme installs only if it passes the same contract as the shipped skins, and it lasts until the app reloads."),
    field,
    el("button", { type: "button", class: "skin-base16-install", onclick: install }, "Install"),
    status
  );
}

const GRADE_ROLES = [
  "grade-ungraded", "grade-asserted", "grade-supported", "grade-corroborated",
  "grade-checked", "grade-independently-rechecked", "grade-constitutive",
];

function renderSwatchRow(tokens) {
  const dot = (hex) => el("span", { class: "skin-swatch-dot", style: `background:${hex}` });
  return el(
    "div",
    { class: "skin-swatch-row", style: `background:${tokens["card-bg"]}; border-color:${tokens.line}` },
    el("span", { class: "skin-swatch-surface", style: `background:${tokens.paper}` }),
    el("span", { class: "skin-swatch-text", style: `color:${tokens.ink}` }, "Aa"),
    el("span", { class: "skin-swatch-grades" }, ...GRADE_ROLES.map((role) => dot(tokens[role]))),
    el("span", { class: "skin-swatch-accent", style: `background:${tokens.focus}` })
  );
}

export function renderSkinPicker(container, { currentSkin, onChange }) {
  const rerender = () => renderSkinPicker(container, { currentSkin, onChange });
  container.innerHTML = "";
  container.appendChild(
    el(
      "div",
      { class: "skin-picker", "aria-label": "Skin" },
      el("h3", {}, "Skin"),
      el(
        "p",
        {},
        "A skin is a token set, never structure: layout, navigation, and behavior stay identical. Light and dark follow the system within whichever skin is chosen. A Base16 scheme can be imported below; other third-party skins are a future renderer-seam concern."
      ),
      el(
        "div",
        { class: "skin-options" },
        ...allSkins().map((skin) =>
          el(
            "label",
            { class: "skin-option" },
            el("input", {
              type: "radio", name: "skin-picker", value: skin.id,
              checked: skin.id === currentSkin ? true : undefined,
              onchange: () => onChange(skin.id),
            }),
            el("span", { class: "skin-option-label" }, skin.label),
            renderSwatchRow(skin.variants.light)
          )
        )
      ),
      el(
        "div",
        { class: "skin-presets" },
        renderPresetSelect("Density", "density", Object.keys(DENSITY_PRESETS), getPresets().density),
        renderPresetSelect("Motion", "motion", MOTION_PRESETS, getPresets().motion)
      ),
      renderBase16Import(rerender)
    )
  );
}
