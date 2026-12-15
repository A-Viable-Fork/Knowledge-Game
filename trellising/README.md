# Trellising

Trellising is the writing desk: a per-paper workspace where kernels are plugged in at pins, their claims are ordered into a scaffold, and the prose is written against it with every link to the claim graph kept true. It is one surface of Knowledge-Game, the hub of epistack interfaces. Build status lives in `trellis/status-ledger.md`; this file says what the parts are.

## One command set, two faces

Every function is a command that takes flags or a JSON object and prints one JSON object. People and agents use the same commands; the interface, when it exists, calls them too. Each command passes the paper's permission table before it touches a file, and each run against a paper appends one line to `trellising.log.ndjson` with its actor, outcome and the hash of the table in force.

```
node trellising/cli.mjs commands
node trellising/cli.mjs paper init --paper ./my-paper --actor author --id my-paper --title "An invented paper"
node trellising/cli.mjs kernel add --paper ./my-paper --actor author --name race --repo A-Viable-Fork/The_Race --pin <40-character commit> --clone ../The_Race
node trellising/cli.mjs pack make --paper ./my-paper --actor author --id race-trap --members race,trap
node trellising/cli.mjs section add --paper ./my-paper --actor author --id why --title "Why there is a race"
node trellising/cli.mjs claim select --paper ./my-paper --actor author --section why --claim race:QN6 --role premise
node trellising/cli.mjs claim order --paper ./my-paper --actor author --section why --claim race:QN6 --to 0
node trellising/cli.mjs link add --paper ./my-paper --actor author --section why --paragraph 1 --claim race:QN6 --clones race=../The_Race
node trellising/cli.mjs flag list --paper ./my-paper --actor author --clones race=../The_Race
node trellising/cli.mjs flag clear --paper ./my-paper --actor author --section why --claim race:QN6 --keep yes
node trellising/cli.mjs permissions set --paper ./my-paper --actor author --function claim.order --for model --cell allow-with-reason
node trellising/cli.mjs paper check --paper ./my-paper --actor author --clones race=../The_Race,trap=../A_Thermodynamic_Trap
echo '{"id":"race-only","members":["race"]}' | node trellising/cli.mjs pack make --paper ./my-paper --actor model --actor-id agent-1 --reason "scoping part 1" --stdin
```

The last line works once the table opens `pack.make` to models with `allow-with-reason`; under an empty table it is refused. Exit codes: 0 done, 1 refused (by the table or by a rule the paper keeps), 2 usage. `TRELLISING_ACTOR` sets the actor class for a session.

## The paper bank

`paper.yaml` holds references, order and roles; claim text stays in the kernels at their pins. Its schema is `schema/paper.schema.json`, drafted from the epistack inbound proposal `docs/inbound/2026-12-12-trellising-formats.md` (TF-1 to TF-4, epistack branch `claude/trellising-formats`), and it changes when that intake rules. The file is written in a small YAML subset (`lib/yaml-subset.mjs`): maps, lists, quoted strings, plain words, numbers, booleans, null. Anything outside it is refused with its line number.

- `kernels`: each kernel at a full commit pin; its `name` is the claim namespace, so The_Race's QN6 is `race:QN6`. `entry` is its claims file and `bank` its phrasing bank (`phrasing/bank.yaml` when absent).
- `packs`: named groups of kernels. The join is `federation` by default (epistack [3.3]: each member keeps its own standing), `compose` with a host (every other member floors to ungraded), or `composite` over a shared schema.
- `document`: the paper's parts and units in reading order. No glyph is stored; it is derived from the gate result and the claim's mark (Knowledge-Game SK-31) [ruling: operator, 2026-12-11].
- `permissions`: function by actor class (author, collaborator, model), each cell `allow`, `allow-with-reason` or `deny`. A paper starts with no cells set and no preset [ruling: operator, 2026-12-11]. An empty cell is allow for the author and deny for collaborators and models [ruling: operator, 2026-12-12]. Actor classes are self-declared until per-agent accounts bind them (SK-35).

