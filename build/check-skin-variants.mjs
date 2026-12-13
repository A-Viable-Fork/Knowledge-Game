// Role: verifies that every skin follows the system's contrast settings. Under prefers-contrast:
//   more, each registered skin resolves to a high-contrast variant whose text tokens reach 7:1 against
//   the surfaces they sit on; under forced-colors: active, the skin hands every colour token to the
//   system palette and app/style.css drops decorative backgrounds.
// Contract: `node build/check-skin-variants.mjs` exits non-zero on any divergence, naming the skin,
//   variant and token pair at fault. It also proves its own teeth: an invented variant whose
//   ink-muted sits at 6.9:1 must be refused.
// Invariant: reads api/skins.js (the same registry and the same high-contrast derivation the runtime
//   applies) and api/skin-conformance.js (the unchanged skin contract); never a parallel description.
//   The high-contrast variant must also pass the ordinary skin contract, so contrast never buys a
//   broken grade scale.
"use strict";
import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { dirname, join, resolve } from "node:path";

const ROOT = resolve(dirname(fileURLToPath(import.meta.url)), "..");
let fails = 0;
const ok = (c, m) => { console.log(`${c ? "  ok  " : " FAIL "} ${m}`); if (!c) fails++; };
const H = "=".repeat(80);
console.log(H); console.log("CHECK-SKIN-VARIANTS: high-contrast variants at 7:1, forced colours"); console.log(H);

const skins = await import(join(ROOT, "api", "skins.js"));
const { checkSkinConformance } = await import(join(ROOT, "api", "skin-conformance.js"));
const { SKINS, TOKEN_ROLES } = skins;
const need = ["highContrastTokensFor", "highContrastFailures", "HIGH_CONTRAST_FLOOR", "HIGH_CONTRAST_PAIRS", "SYSTEM_COLOR_TOKENS", "contrastRatio"];
for (const name of need) ok(name in skins, `api/skins.js exports ${name}`);

