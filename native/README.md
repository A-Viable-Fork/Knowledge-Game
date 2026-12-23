# Atlas starfield, native

A full-screen, zoomable map where each essay is a galaxy. Zooming in turns a galaxy's title into
its parts, then each part's summary, then its full text, then its claims one by one with their
subclaims nested underneath. Every claim is a star beside its own text, sized by how much rests on
it; support (`rests-on`) is drawn as faint lines between stars and listed in the claim card. The
behaviour follows the HTML canvas mock "Atlas starfield" (2026-12-10); this is the same map drawn
natively on the GPU with Bevy.

## Run it on NixOS

From the repository root, with the kernels exported from the mock in `~/mockups/kernels` (they are
draft content and stay out of this repository):

```bash
nix run ./native -- --kernels ~/mockups/kernels
```

The system needs `hardware.graphics.enable = true;` and the NVIDIA driver in its NixOS
configuration: the Vulkan loader finds the driver through `/run/opengl-driver`. The flake builds
and runs here against nixpkgs' own lavapipe; it is untried on NixOS itself.

Other runs: `nix run ./native` (the bundled invented fixture), `--os` (OS mode), `--claim R-NOOUTSIDE`
(arrive at a claim with its card open), `--reduced-motion`, `--support` (start with the support layer on; `U` or the Support lines
button switches it), `--theme NAME` (start in another installed theme; `T` or the Theme
button under the level ladder steps through them), `--theme-settings FILE` (your theme
choices, below). `nix develop ./native` gives a shell
where `cargo run --release -p atlas -- --kernels DIR` works. `atlas --help` lists every flag.

Controls: the wheel zooms about the cursor (Ctrl+wheel faster), a touchpad pinch zooms where winit
reports it as a pinch gesture (not yet tried on GNOME), drag pans, a click on a claim opens its card, a click elsewhere flies one level deeper,
`+` `-` and the arrow keys zoom and pan, Escape closes the card, and dropping a kernel file on the
window adds a galaxy.

## Pins

- **Bevy `=0.20.1`**, checked on crates.io on 2026-12-11: 0.20.1 (2026-10-28) is the newest
  release, a patch on 0.20.0 (2026-10-08). Bevy breaks its API between minor releases, so the
  version is exact and an upgrade is its own pull request. Features: `2d` and `tonemapping_luts`,
  no 3D, audio or Bevy UI.
