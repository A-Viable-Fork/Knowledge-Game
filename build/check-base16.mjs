// Role: verifies the Base16 import. A 16-slot Base16 scheme (base00 to base0F) maps onto the skin's
//   token roles, the seven grade roles become an L* ramp from base03 to base0D, monotone in lattice
//   order, and the result installs only if api/skin-conformance.js's checkSkinConformance passes it.
// Contract: `node build/check-base16.mjs` exits non-zero on any divergence. One invented scheme known
//   to be good must install; one invented scheme whose base05 sits too close to base00 must be
//   refused with the failing pair named.
// Invariant: reads api/base16.js and api/skins.js, the modules the picker runs, and the unchanged skin
//   contract; never a parallel description. Both schemes below are invented for this check and say so.
"use strict";
import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { dirname, join, resolve } from "node:path";

const ROOT = resolve(dirname(fileURLToPath(import.meta.url)), "..");
let fails = 0;
const ok = (c, m) => { console.log(`${c ? "  ok  " : " FAIL "} ${m}`); if (!c) fails++; };
const H = "=".repeat(80);
console.log(H); console.log("CHECK-BASE16: Base16 schemes map onto the token roles and install only through the skin contract"); console.log(H);

// invented, not taken from any published scheme
const GOOD = `scheme: "Invented Night"
base00: "16181d"
base01: "20232a"
base02: "30343d"
base03: "5a606c"
base04: "a3a9b5"
base05: "d6dae2"
base06: "e8ebf0"
base07: "f6f7f9"
base08: "e0707a"
base09: "e3a06a"
base0A: "e6cf7a"
base0B: "8fcf8a"
base0C: "7fd0d0"
base0D: "7aa7f0"
base0E: "c49ae6"
base0F: "c08868"
`;
// invented: the same scheme with its default foreground nearly the background
const BAD = GOOD.replace('base05: "d6dae2"', 'base05: "2a2d34"').replace("Invented Night", "Invented Murk");

let base16 = null, skins = null, conformance = null;
try { base16 = await import(join(ROOT, "api", "base16.js")); } catch (e) { ok(false, `api/base16.js loads (${e.code || e.message})`); }
skins = await import(join(ROOT, "api", "skins.js"));
conformance = await import(join(ROOT, "api", "skin-conformance.js"));

if (base16) {
  const need = ["BASE16_SLOTS", "parseBase16", "base16ToSkin", "installBase16"];
  for (const name of need) ok(name in base16, `api/base16.js exports ${name}`);
  for (const name of ["allSkins", "installSkin"]) ok(name in skins, `api/skins.js exports ${name}`);
}

