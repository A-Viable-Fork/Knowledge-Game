# The Knowledge Game

A set of interfaces over the [EpiStack protocol](https://github.com/A-Viable-Fork/epistack): each way of reading, ranking, mapping or writing against a typed, graded claim graph is one surface among several, over one vendored kernel and one membrane. The first surface is a mobile feed you can point at a community of claims: scroll it, question it, contribute to it, or found a community of your own. The starfield (`native/`) maps essays as galaxies of claims. A writing desk, where a paper is scaffolded from kernels and written against them, is planned.

<!-- layers:begin -->
## Where this fits

The Knowledge Game is a set of interfaces for anyone reading or contributing to a community's typed claim graph. Every grade it shows is recomputed on the reader's own device from the published snapshot, the reader sets and can inspect the ranking, and any other client built from the public API can do everything it does. It builds on a claim protocol ([epistack](https://github.com/A-Viable-Fork/epistack)).
<!-- layers:end -->

The kernel runs on your device. When a surface shows you a claim's standing, nothing decided it for you: your device fetched the community's snapshot, verified its hash, and recomputed every grade from the claim's own support structure. No server computes a grade, so no server could lie to you about one. A surface may use a server for something else (a declared call to an outside service, live collaboration), declared in `manifests/network.json` like every other destination.

The feed is a static web app that installs from the browser menu, wrapped for Android as a Trusted Web Activity over the same deployment. Browsing requires no account, ever. The machinery is general: a community is data (a snapshot, a card, its parameters and its own check), and every surface reads any community published in that form.

Where it is served, which communities are founded, and what is built against the specification are in [`trellis/status-ledger.md`](trellis/status-ledger.md), the single source of build truth; open gaps are in [`trellis/sorry-ledger.md`](trellis/sorry-ledger.md). The design is [`docs/specification.md`](docs/specification.md), governed by [`trellis/governing-trellis.md`](trellis/governing-trellis.md).

## What is different here

**The algorithm answers to you.** The feed's ranking objective is a visible vector you set: learn efficiently, strongest opposition, unresolved questions, recent changes, or your own weighting. Every card answers "why am I seeing this." Turn ranking off and the feed drops to a declared deterministic order. Behavioral observation is opt-in and off by default; off means not collected. Ranking provably cannot touch a grade: a mechanical check fuzzes arbitrary objectives and asserts every grade and certificate byte-identical.

**Standing is computed, never voted.** There are no likes and no popularity-derived grades. A claim's grade recomputes from what supports it, on your device, and comments are a separate thing entirely: discussion threads that carry no grade and can never be cited as support, so talking never masquerades as evidence.

**Three states, never conflated.** Gate-passed means a contribution's structure holds. Admitted means a community took it into its store. Semantically accepted means people, attributably, judged it sound. No screen in this app renders one as another, and a mechanical check enforces the wording.

**This client is unprivileged, provably.** It holds no capability any client with the snapshot lacks. A minimal independent client, built in CI from the vendored public api alone, reproduces every capability of this app against the same published artifacts, reading and writing. Communities founded here contain no reference to this app; a check greps for it. If you can build a better client, nothing stops you, including us.

**Extensions load through a theorem.** Third-party rankers and renderers install by content hash and run sandboxed; install-time conformance runs the same fuzz that binds our own ranker, so an extension that could move a grade does not load. Our default ranker ships as the first extension, through the same public path.

## Two worked examples

**Rank a feed, and ask why.** Load a community's snapshot, read every claim with its recomputed grade, and order the feed two ways: with no objective, and with "learn efficiently" (claims many others rest on come first).

```js
// rank.mjs, at the repository root: node rank.mjs
import { readFileSync } from "node:fs";
import { createLocalProvider } from "./vendor/api/providers/local-provider.mjs";
import { createClientApi } from "./vendor/api/client-api.mjs";
import { orderByObjective, explainPosition } from "./api/ranking.js";

const raw = JSON.parse(readFileSync("app/fixtures/math.snapshot.json", "utf8"));
const api = createClientApi(createLocalProvider(raw));
const rows = api.read({});
for (const weights of [{}, { "learn-efficiently": 1 }]) {
  console.log(JSON.stringify(weights));
  orderByObjective(rows, weights, raw.state, {}).slice(0, 2)
    .forEach((r, i) => console.log(`  ${r.statement.slice(0, 50)}...\n    why: ${explainPosition(r, i)}`));
}
```

```
{}
  THEOREM (join idempotent): join(a, a) = a for ever...
    why: null order: grounding, then recency, position 0
  PROPERTY (untyped floor, fork restores): a crossin...
    why: null order: grounding, then recency, position 1
{"learn-efficiently":1}
  AXIOM (the grade set): the confidence order has th...
    why: position 0: learn-efficiently (+1.00)
  AXIOM (the partial order): on the collapsed workin...
    why: position 1: learn-efficiently (+1.00)
```

With no objective the feed falls back to a declared order. With one, the axioms everything else rests on rise to the top, and each card can say which component put it there and by how much.

**Prove the ranking cannot move a grade.** The check fuzzes objective vectors over two communities and compares everything a grade depends on before and after:

```
$ node build/check-ranking-separation.mjs
[1] fuzzing objective vectors over both fixtures: no grade, receipt read, or support structure moves
  ok   knowledge-game: the raw snapshot (entries, links, sources, kinds) is byte-identical after 25 ranking passes
  ok   knowledge-game: api.read() (every grade) is byte-identical after 25 ranking passes
  ...
  ok   math: api.gaps() is byte-identical after 25 ranking passes
```

Ranking changes positions and nothing else, so a reader who sets their own objective sees the same grades as everyone else.

## The repository accounts for itself

This repo carries a governance kernel generated by the protocol's own tooling. Its claims describe this app's behavior: ranking cannot modify standing, profile data cannot enter a public patch, no undeclared network egress, the periphery imports no kernel module, and the rest. Every claim was entered bare at its honest floor and earned its grade when a named check landed; the gate computed every standing shown, none was assigned by hand. The commit history walks the protocol's six-stage workflow and `trellis/stage-manifest.json` is the machine-checked record. What a check does not yet verify is characterized in `trellis/sorry-ledger.md` with a closing condition, and `trellis/status-ledger.md` draws the built/specified line per item.

## Architecture in brief

One trust boundary, one direction: `periphery/` -> `api/` -> vendored kernel, statically enforced. The upstream substrate is pinned by commit and hash-locked (`upstream/lock.json`, verified on every build). Public kernel data and private personal data are structurally separate: everything durable about you lives in `vault/`, local, exportable, deletable, and a fuzz check proves vault contents cannot serialize into a public contribution. Capabilities the protocol specifies upstream (credentials and identity presentation, durable patch history, live remote providers, the standing economy) enter through explicit seams: the app builds against the interface with an honest null implementation, so when upstream lands one the upgrade is a swap behind the seam, and `build/check-seams.mjs` holds that nothing crosses a seam except through it.

## Run, verify, fork

Local: clone with `--recurse-submodules`, serve the repo root with any static file server, open `app/`. No build step exists; what you read is what ships.

Verify: `node build/check-substrate.mjs` proves the vendored substrate matches the lock; the full `build/check-*.mjs` suite is what CI runs; `manifests/` carries build provenance and the artifact hash. A hash proves identity, not good behavior; the governance claims and their checks are the behavior story.

Fork: everything here is GPL-3.0, per the repository's own `LICENSE` file. The community you found belongs to you, not to this app.

## Communities

A founded community lives under `communities/<name>/`, self-contained with its own vendored copy and its own `build/check.mjs`; `rooms/` carries room cards. Its card, snapshot and contribution path are in its directory, and contributions arrive as pull requests whose gate re-runs in CI. Mechanical claims are grounded by checks; evaluative claims sit at their honest floor until people, attributably, judge them sound.

This repository standardizes what must be shared for its artifacts to compose. It does not standardize what should remain local: personal objectives, semantic judgment, participant governance, or community purpose. Founding a community means setting those, and the founding flow is that sentence made into a screen.

## Layout

| Path | Holds |
|---|---|
| `periphery/` | the PWA views and producers; reaches the kernel only through `api/` |
| `api/` | the membrane: provider adapters, the contribution path, ranking, settings, the seams |
| `vendor/`, `upstream/` | the pinned EpiStack substrate, copied from the `upstream/epistack` submodule by `build/vendor-extract.mjs` and locked in `upstream/lock.json` |
| `vault/` | local personal data, exportable and deletable, structurally separate from public data |
| `kernel/governance/` | this repository's own governance kernel, generated through the vendored scaffolder |
| `communities/` | founded communities, each self-contained, and `rooms/` cards |
| `app/`, `index.html`, `sw.js` | the app entry, styles, icons and snapshot fixtures; the human entrance; the service worker |
| `build/` | the checks and the generators |
| `manifests/` | capability, network and build-provenance declarations |
| `android/` | the Trusted Web Activity wrapper |
| `native/` | the native Atlas starfield (Rust, Bevy): `atlas-core` (kernel format, deterministic layout, zoom rules) and `atlas` (the GPU app), a Nix flake, fonts and an invented fixture kernel; its checks are `cargo test`, outside the node suite (`native/README.md`) |
| `trellis/` | governing trellis, design axioms, sorry and status ledgers, stage manifest, parameters register, exclusion reservoir |
| `docs/` | specification, architectural reading, status report, invitation, blast radius |

## Checks

Each `build/check-*.mjs` script checks one property and exits non-zero naming its violation; `.github/workflows/ci.yml` lists the suite in order, then runs each founded community's own `build/check.mjs` and confirms `node build/emit-fixtures.mjs` and `node build/emit-rooms.mjs` reproduce what is committed. The checks need the submodule and full history (`check-stages` reads git history against `trellis/stage-manifest.json`). Agents start from `CLAUDE.md` (or `AGENTS.md`).
