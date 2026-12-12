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
node trellising/cli.mjs paper check --paper ./my-paper --actor author --clones race=../The_Race,trap=../A_Thermodynamic_Trap
echo '{"id":"race-only","members":["race"]}' | node trellising/cli.mjs pack make --paper ./my-paper --actor model --actor-id agent-1 --reason "scoping part 1" --stdin
```

The last line works once the table opens `pack.make` to models with `allow-with-reason`; under an empty table it is refused. Exit codes: 0 done, 1 refused (by the table or by a rule the paper keeps), 2 usage. `TRELLISING_ACTOR` sets the actor class for a session.

## The paper bank

`paper.yaml` holds references, order and roles; claim text stays in the kernels at their pins. Its schema is `schema/paper.schema.json`, drafted from the epistack inbound proposal `docs/inbound/2026-12-12-trellising-formats.md` (TF-1 to TF-4, epistack branch `claude/trellising-formats`), and it changes when that intake rules. The file is written in a small YAML subset (`lib/yaml-subset.mjs`): maps, lists, quoted strings, plain words, numbers, booleans, null. Anything outside it is refused with its line number.

- `kernels`: each kernel at a full commit pin; its `name` is the claim namespace, so The_Race's QN6 is `race:QN6`. `entry` is its claims file and `bank` its phrasing bank (`phrasing/bank.yaml` when absent).
- `packs`: named groups of kernels. The join is `federation` by default (epistack [3.3]: each member keeps its own standing), `compose` with a host (every other member floors to ungraded), or `composite` over a shared schema.
- `document`: the paper's parts and units in reading order. No glyph is stored; it is derived from the gate result and the claim's mark (Knowledge-Game SK-31) [ruling: operator, 2026-12-11].
- `permissions`: function by actor class (author, collaborator, model), each cell `allow`, `allow-with-reason` or `deny`. A paper starts with no cells set and no preset [ruling: operator, 2026-12-11]. An empty cell is allow for the author and deny for collaborators and models [ruling: operator, 2026-12-12]. Actor classes are self-declared until per-agent accounts bind them (SK-33).

## Layout

- `cli.mjs`: the command line and its command table.
- `lib/paper.mjs`: the paper as data and its validator. `lib/permissions.mjs`: the functions, actor classes and the one decision. `lib/yaml-subset.mjs`: the file format.
- `lib/kernel-read.mjs`: reads claim and bank ids at a pin from a local clone, for `paper check`. It reads the `  - id: X` list layout The_Race and A_Thermodynamic_Trap use; a file in another layout resolves nothing, so its references fail rather than pass.
- `schema/paper.schema.json`: the paper bank schema.
- The check is `build/check-trellising.mjs`.