## The manuscript, links and flags

Each section's prose is `manuscript/<section>.md`, Pandoc Markdown. `[@race:QN6]` is a claim reference (Pandoc citation syntax, so compile can render or strip it) and `{{race:PB-001}}` a fixed statement from a phrasing bank. Both are scaffold; every other character is prose. `link add` inserts a reference and writes `links.ndjson` with the paragraph's prose hash and the claim's version at the pin (a hash of its item in the claims file and its block in `standing.yaml`). Because the hash is over prose only, adding or moving tokens never changes it, and a link command that would change prose is refused.

`flag list` computes, never stores: passage edited (the paragraph's prose changed since the link was confirmed), upstream changed (the claim's version at the current pin differs), claim gone (the pin no longer holds the claim; it blocks), unrecorded (a token typed by hand with no ledger entry), token removed (logged), and chronic (flagged and confirmed three times). `flag clear --keep yes` re-confirms; `--keep no` removes the token and its link and leaves the prose alone.

`permissions set` changes one cell or imports a preset file, and appends each change to `permissions.journal.ndjson`, each line carrying the hash of the line before and the table hash before and after. Signing those lines is Research_OS's part (`src/record.mjs`). `prose classify` says whether a change between two versions of a section touched prose, scaffold or both; it is the test a paper repository's gate runs on every commit.

## Exports

`compile --export <profile> --clones race=<path> --out piece.html` renders the manuscript through an export profile. A profile is one JSON file: its `format` (html or markdown), a template for a claim reference, one for a fixed statement and one for an unresolved reference, an optional section heading, an optional claim key and an optional disclosure of fixed statements, optional `signs` that replace the default characters, and optional `sites`, a claim page template per kernel. Built in: `substack` (HTML to open in a browser, select all, copy and paste into the Substack editor) and `markdown`. A paper adds its own as `exports/<name>.json`; `export list` shows every profile the paper can use and `export check` names what is wrong with one.

Each claim reference renders as its sign, the mark drawn as a character, linked to its claim page. The marks are the design contract's (`design/contract.json`): read ●, secondary ◐, conjecture ○, killed ✕, question ◇. The mark is derived at compile from the kernel at its pin and never stored: killed when `standing.yaml` says so, question when the claim ends in a question mark, conjecture for the conjecture register, secondary while a `missing:` source is owed, read otherwise (a generated rule, the author's to keep or change). The claim page is the profile's `sites` entry, then the kernel's `site` (`kernel add --site https://.../{id}`), then the claim's line in its claims file on GitHub at the pin. Signs are characters because Substack's editor drops SVG and CSS on paste.

The built-in `substack` profile follows the Substack plan (Funding overview, 2026-12-09): one grade glyph per claim, ● read, ◐ secondary, ○ conjecture (`marks`), a legend callout at the top (`legend`), and each glyph linked to that claim in the Knowledge Game by the app's deep link, `link` with `{community}` and `{identity}`. A claim's identity is its epistack identity in the community the post lands in; the paper supplies them in `identities.json` (`{"race:QN1": "<64 hex>"}`) once that community holds the claims. Until then a claim links through the fallback chain, and compile lists every such claim in `link_fallback`. A claim whose mark the profile does not draw (killed, question) still renders with the default sign and is listed in `undrawn`. The glyph set, legend wording, community and site are the author's [ruling owed: author]; each is one field of the profile.

