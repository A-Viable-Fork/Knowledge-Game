# The shared design contract

Role: one record of how every EpiStack interface in this repository shows a claim, the contrast it
holds to, and which keys run which commands: the Atlas starfield (`native/`), the web app
(`periphery/`), and Trellising, the writing desk.
Contract: `contract.json` is the record. Each surface keeps its own colours (skins in
`api/skins.js`, themes in `native/assets/themes/`); shapes, the killed rule, contrast floors and
command keys come from here.
Invariant: a surface that drifts from the contract fails a check. Atlas: `cargo test` in `native/`
(`atlas-theme/tests/design_contract.rs`, `atlas-core/tests/design_commands.rs`). Web and Trellising:
`node build/check-design-contract.mjs`, over `api/design-contract.js`.

## What it holds

- `marks.states`: the five claim states (read, secondary, conjecture, killed, question), each with
  its shape; `marks.held`, the ring drawn around any claim held in the private view. No two share a
  shape, so a state never depends on colour alone.
- `marks.killed`: killed claims show in every view, public included, with the halo dimmed and the
  shape and text kept [ruling: operator, 2026-12-11].
- `marks.shapes`: each shape's geometry in a box from -1 to 1, at the half-coverage edge Atlas draws.
- `contrast`: the floors every surface's text and marks meet.
- `commands`: each command's id, key, name, what it does, and the surfaces that offer it. A key is
  taken once across all surfaces.

## Adding to it

A new state, shape or command is added here first, in the same branch as the surface that needs it;
the checks then say which surface still differs. Which kernel record maps to which state is not here:
Atlas keeps that in one function, `claim_state` in `native/crates/atlas-core/src/state.rs`, until
SK-31 is ruled.
