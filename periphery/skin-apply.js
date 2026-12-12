// Role: applies a skin's tokens to the live document (Phase KG-8). The only place a skin actually
//   touches the DOM; api/skins.js stays pure data, this module is the one periphery-side effect.
// Contract: applySkin(skinId) reads the system's prefers-color-scheme, resolves the matching variant
//   (api/skins.js's resolveVariant), and sets every one of api/skins.js's TOKEN_ROLES as a CSS custom
//   property on document.documentElement. The system's contrast settings are followed within the
//   chosen skin: under (prefers-contrast: more) the variant's high-contrast derivation applies
//   (api/skins.js's highContrastTokensFor, text at 7:1); under (forced-colors: active) every colour
//   token becomes a system colour (api/skins.js's SYSTEM_COLOR_TOKENS). The root's
//   data-skin-contrast records which of "normal", "more" or "forced" is in force.
//   setPresets({density, motion}) layers api/skins.js's applyPresets over whatever applySkin resolves
//   and re-applies the last skin; getPresets() returns them. Full motion drops to reduced while the
//   system reports (prefers-reduced-motion: reduce). The root's data-density and data-motion record
//   the presets in force; --space-scale carries the density to app/style.css's spacing. Presets live
//   in this module for the session; persisting them belongs to api/settings.js, not built here.
//   wireSkinPreference() applies the vault's current skin once at boot and re-applies on any system
//   dark/light, contrast or forced-colours change, so a skin always follows the system within itself,
//   never overriding it with a fixed choice.
// Invariant: never writes anything but CSS custom properties and data attributes on the root; touches
//   no storage itself (the caller reads api/settings.js's getSkin() and passes the id in). Applying
//   "ledger" at normal contrast produces the exact values app/style.css's own :root block already
//   declares statically (Ledger's own light variant, preserved byte-for-byte from before this phase);
//   a profile that has explicitly chosen Ledger therefore renders identically whether or not this
//   module has run yet. A fresh profile defaults to "trellis" instead (api/settings.js's getSkin()),
//   so this module's very first call is what paints the new default; there is no static-CSS fallback
//   for it, by design, since Trellis did not exist before this phase.
"use strict";
import { tokensFor, resolveVariant, highContrastTokensFor, applyPresets, SYSTEM_COLOR_TOKENS, TOKEN_ROLES, PRESET_ROLES } from "../api/skins.js";

const QUERIES = {
  dark: "(prefers-color-scheme: dark)",
  more: "(prefers-contrast: more)",
  forced: "(forced-colors: active)",
  reduce: "(prefers-reduced-motion: reduce)",
};

let presets = { density: "regular", motion: "full" };
let lastSkinId = null;

function matches(query) {
  return typeof window !== "undefined" && window.matchMedia ? window.matchMedia(query).matches : false;
}

export function contrastMode() {
  if (matches(QUERIES.forced)) return "forced";
  if (matches(QUERIES.more)) return "more";
  return "normal";
}

export function applySkin(skinId) {
  const variant = resolveVariant(skinId, matches(QUERIES.dark));
  const id = tokensFor(skinId, variant) ? skinId : "ledger";
  const mode = contrastMode();
  let tokens = (mode === "more" && highContrastTokensFor(id, variant)) || tokensFor(id, variant) || tokensFor("ledger", "light");
  if (mode === "forced") tokens = { ...tokens, ...SYSTEM_COLOR_TOKENS };
  const motion = presets.motion === "full" && matches(QUERIES.reduce) ? "reduced" : presets.motion;
  tokens = applyPresets(tokens, { density: presets.density, motion });
  const root = document.documentElement;
  for (const role of [...TOKEN_ROLES, ...PRESET_ROLES]) {
    root.style.setProperty(`--${role}`, tokens[role]);
  }
  root.dataset.skin = skinId;
  root.dataset.skinVariant = variant;
  root.dataset.skinContrast = mode;
  root.dataset.density = presets.density;
  root.dataset.motion = motion;
  lastSkinId = skinId;
}

export function getPresets() {
  return { ...presets };
}

export function setPresets(next) {
  presets = { ...presets, ...next };
  if (lastSkinId !== null) applySkin(lastSkinId);
}

export function wireSkinPreference(getSkinId) {
  applySkin(getSkinId());
  if (typeof window !== "undefined" && window.matchMedia) {
    for (const query of Object.values(QUERIES)) {
      window.matchMedia(query).addEventListener("change", () => applySkin(getSkinId()));
    }
  }
}