if (base16 && ["BASE16_SLOTS", "parseBase16", "base16ToSkin", "installBase16"].every((n) => n in base16) && "allSkins" in skins) {
  const { BASE16_SLOTS, parseBase16, base16ToSkin, installBase16 } = base16;
  const { GRADE_ROLES, TOKEN_ROLES, SKINS, allSkins, tokensFor, highContrastTokensFor } = skins;
  const { checkSkinConformance } = conformance;
  ok(BASE16_SLOTS.length === 16 && BASE16_SLOTS[0] === "base00" && BASE16_SLOTS[15] === "base0F", "sixteen slots, base00 to base0F");

  console.log(`\n[parse]`);
  const parsed = parseBase16(GOOD);
  ok(parsed.ok && BASE16_SLOTS.every((s) => /^#[0-9a-f]{6}$/.test(parsed.slots[s])), "the YAML form parses into sixteen #rrggbb slots");
  const fromObject = parseBase16(Object.fromEntries(BASE16_SLOTS.map((s) => [s, parsed.slots[s].slice(1)])));
  ok(fromObject.ok && JSON.stringify(fromObject.slots) === JSON.stringify(parsed.slots), "the object form parses to the same slots");
  const missing = parseBase16(GOOD.replace(/base0E:.*\n/, ""));
  ok(!missing.ok && /base0E/.test(missing.error), `a scheme missing a slot is refused (${missing.error})`);

  console.log(`\n[mapping]`);
  const skin = base16ToSkin(parsed.slots, { id: "base16-invented-night", label: "Invented Night" });
  const t = skin.variants.light;
  ok(TOKEN_ROLES.every((r) => typeof t[r] === "string" && t[r].length > 0), "every token role is declared");
  ok(t["card-bg"] === parsed.slots.base00 && t.ink === parsed.slots.base05 && t["ink-muted"] === parsed.slots.base04, "card-bg, ink and ink-muted come from base00, base05 and base04");
  ok(t.paper === parsed.slots.base01 && t.line === parsed.slots.base02 && t.focus === parsed.slots.base0D && t.danger === parsed.slots.base08, "paper, line, focus and danger come from base01, base02, base0D and base08");
  ok(t["grade-ungraded"] === parsed.slots.base03 && t["grade-constitutive"] === parsed.slots.base0D, "the grade ramp runs from base03 (ungraded) to base0D (constitutive)");
  const lStar = (hex) => { const Y = skins.relativeLuminance(hex); return Y <= 216 / 24389 ? Y * (24389 / 27) : 116 * Math.cbrt(Y) - 16; };
  const ls = GRADE_ROLES.map((r) => lStar(t[r]));
  const dir = Math.sign(ls[6] - ls[0]);
  ok(ls.every((l, i) => i === 0 || Math.sign(l - ls[i - 1]) === dir), `the grade L* is strictly monotone in lattice order (${ls.map((l) => l.toFixed(1)).join(", ")})`);
  ok(t.gradeDirection === (dir > 0 ? "increasing" : "decreasing"), `gradeDirection matches the ramp (${t.gradeDirection})`);
  ok(JSON.stringify(skin.variants.light) === JSON.stringify(skin.variants.dark), "one scheme is one appearance: light and dark carry the same tokens");

  console.log(`\n[known good] installs`);
  const before = allSkins().length;
  const good = installBase16(GOOD, { id: "base16-invented-night", label: "Invented Night" });
  ok(good.installed === true, `installBase16 installs it (${good.failing.map((f) => f.name).join("; ") || "no failing check"})`);
  ok(checkSkinConformance(good.skin).pass, "the installed skin passes checkSkinConformance when re-run here");
  ok(allSkins().length === before + 1 && !!tokensFor("base16-invented-night", "dark"), "the installed skin is listed and resolves");
  ok(!!highContrastTokensFor("base16-invented-night", "light"), "an installed skin has a high-contrast variant too");
  ok(SKINS.length === 2, `the shipped registry is untouched (${SKINS.length} skins)`);

  console.log(`\n[known bad] refused with the failing pair named`);
  const bad = installBase16(BAD, { id: "base16-invented-murk", label: "Invented Murk" });
  ok(bad.installed === false, "installBase16 refuses it");
  const names = bad.failing.map((f) => `${f.name} (${f.detail})`);
  ok(bad.failing.some((f) => /ink vs card-bg/.test(f.name)), `the refusal names the pair: ${names.join("; ") || "nothing"}`);
  ok(!tokensFor("base16-invented-murk", "light") && allSkins().length === before + 1, "the refused skin is not listed");

  console.log(`\n[gate] nothing installs around the contract`);
  const forged = { ...good.skin, id: "base16-forged", variants: { light: { ...good.skin.variants.light, ink: good.skin.variants.light["card-bg"] }, dark: good.skin.variants.dark } };
  const r = skins.installSkin(forged);
  ok(r.installed === false && !tokensFor("base16-forged", "light"), "installSkin re-runs checkSkinConformance itself and refuses a failing skin");
  const clash = skins.installSkin({ ...SKINS[0] });
  ok(clash.installed === false, "installSkin refuses an id a shipped skin already holds");
}

console.log(`\n[wiring] the picker and the offline shell`);
const pickerSrc = readFileSync(join(ROOT, "periphery", "skin-picker.js"), "utf8");
ok(/from "\.\.\/api\/base16\.js"/.test(pickerSrc) && /installBase16\(/.test(pickerSrc), "periphery/skin-picker.js imports Base16 schemes through installBase16");
ok(/allSkins\(\)/.test(pickerSrc), "periphery/skin-picker.js lists installed skins beside the shipped ones");
const swSrc = readFileSync(join(ROOT, "sw.js"), "utf8");
ok(/"api\/base16\.js"/.test(swSrc), "sw.js precaches api/base16.js");

console.log("\n" + H);
console.log(fails === 0 ? "check-base16: OK" : `check-base16: ${fails} FAILURE(S)`);
console.log(H);
process.exit(fails === 0 ? 0 : 1);
