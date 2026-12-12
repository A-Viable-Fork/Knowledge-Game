// Role: the readiness frontier, read on this side of the membrane. An open gap is a claim the API
//   reports through gaps() (declared exceeds earned) or characterizedGaps() (a terminal with its
//   closing condition); it is a frontier candidate when no other open gap sits in its support cone,
//   so it can be worked now. The cone is the vendored kernel's own supportCone walk.
// Contract: frontierGaps({ gaps, characterizedGaps, links }) -> { frontier_candidates: [identity],
//   open_gaps: [identity] }. gaps and characterizedGaps are the arrays community.api.gaps({}) and
//   community.api.characterizedGaps({}) return (each item carries identity); links is the community's
//   own link list (community.raw.state.links). Both arrays in the result are sorted by identity.
// Invariant: pure and deterministic; computes no grade and decides no gap. A characterized gap is
//   open: it blocks every gap above it and can itself be a candidate. The result is a candidate
//   reading, as the crux's frontier_candidates are, never a verdict on what must be worked first.
"use strict";
import { supportCone } from "../vendor/kernel/analysis/reconciliation.mjs";

const byId = (a, b) => (a < b ? -1 : a > b ? 1 : 0);

export function frontierGaps({ gaps, characterizedGaps, links }) {
  const open = new Set();
  for (const g of gaps || []) open.add(g.identity);
  for (const g of characterizedGaps || []) open.add(g.identity);
  const graph = { links: links || [] };
  const frontier_candidates = [];
  for (const id of [...open].sort(byId)) {
    const { members } = supportCone(graph, id);
    if (![...members].some((m) => m !== id && open.has(m))) frontier_candidates.push(id);
  }
  return { frontier_candidates, open_gaps: [...open].sort(byId) };
}
