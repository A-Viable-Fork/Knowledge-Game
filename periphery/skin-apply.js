// Role: applies a skin's tokens to the live document (Phase KG-8). The only place a skin actually
//   touches the DOM; api/skins.js stays pure data, this module is the one periphery-side effect.
// Contract: applySkin(skinId) reads the system's prefers-color-scheme, resolves the matching variant
//   (api/skins.js's resolveVariant), and sets every one of api/skins.js's TOKEN_ROLES as a CSS custom
//   property on document.documentElement. The system's contrast settings are followed within the
//   chosen skin: under (prefers-contrast: more) the variant's high-contrast derivation applies
//   (api/skins.js's highContrastTokensFor, text at 7:1); under (forced-colors: active) every colour
//   token becomes a system colour (api/skins.js's SYSTEM_COLOR_TOKENS). The root's
//   data-skin-contrast records which of "normal", "more" or "forced" is in force.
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
import { tokensFor, resolveVariant, highContrastTokensFor, SYSTEM_COLOR_TOKENS, TOKEN_ROLES } from "../api/skins.js";

const QUERIES = {
  dark: "(prefers-color-scheme: dark)",
  more: "(prefers-contrast: more)",
  forced: "(forced-colors: active)",
};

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
  const root = document.documentElement;
  for (const role of TOKEN_ROLES) {
    root.style.setProperty(`--${role}`, tokens[role]);
  }
  root.dataset.skin = skinId;
  root.dataset.skinVariant = variant;
  root.dataset.skinContrast = mode;
}

export function wireSkinPreference(getSkinId) {
  applySkin(getSkinId());
  if (typeof window !== "undefined" && window.matchMedia) {
    for (const query of Object.values(QUERIES)) {
      window.matchMedia(query).addEventListener("change", () => applySkin(getSkinId()));
    }
  }
}