- **bevy_egui `=0.43.1`**, the release built against Bevy 0.20 (egui 0.36).
- **ttf-parser `=0.25.1`**, **serde `=1.0.228`**; `Cargo.lock` pins the rest.
- **Rust 1.97.1 or newer** (Bevy 0.20's `rust-version`). Built and tested here with 1.100.1; the
  flake's nixpkgs carries 1.99.1.
- **nixpkgs `f13cc2263db2`** (nixos-unstable, 2026-12), pinned by revision in `flake.nix` so the
  first `nix run` locks the same tree this was built against.

## Layout of the code

- `crates/atlas-core/`: no engine, window, GPU or filesystem dependency (it builds for
  `wasm32-unknown-unknown`). `kernel.rs` parses and validates the format, `text.rs` measures and
  wraps words with the bundled font's advances, `layout.rs` places parts, text runs and stars,
  `state.rs` derives the state a theme draws from a claim's mark and its computed standing
  (conjecture or killed, from the generated `<kernel>.standing.json` beside the kernel; the stored
  glyph is read by nothing outside `kernel.rs`), `world.rs` holds the loaded atlas, the cross-kernel index, support in both directions and
  per-galaxy lenses, `zoom.rs` holds the level rules. Kernels arrive through the `KernelSource`
  trait, so a web build supplies its own.
- `crates/atlas-theme/`: the theme layer, engine-free like the core. `ornament.rs` holds
  decoration computed from a finished layout (the galaxy theme's arm dust), `tokens.rs` a theme's
  colours, star shapes, motion and tonemapping as data, `shapes.rs` the star shapes, `glow.rs` and
  `marks.rs` the sizes and strengths of the glows and stars the app draws, `conformance.rs` the
  contrast check, `support.rs` the underground support layer, `registry.rs` the installed themes, `resolve.rs` the per-galaxy choice. Placement is the core's and the same in
  every theme; a theme sees a claim only as a state and a held flag.
- `assets/themes/galaxy.json`: the galaxy theme, the app's colours moved out of it (then softened
  in P2 to pass the contrast check),
  with one shape per state: disc for read, half-filled disc for secondary, ring for conjecture,
  cross for killed, diamond for a question (no state), and a thin outer ring for held.
- `assets/themes/star-chart.json`: a light theme, dark ink on a cream sky with no twinkle, the
  same six shapes, and no tonemapper (a light sky must not use one).
- `crates/atlas/`: the Bevy app. `scene.rs` draws, `input.rs` moves the camera, `ui.rs` draws the
  panels, search and the command palette, `actions.rs` reads the node's actions list, `io.rs` reads directories and dropped files, `capture.rs` runs `--screenshot` and
  `--sweep`.
- `assets/fonts/`: Red Hat Display ExtraBold and Red Hat Text Regular and SemiBold, under the SIL
  Open Font License (`OFL.txt`); compiled into the binary.
- `assets/kernels/sample-kernel-invented.json`: an invented kernel for tests and the default run.

## How text stays sharp at every zoom

All text lives in world space at a fixed world size per level (40, 10, 2.6, 0.7, 0.2) and is laid
out once, by `atlas-core`, from the font's own advances: line breaks and word positions never
depend on the renderer. Each styled run on a line is one `Text2d` entity. Every frame, a visible
run is rasterized at its on-screen size rounded to a power of 1.25 and scaled by the remainder
(at most 1.118x up or down), so glyphs are always drawn near their native size. A run outside the
view or below 5 px is hidden and keeps its last raster size until it returns.

Measured with `--sweep` over the six mock kernels at 1920x1080, zoom 0.3 to 240 and back
(lavapipe, 4 shared CPU cores): see "Text spike" in the pull request and the table below.

| Quantization step | Distinct raster sizes | Glyph atlas memory | Relayouts over the sweep | PostUpdate p50 / p95 / max |
|---|---|---|---|---|
| 1.25x (shipped) | 33 | 33 MiB | 1183 (at most 32 in one frame) | 5.5 / 20.4 / 24.8 ms |
| 1.5x | 22 | 22 MiB | 781 | 5.3 / 20.8 / 27.5 ms |
| 2x | 16 | 16 MiB | 491 | 5.5 / 20.6 / 24.9 ms |

The atlas grows only while new sizes are first met and holds its size on the way back (no
eviction, no thrash). Frames with more than 8 relayouts cost no more in PostUpdate than frames with
none (p50 4.4 against 5.5 ms), so relayout is not the cost; the spread is lavapipe sharing its cores.
Each run's rendered width matches the core's measured width within 1.1% (p5 to p95) and differs
across raster sizes by 0.4% at the median, 1.7% at p95; the worst run drifts 0.28 em. At most 55
runs are visible at once. Frame time on lavapipe (about 340 ms) says nothing about a GPU; `--sweep`
on the target machine gives the real number.

## Screenshots

`docs/screenshots/` holds frames of the invented fixture rendered with `--screenshot` on Mesa
lavapipe at 1600x900: overview, parts and summary, claims with nested subclaims, arrival from
`--claim`, OS mode with a held and a killed claim, a malformed kernel skipped with its message, and
`--reduced-motion`. They show layout, not the real look or speed.

## Checks

```bash
cargo test -p atlas-core -p atlas-theme
```

Parsing (the fixture loads, eight malformed shapes are rejected with a message), layout
determinism (two builds are equal bit for bit; adding six kernels moves no existing node; no two
galaxies overlap), cross-kernel edges resolve when their target arrives, subclaims nest at level 4, and a claim's glyph
or held flag moves no star, run or footprint (every claim of the fixture set to every state).

```bash
atlas --screenshot out.png [--claim ID] [--zoom K] [--size WxH] [--os]
```

renders one settled frame and exits. In a container without a GPU it runs on Mesa lavapipe
(`VK_ICD_FILENAMES=/usr/share/vulkan/icd.d/lvp_icd.json` under Xvfb); lavapipe shows layout, not
the real look or speed.

The `native` job in `.github/workflows/ci.yml` runs these tests, the release build and one
screenshot; until a run is seen green the local run is the check of record (sorry ledger SK-32).

`atlas-theme`'s tests: the arm dust gives the output recorded before it moved out of the core (a
golden hash over ten kernels); dust stays inside its galaxy's footprint (T7); placement is equal
bit for bit in every installed theme (T1, with a doc test that an ornament asking for a mutable
layout does not compile); the theme crate never names the recorded glyph (T2); reduced motion
has every ambient amplitude at zero (T5); the six states have six shape ids and six different
drawings (T6); and the per-galaxy choice is pure, goes default, domain, kernel, then your own
shapes, and refuses shapes that merge two states with the pair named. Each check has a broken
fixture in `crates/atlas-theme/tests/fixtures/` (or, for T7, the old dust) that it must reject.