if (need.every((n) => n in skins)) {
  const { highContrastTokensFor, highContrastFailures, HIGH_CONTRAST_FLOOR, HIGH_CONTRAST_PAIRS, SYSTEM_COLOR_TOKENS, contrastRatio } = skins;
  ok(HIGH_CONTRAST_FLOOR === 7, `the high-contrast floor is 7:1 (${HIGH_CONTRAST_FLOOR})`);
  for (const role of ["ink", "ink-muted", "danger", "focus", "on-accent"]) {
    ok(HIGH_CONTRAST_PAIRS.some(([fg]) => fg === role), `"${role}" is held to the high-contrast floor as text`);
  }

  for (const skin of SKINS) {
    console.log(`\n[${skin.id}]`);
    const hc = {};
    for (const variant of ["light", "dark"]) {
      const tokens = highContrastTokensFor(skin.id, variant);
      ok(!!tokens, `${variant}: has a high-contrast variant`);
      if (!tokens) continue;
      hc[variant] = tokens;
      for (const [fg, bg] of HIGH_CONTRAST_PAIRS) {
        const r = contrastRatio(tokens[fg], tokens[bg]);
        ok(r !== null && r >= HIGH_CONTRAST_FLOOR, `${variant} high contrast: "${fg}" vs "${bg}" >= 7:1 (${r && r.toFixed(2)})`);
      }
      ok(highContrastFailures(tokens).length === 0, `${variant} high contrast: highContrastFailures finds nothing`);
      const base = skin.variants[variant];
      const sameNonColour = ["radius", "motion", "card-padding", "font-family"].every((r) => tokens[r] === base[r]);
      ok(sameNonColour, `${variant} high contrast: radius, motion, card-padding and font-family unchanged from the skin`);
    }
    if (hc.light && hc.dark) {
      const verdict = checkSkinConformance({ id: `${skin.id}-high-contrast`, variants: hc });
      const failed = verdict.checks.filter((c) => !c.pass).map((c) => `${c.name} (${c.detail})`);
      ok(verdict.pass, `the high-contrast pair passes the ordinary skin contract${failed.length ? `: ${failed.join("; ")}` : ""}`);
    }
    const keys = Object.keys(skin.variants).sort().join(",");
    ok(keys === "dark,light", `the skin's own variants object still holds only light and dark (${keys}): the registry pins its hash`);
  }

  console.log(`\n[fixture] an invented variant at 6.9:1 is refused`);
  const base = highContrastTokensFor("ledger", "light");
  if (base) {
    // invented: a grey on white whose ratio rounds to 6.9, found by search, not taken from any skin
    let grey = null;
    for (let v = 0; v < 256; v++) {
      const hex = "#" + v.toString(16).padStart(2, "0").repeat(3);
      const r = contrastRatio(hex, "#ffffff");
      if (r >= 6.85 && r < 6.95) { grey = hex; break; }
    }
    const fixture = { ...base, paper: "#ffffff", "card-bg": "#ffffff", "ink-muted": grey };
    const r = contrastRatio(fixture["ink-muted"], fixture["card-bg"]);
    ok(grey !== null && r < 7 && r >= 6.85, `fixture ink-muted ${grey} sits at ${r && r.toFixed(2)}:1 on white`);
    const refused = highContrastFailures(fixture);
    ok(refused.some((f) => f.fg === "ink-muted"), `highContrastFailures refuses it, naming ${refused.map((f) => `${f.fg} vs ${f.bg} (${f.ratio.toFixed(2)})`).join(", ") || "nothing"}`);
  }

  console.log(`\n[forced colours] every colour token goes to the system palette`);
  const colourRoles = TOKEN_ROLES.filter((r) => !["radius", "motion", "card-padding", "font-family", "focus-ring-shadow"].includes(r));
  const SYSTEM = new Set(["Canvas", "CanvasText", "LinkText", "VisitedText", "ActiveText", "ButtonFace", "ButtonText", "ButtonBorder", "Field", "FieldText", "Highlight", "HighlightText", "SelectedItem", "SelectedItemText", "Mark", "MarkText", "GrayText", "AccentColor", "AccentColorText"]);
  for (const role of colourRoles) ok(SYSTEM.has(SYSTEM_COLOR_TOKENS[role]), `"${role}" -> ${SYSTEM_COLOR_TOKENS[role]}`);
  ok(SYSTEM_COLOR_TOKENS["focus-ring-shadow"] === "none", `"focus-ring-shadow" -> none (no decorative shadow)`);
}

console.log(`\n[wiring] the apply step and the stylesheet follow the system`);
const applySrc = readFileSync(join(ROOT, "periphery", "skin-apply.js"), "utf8");
ok(/\(prefers-contrast: more\)/.test(applySrc), "periphery/skin-apply.js reads (prefers-contrast: more)");
ok(/\(forced-colors: active\)/.test(applySrc), "periphery/skin-apply.js reads (forced-colors: active)");
ok(/highContrastTokensFor\(/.test(applySrc), "periphery/skin-apply.js applies highContrastTokensFor under more contrast");
ok(/SYSTEM_COLOR_TOKENS/.test(applySrc), "periphery/skin-apply.js applies SYSTEM_COLOR_TOKENS under forced colours");
const styleSrc = readFileSync(join(ROOT, "app", "style.css"), "utf8");
const forced = (styleSrc.match(/@media \(forced-colors: active\) \{[\s\S]*?\n\}/) || [""])[0];
ok(forced.length > 0, "app/style.css has an @media (forced-colors: active) block");
ok(/background-image:\s*none/.test(forced) && /box-shadow:\s*none/.test(forced), "under forced colours, decorative backgrounds and shadows are removed");
ok(!/data-skin/.test(styleSrc), "app/style.css still keys no selector to the active skin");

console.log("\n" + H);
console.log(fails === 0 ? "check-skin-variants: OK" : `check-skin-variants: ${fails} FAILURE(S)`);
console.log(H);
process.exit(fails === 0 ? 0 : 1);