`substack-typed` draws the claim's type too: the glyph's fill is its mark (full read, half secondary, empty conjecture), its shape is its kind (circle, square, diamond, triangle, set in the profile's `types` map from a claims-file field) and its color repeats the kind. The check refuses two types on one shape, so type never rides on color alone. Two weak links, read 2026-12-12 and unmeasured in a mail client: the half-filled glyphs (◐ ◧ ⬖ ◭) are missing from common text fonts and fall back to another font at another size, and whether Substack keeps a pasted color, and what Gmail's dark mode does to it, is unknown.

`compile --export substack --preview email.html` shows the post as an email before it is sent: the post at email width, Substack's footer as a placeholder, and a dashed line where Gmail would clip it. The result's `email` reading gives the estimated size, the link count, where the clip falls, how many essay blocks show before it, and what hides behind it. Every number is an estimate the profile's `email` section states (Gmail's clip at about 102 KB of HTML, a few hundred bytes added per link by Substack's redirect, a template allowance counted before the post so the estimate errs early). Substack's own test email is the measurement.

## The desk

`node trellising/desk/serve.mjs --paper <dir> --clones race=<path>` serves the desk at http://127.0.0.1:4170/ on this machine only. Every action on it runs one Trellising command as the configured actor (`--actor`, author by default), and the status line shows the command an agent would type for the same act, so the desk and an agent have the same powers under the same table.

Write in the editor; it saves through `prose write`, which refuses an edit that adds or drops a token. Type `@` where a claim belongs, a few words or an id, and Enter: the desk saves, then runs `link add --at` at that point. The claim panel's Link and Place buttons do the same at the cursor for a claim or a fixed statement. If an edit deletes a token, the desk offers to unlink what was removed through `link remove` or `fixed remove`. Flags list beside the section with Still carries it (`flag clear --keep yes`), Unlink and Show; the Read tab shows the text with each reference drawn in the chosen view and a margin mark on flagged paragraphs. The view menu is the catalogue in `desk/views.js` (sign, sign and id, sign and words, card); the Export panel compiles through any profile `export list` shows.

Right-click anywhere on the desk (long-press on a phone, or a two-finger long-press inside a text field) to leave a note at that place; Ctrl+right-click keeps the browser's menu for spellcheck. The note is kept through `note add` in the paper's `ui-notes.ndjson` with where it was left: the build, the view, the element's path and nearby text, and the point. The Notes button shows every note as a numbered marker where it was left; a marker opens its note. The record (`api/ui-notes.js`) and the gesture (`periphery/ui-notes.js`) are written for any surface, which supplies only where notes are kept.

## Layout

- `core/commands.mjs`: the command table and every command, over an io object (the paper's files, files outside it, kernels at pins, the built-in exports, the clock). It imports no platform module, so the same commands run behind the command line, the desk and the phone app.
- `node/io.mjs`: the desktop io: a paper is a folder, a kernel is a git clone read at its pin.
- `cli.mjs`: the command line: parses argv and runs the core over the desktop io.
- `lib/hash.mjs`: sha256, from the vendored pure implementation (`vendor/kernel/schema/sha256.mjs`), so hashes match node:crypto's everywhere.
- `lib/paper.mjs`: the paper as data and its validator. `lib/permissions.mjs`: the functions, actor classes and the one decision. `lib/yaml-subset.mjs`: the file format.
- `lib/manuscript.mjs`: paragraphs, tokens, prose and the classifier. `lib/ledger.mjs`: the link ledger and the flags.
- `lib/kernel-read.mjs`: reads claim and bank ids at a pin through a reader the io supplies (a git clone on a desktop), for `paper check`. It reads the `  - id: X` list layout The_Race and A_Thermodynamic_Trap use; a file in another layout resolves nothing, so its references fail rather than pass.
- `lib/compile.mjs`: the claim field reader, the mark rule, export profiles and the renderer. `exports/`: the built-in profiles.
- `desk/`: the desk: `serve.mjs` (local server over the CLI), `index.html`, `desk.js`, `desk.css`, `views.js` (the claim views catalogue). Marks are drawn by `api/design-contract.js`, colors come from `app/style.css` tokens.
- `schema/paper.schema.json`: the paper bank schema.
- The check is `build/check-trellising.mjs`.
