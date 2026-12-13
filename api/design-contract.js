// Role: the shared design contract (design/contract.json) as a pure module for the web app and
//   Trellising: how a claim is marked in each state, the killed rule, the contrast floors and the
//   command keys, with an SVG drawing of each mark from the contract's own geometry.
// Contract: DESIGN (the contract, frozen; the block between the markers is written by
//   build/emit-design-contract.mjs from design/contract.json, never by hand). shapeFor(state) ->
//   shape name, or null for an unknown state. markSvg(shape, {size, color, title}) -> an SVG string
//   in a box from -1 to 1; throws on an unknown shape. contractProblems(design) -> every rule the
//   given contract breaks, one sentence each (empty when sound).
// Invariant: PURE. No DOM, no storage, no network. build/check-design-contract.mjs imports this
//   module and fails when DESIGN differs from design/contract.json, so the web app, Trellising and
//   the Atlas starfield (whose cargo tests read the same JSON) cannot drift apart.
"use strict";

// BEGIN CONTRACT
export const DESIGN = deepFreeze({
  "version": 1,
  "marks": {
    "states": {
      "read": {
        "shape": "disc",
        "means": "a claim read at its source"
      },
      "secondary": {
        "shape": "half-disc",
        "means": "a claim taken from a secondary source"
      },
      "conjecture": {
        "shape": "ring",
        "means": "a claim put forward and not yet checked"
      },
      "killed": {
        "shape": "cross",
        "means": "a claim ruled dead, kept on the record"
      },
      "question": {
        "shape": "diamond",
        "means": "a unit that asks rather than claims"
      }
    },
    "held": {
      "shape": "outer-ring",
      "means": "drawn around any claim held in the private view"
    },
    "killed": {
      "halo_dim": 0.4,
      "core_dim": 1,
      "text_dimmed": false,
      "hidden_in_public": false
    },
    "shapes": {
      "disc": {
        "r": 0.91
      },
      "half-disc": {
        "inner": 0.67,
        "outer": 0.95,
        "fill_r": 0.91,
        "filled_half": "left"
      },
      "ring": {
        "inner": 0.67,
        "outer": 0.95
      },
      "cross": {
        "half_width": 0.175,
        "r": 0.92
      },
      "outer-ring": {
        "inner": 0.83,
        "outer": 0.97
      },
      "diamond": {
        "inner": 0.67,
        "outer": 0.95
      }
    }
  },
  "contrast": {
    "text": 4.5,
    "large_text": 3,
    "mark": 3,
    "high_contrast_text": 7,
    "tint_state_delta_e": 15
  },
  "commands": [
    {
      "id": "palette",
      "key": "P",
      "name": "Command palette",
      "about": "open or close this list",
      "surfaces": [
        "atlas"
      ]
    },
    {
      "id": "this-machine",
      "key": "M",
      "name": "This machine",
      "about": "explore actions offered by the local launcher",
      "surfaces": [
        "atlas"
      ]
    },
    {
      "id": "fly-to",
      "key": "/",
      "name": "Fly to a claim",
      "about": "search claims by id or words, then fly to one",
      "surfaces": [
        "atlas"
      ]
    },
    {
      "id": "open-card",
      "key": "C",
      "name": "Open card",
      "about": "open the card of the claim in focus",
      "surfaces": [
        "atlas"
      ]
    },
    {
      "id": "underground",
      "key": "U",
      "name": "Support lines",
      "about": "turn the underground support layer on or off",
      "surfaces": [
        "atlas"
      ]
    },
    {
      "id": "switch-theme",
      "key": "T",
      "name": "Switch theme",
      "about": "move to the next theme",
      "surfaces": [
        "atlas"
      ]
    }
  ]
});
// END CONTRACT

function deepFreeze(o) {
  if (o && typeof o === "object") {
    for (const v of Object.values(o)) deepFreeze(v);
    Object.freeze(o);
  }
  return o;
}

export function shapeFor(state) {
  if (state === "held") return DESIGN.marks.held.shape;
  const s = DESIGN.marks.states[state];
  return s ? s.shape : null;
}