The contrast check (T3, `tests/contrast.rs`) uses the web app's formula, checked against it on six
colour pairs. It composites what lies behind each line of text, averaged over one em: the sky,
background stars, galaxy glows, arm dust and nearby star halos, at the zooms where the line is fully
shown. Large text (levels 0 and 1) needs 3:1, the rest 4.5:1, every star state's mark 3:1 against
its surround, and panel text 4.5:1 on its fill. The star chart passes with nothing short. The
galaxy theme had 30 places short, mostly the thesis and the titles of galaxies with many parts on
the bright core glow; its core glow went from 0.30 to 0.12, its arm glow from 0.10 to 0.05 and its
star halos from 0.5 to 0.35, and its thesis and headings were brightened, which leaves one: a
star core beside a neighbour's halo at 2.7:1. It is kept in `tests/contrast-baseline.txt`, which
can only shrink: a new shortfall, one that gets worse, or one that is fixed but still listed fails the
test. The check does not model support lines, star cores or the tonemapper; for the galaxy theme,
drawn through one, its numbers are an estimate (see the head of `conformance.rs`).

## Map controls

The card never covers the claim it describes: on a wide window it is a column on the right and the
camera frames the claim in the space left of it; under 900 pixels wide it is a sheet along the
bottom. A trail at the top (all essays, then the essay, part and claim) flies back to any step,
and panning stops before the view leaves the essays; an empty view shows an arrow to the nearest
claim. The arithmetic lives in `atlas-core/src/camera.rs`, and `tests/camera.rs` sweeps window
sizes from 500 to 1920 pixels wide against every starred claim.

Killed claims show in both views, dimmed: the halo drops to 40% while the core keeps its cross and
its strength, and the claim's text is not dimmed (`atlas-theme/tests/killed.rs`).

