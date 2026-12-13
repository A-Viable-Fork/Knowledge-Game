// Role: verifies the density and motion presets that sit on top of any skin. Density scales the card
//   padding and the spacing between blocks; motion is full, reduced or none, and none means every
//   duration token is 0ms.
// Contract: `node build/check-skin-presets.mjs` exits non-zero on any divergence, naming the skin,
//   preset and token at fault. It proves its own teeth: an invented token set under motion "none" that
//   leaves one duration above zero must be refused.
// Invariant: reads api/skins.js's own applyPresets and motionPresetFailures, the functions the runtime
//   applies (periphery/skin-apply.js); never a parallel description. The regular density with full
//   motion must return a skin's tokens unchanged, so the presets cannot shift a skin's own look.
"use strict";
import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { dirname, join, resolve } from "node:path";

const ROOT = resolve(dirname(fileURLToPath(import.meta.url)), "..");
let fails = 0;
const ok = (c, m) => { console.log(`${c ? "  ok  " : " FAIL "} ${m}`); if (!c) fails++; };
const H = "=".repeat(80);
console.log(H); console.log("CHECK-SKIN-PRESETS: density scales spacing, motion none zeroes every duration"); console.log(H);

const skins = await import(join(ROOT, "api", "skins.js"));
const need = ["applyPresets", "motionPresetFailures", "durationMs", "DENSITY_PRESETS", "MOTION_PRESETS", "PRESET_ROLES"];
for (const name of need) ok(name in skins, `api/skins.js exports ${name}`);

const firstLength = (padding) => parseFloat(String(padding).trim().split(/\s+/)[0]);

if (need.every((n) => n in skins)) {
  const { SKINS, TOKEN_ROLES, applyPresets, motionPresetFailures, durationMs, DENSITY_PRESETS, MOTION_PRESETS, PRESET_ROLES } = skins;
  ok(JSON.stringify(MOTION_PRESETS) === JSON.stringify(["full", "reduced", "none"]), `motion presets are full, reduced, none (${MOTION_PRESETS.join(", ")})`);
  ok(DENSITY_PRESETS.regular === 1, "the regular density scales by exactly 1");
  ok(PRESET_ROLES.includes("space-scale"), "the presets add a space-scale property for spacing");
  const densities = Object.keys(DENSITY_PRESETS).sort((a, b) => DENSITY_PRESETS[a] - DENSITY_PRESETS[b]);
  ok(densities.length >= 3, `at least three densities (${densities.join(", ")})`);

  for (const skin of SKINS) {
    console.log(`\n[${skin.id}]`);
    for (const variant of ["light", "dark"]) {
      const base = skin.variants[variant];
      const same = applyPresets(base, { density: "regular", motion: "full" });
      ok(TOKEN_ROLES.every((r) => same[r] === base[r]), `${variant}: regular density with full motion leaves every token as the skin declares it`);

      let prev = -Infinity, monotone = true;
      for (const d of densities) {
        const t = applyPresets(base, { density: d });
        const pad = firstLength(t["card-padding"]);
        if (!(pad > prev)) monotone = false;
        prev = pad;
        ok(String(t["space-scale"]) === String(DENSITY_PRESETS[d]), `${variant} ${d}: space-scale is ${DENSITY_PRESETS[d]} (${t["space-scale"]})`);
        ok(t["card-padding"].trim().split(/\s+/).length === base["card-padding"].trim().split(/\s+/).length, `${variant} ${d}: card-padding keeps its shape (${t["card-padding"]})`);
      }
      ok(monotone, `${variant}: card-padding grows with density (${densities.join(" < ")})`);

      const none = applyPresets(base, { motion: "none" });
      const durations = Object.entries(none).filter(([, v]) => durationMs(v) !== null);
      ok(durations.length > 0 && durations.some(([k]) => k === "motion"), `${variant} none: the motion token is a duration (${durations.map(([k, v]) => `${k}=${v}`).join(", ")})`);
      ok(durations.every(([, v]) => v === "0ms"), `${variant} none: every duration token is 0ms`);
      ok(motionPresetFailures(none, "none").length === 0, `${variant} none: motionPresetFailures finds nothing`);

      const reduced = applyPresets(base, { motion: "reduced" });
      ok(motionPresetFailures(reduced, "reduced").length === 0, `${variant} reduced: motionPresetFailures finds nothing (motion=${reduced.motion})`);
      ok(durationMs(reduced.motion) <= durationMs(base.motion), `${variant} reduced: no duration grows`);
    }
  }

  console.log(`\n[fixture] a "none" token set that leaves one duration above zero is refused`);
  // invented: a second duration token that a careless preset could forget to zero
  const fixture = { ...applyPresets(SKINS[0].variants.light, { motion: "none" }), "motion-slow": "240ms" };
  const refused = motionPresetFailures(fixture, "none");
  ok(refused.length === 1 && refused[0].role === "motion-slow", `motionPresetFailures refuses it, naming ${refused.map((f) => `${f.role}=${f.value}`).join(", ") || "nothing"}`);
  const fixed = applyPresets(fixture, { motion: "none" });
  ok(fixed["motion-slow"] === "0ms", `applyPresets itself zeroes the extra duration too (${fixed["motion-slow"]})`);
}

console.log(`\n[wiring] the apply step, the stylesheet and the picker`);
const applySrc = readFileSync(join(ROOT, "periphery", "skin-apply.js"), "utf8");
ok(/applyPresets\(/.test(applySrc), "periphery/skin-apply.js applies the presets");
ok(/\(prefers-reduced-motion: reduce\)/.test(applySrc), "periphery/skin-apply.js lets the system's reduced motion lower full to reduced");
ok(/PRESET_ROLES/.test(applySrc) && /dataset\.motion/.test(applySrc) && /dataset\.density/.test(applySrc), "periphery/skin-apply.js sets the preset properties and data-motion, data-density");
const styleSrc = readFileSync(join(ROOT, "app", "style.css"), "utf8");
ok((styleSrc.match(/var\(--space-scale/g) || []).length >= 3, "app/style.css scales its block spacing by --space-scale");
ok(/:root\[data-motion="none"\][^{]*\{[^}]*transition:\s*none/.test(styleSrc), "app/style.css turns transitions off under data-motion=none");
ok(/:root\[data-motion="reduced"\][^{]*\.app-header[^{]*\{[^}]*transition:\s*none/.test(styleSrc), "app/style.css stops the header's movement under data-motion=reduced");
const pickerSrc = readFileSync(join(ROOT, "periphery", "skin-picker.js"), "utf8");
ok(/DENSITY_PRESETS/.test(pickerSrc) && /MOTION_PRESETS/.test(pickerSrc) && /setPresets\(/.test(pickerSrc), "periphery/skin-picker.js offers every density and motion preset");

console.log("\n" + H);
console.log(fails === 0 ? "check-skin-presets: OK" : `check-skin-presets: ${fails} FAILURE(S)`);
console.log(H);
process.exit(fails === 0 ? 0 : 1);