const n = (x) => Number(x.toFixed(4));
const ring = (inner, outer, c) => `<circle cx="0" cy="0" r="${n((inner + outer) / 2)}" fill="none" stroke="${c}" stroke-width="${n(outer - inner)}"/>`;

export function markSvg(shape, { size = 16, color = "currentColor", title } = {}) {
  const g = DESIGN.marks.shapes[shape];
  if (!g) throw new Error(`unknown mark shape: ${shape}`);
  const c = String(color).replace(/[<>"&]/g, "");
  let body;
  switch (shape) {
    case "disc":
      body = `<circle cx="0" cy="0" r="${n(g.r)}" fill="${c}"/>`;
      break;
    case "ring":
    case "outer-ring":
      body = ring(g.inner, g.outer, c);
      break;
    case "half-disc": {
      const side = g.filled_half === "left" ? 0 : 1;
      body = ring(g.inner, g.outer, c) + `<path d="M0,${n(-g.fill_r)} A${n(g.fill_r)},${n(g.fill_r)} 0 0 ${side} 0,${n(g.fill_r)} Z" fill="${c}"/>`;
      break;
    }
    case "cross": {
      const a = n(g.r / Math.SQRT2);
      const w = n(2 * g.half_width);
      body = `<path d="M${-a},${-a} L${a},${a} M${a},${-a} L${-a},${a}" stroke="${c}" stroke-width="${w}" fill="none"/>`;
      break;
    }
    case "diamond": {
      const d = (r) => `M0,${n(-r)} L${n(r)},0 L0,${n(r)} L${n(-r)},0 Z`;
      body = `<path d="${d(g.outer)} ${d(g.inner)}" fill="${c}" fill-rule="evenodd"/>`;
      break;
    }
    default:
      throw new Error(`no drawing for mark shape: ${shape}`);
  }
  const t = title ? `<title>${String(title).replace(/[<>&]/g, "")}</title>` : "";
  return `<svg xmlns="http://www.w3.org/2000/svg" viewBox="-1 -1 2 2" width="${size}" height="${size}" role="img"${title ? "" : ' aria-hidden="true"'}>${t}${body}</svg>`;
}

export function contractProblems(design) {
  const out = [];
  const states = design?.marks?.states ?? {};
  const shapes = design?.marks?.shapes ?? {};
  const used = new Map();
  const all = [...Object.entries(states), ["held", design?.marks?.held ?? {}]];
  for (const [state, s] of all) {
    if (!s.shape) { out.push(`${state} has no shape`); continue; }
    if (!shapes[s.shape]) out.push(`${state}'s shape ${s.shape} has no geometry`);
    if (used.has(s.shape)) out.push(`${state} and ${used.get(s.shape)} share the shape ${s.shape}`);
    else used.set(s.shape, state);
  }
  const k = design?.marks?.killed ?? {};
  if (!(k.halo_dim > 0 && k.halo_dim <= 1)) out.push(`killed.halo_dim ${k.halo_dim} is outside (0, 1]`);
  if (k.hidden_in_public !== false) out.push("killed claims must show in the public view");
  const fl = design?.contrast ?? {};
  for (const role of ["text", "large_text", "mark", "high_contrast_text"]) {
    if (!(fl[role] >= 1)) out.push(`contrast.${role} is missing or below 1`);
  }
  if (fl.text < 4.5) out.push(`contrast.text ${fl.text} is below 4.5:1`);
  if (fl.high_contrast_text < fl.text) out.push("contrast.high_contrast_text is below contrast.text");
  const keys = new Map();
  const ids = new Set();
  for (const c of design?.commands ?? []) {
    if (!c.id || !c.key || !Array.isArray(c.surfaces) || c.surfaces.length === 0) { out.push(`command ${c.id ?? "(no id)"} lacks an id, a key or a surface`); continue; }
    if (ids.has(c.id)) out.push(`command id ${c.id} is listed twice`);
    ids.add(c.id);
    const key = String(c.key).toUpperCase();
    if (keys.has(key)) out.push(`key ${c.key} is taken by both ${keys.get(key)} and ${c.id}`);
    else keys.set(key, c.id);
  }
  return out;
}