Search (`/`) matches ids and words in every galaxy the view shows, filtered by claim state; killed
matches are listed dimmed, and Enter flies to the first. The command palette (`P`) lists the map's
commands from one table, `atlas-core/src/commands.rs`, each with its key (`/`, `C` for the focused
claim's card, `M` for This machine, `U`, `T`), then the node's routine actions read at start from
`/etc/research-os/actions.json` (or `--actions FILE`). Enter on an action asks Research_OS's
launcher, a local service at `$XDG_RUNTIME_DIR/research-os/launcher.sock` (or `--launcher SOCKET`),
to open its window, and the app starts no process itself; an action the launcher does not offer
says so and runs from the Research OS menu. `atlas-core/src/launch.rs` holds the wire: one JSON
line asked, one answered. `tests/commands.rs` checks that every command has one key and one
palette entry, that the list is read in Research_OS's shape, and that the app holds no copy of the
list and no way to run a program, with the socket only in the wire's module; `atlas-core
tests/launch.rs` checks the lines asked and the answers read against a stand-in socket.

## This machine

![This machine with nine actions from the Research_OS module and a stub window opener](docs/screenshots/8-this-machine.png)

Press **M**, choose **This machine** next to OS mode or in the palette, or start directly with
`nix run ./native -- --machine`. Escape returns to the essay map. The galaxy uses the current
theme and keeps its actions outside the claim index, search, support links and standing.

Its stars lie in levels, each a row from left to right. **Left** and **right** move along a level, **Up** zooms
into the star you are on and **Down** zooms back out; Up never opens anything. **Enter** opens the star, or goes in where
it holds others. Esc goes out too, and at the top returns to the map. At home, typing finds a star by its name. The mouse
wheel zooms, a click selects, and a second click goes in.

Only the selected id goes to the launcher. What opens has its own window; enter any password only there. A refusal
appears under the star's description. A star that is a switch says on or off under its name, as the launcher last
found it, and neither when it cannot tell. **Refresh** (F5) reads the launcher's list again.

Which area a star sits in comes from `/etc/research-os/levels.json` (`--levels`), which Research_OS writes: `{"schema":
"levels/1", "areas": [...], "covered": [...]}`, where a place has an `id`, a `name`, an `about`, and either the `action`
it opens or the `items` it holds, at most three levels deep. The launcher still decides what there is: a place whose
action it does not list is left out, and an action no place names is shown under More. With no such file every star is in
one row.

**Arrange** moves, hides and marks stars as favourites, and changes the colours, the text size and the motion. This is
the person's own, kept in `~/.config/research-os/starfield.json` (`--arrangement`). It survives updates and undo, and
remembers the place of a part that is removed and comes back. Something newly installed goes last, marked new. A hidden
star is still found by typing. Undo cannot be hidden, and the password mark always comes from the launcher.

`atlas --home` makes this galaxy the whole app, for a computer where it is the first thing a person
sees: nothing lies behind it, so there is no way back to offer, no essay is loaded, and it draws on
input and otherwise about every five seconds. When the launcher offers nothing it exits with 3 before any window
opens, and when only software can draw it exits with 4 before the first picture, since one picture
can then take most of a processor; `--software` runs it anyway. With no graphics driver at all it
exits with 5, and with no display with 6, each with one sentence saying so. In every case the caller
can open something else. `--title TEXT` sets the name at the top and on the window (default "This computer").

`package.nix` builds the app from another nixpkgs as well as from this flake: `callPackage
./native/package.nix { rustPlatform = rustPackages_1_98.rustPlatform; }` where the default rustc is
older than `Cargo.toml` asks for.

From `native/`, `cargo test -p atlas --locked` drives the galaxy against a stand-in socket.
For a layout check, use `atlas --machine --launcher SOCKET --screenshot out.png`. A screenshot
requests only the list.

## The support layer

Switched on, every rests-on link the loaded kernels declare is drawn beneath the stars as a strand,
bridges between galaxies included, at every zoom, in any theme. A strand is as thick as the load
it carries (the claim that rests and everything resting on it: one pixel for one claim, growing
with the log of the load, up to 4.5), stops at the edge of each star's glow, and fades to 15% as
text becomes readable so the web stays faint under paragraphs. With it on, the surface draws only
the focused claim's links. `tests/support.rs` checks that the layer moves no star, that two builds
give the same strands bit for bit, that it draws exactly the declared links, that thickness follows
the load, and that its flow is still under reduced motion; the contrast check runs with it on.

## Themes

Each galaxy resolves its own theme from a settings file given with `--theme-settings`:

```json
{ "default_theme": "galaxy",
  "domains": { "physics": "galaxy" },
  "kernels": { "invented-lighthouse": "galaxy" },
  "shapes": { "held": "ring", "conjecture": "outer-ring" },
  "kernel_shapes": { "invented-lighthouse": { "killed": "diamond", "question": "cross" } } }
```

Later entries win: your default, then a rule by the kernel's `document.domain`, then a choice for
that document id, then your own star shapes for every galaxy, then for that document. Shapes are
`disc`, `half-disc`, `ring`, `cross`, `outer-ring` and `diamond`; a choice that gives two states one
shape is refused, the galaxy keeps your default theme, and the load report says which pair. Installed:
`galaxy`, `star-chart` and `islands`. The settings live with you, never in a kernel file.

`islands` (`assets/themes/islands.json`) is a light map: dark ink on cream land in a pale sea, no
glow, no dust and no tonemapper. Its `land` section, which other themes leave out, names the sea,
the land fill, the coast colour and width, and the province tints (at least four, laid over the
fill at `tint_alpha`). The geometry is `islands.rs`: a galaxy's land and coast, and a province per
part. `province_colours` gives provinces that share a land border different tints, read from the
cells' land-border records. In the contrast check the ground under every other layer is then the
tinted land where a point is on land and the sea elsewhere; themes without land keep the open sky
and their findings. `tests/islands_theme.rs` checks that the theme validates and a palette of three
tints is refused, that neighbouring provinces differ (the golden kernels give each part an island of
its own, so the larger invented kernels INVT13 and INVT14 are where provinces touch), that every
tint over the fill is at least 15 apart in CIE L*a*b* (Delta E 1976) from every state colour, so a
province never reads as a claim state, and that text over land passes with nothing short; each
against a broken fixture. The app draws the land from `land_mesh.rs`: each province filled with its
tint over the land colour, composited in linear light as the contrast check composites it, and the
coast as strips held at `coast_width` screen pixels at every zoom. With the support layer on, a
strand is a solid road where it crosses land and a ferry's dashes over the sea
(`support::roads_and_ferries`, decided at each piece's midpoint). `tests/land_mesh.rs` checks that
the fill tiles the land exactly, borders are the cross-province edges once each, and the build is
deterministic; `tests/roads.rs` that a road is drawn whole, a ferry about half with a gap after every
dash, and land and sea split where the coast is, each against a broken case. The coast line is not
in the contrast model.

## Open questions this code does not settle

- The kernel format defines a claim and link shape outside `vendor/kernel/schema/`, which the
  repository's G0-2 forbids, and its `glyph` is a grade written into the file (sorry ledger SK-31,
  ruled 2026-12-11: the glyph is derived, never stored). Until a gate covers Atlas kernels,
  `build/emit-atlas-standing.mjs` writes each kernel's standing input from that stored glyph once,
  marked generated, and `build/check-atlas-standing.mjs` keeps it fresh; when epistack's record
  type lands, the generator reads the gate instead and nothing in `native/` changes.
- Stars are alpha-blended HDR sprites under bloom, which reads close to additive; true additive
  blending needs a custom 2D material, and Bevy 0.20 moved its 2D material shaders to WESL.
- The panels draw on a second, non-HDR camera, because bevy_egui 0.43's 2D pass runs ahead of the
  HDR post-processing chain and its output is lost when bloom is on.
