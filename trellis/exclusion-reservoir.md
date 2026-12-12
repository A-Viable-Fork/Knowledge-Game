---
Type: record
Purpose: Patterns considered and rejected for this deployment, with the condition that would reactivate them. A kill without its reactivation condition is a kill that cannot be revisited, per the discipline upstream's own exclusion reservoir holds itself to.
Depends on: docs/architectural-reading.md
Depended on by: nothing yet
---

# Exclusion Reservoir

Opened empty. The first entries came from the map-themes and UI scouts (project folder,
2026-12-11), recorded with the native Atlas starfield's first build phase.

## Entries

### Theme-specific positions (2026-12-11)

- **Pattern.** Letting a theme place stars itself: a treemap city, a botanical tree layout, a force
  layout per theme.
- **Excluded.** It breaks the starfield's own invariant that adding a kernel moves no existing node
  (`native/crates/atlas-core/tests/determinism.rs`), and switching theme would throw away the reader's
  spatial memory. Placement is shared; a theme draws ornament and skin only.
- **Reactivate.** Never, while spatial memory across themes is a goal.

### Brightness or lit windows carrying grade (2026-12-11)

- **Pattern.** Bloom, glow strength or lit windows that vary with a claim's grade or state.
- **Excluded.** Size already carries how much rests on a claim; brightness would be read as a second
  grade, and a grade must stay legible in words (the grade word is never skin-dependent,
  `build/check-skins.mjs`).
- **Reactivate.** Never.

### Galleries ranked by popularity (2026-12-11)

- **Pattern.** A theme or skin gallery sorted by stars, installs or downloads.
- **Excluded.** A vote count by another name, against the no-likes rule. List by name or date and
  identify by hash, as the registry already does.
- **Reactivate.** Never.

### Reward animation on agreement (2026-12-11)

- **Pattern.** Confetti or other celebration on agreement, follows or comments.
- **Excluded.** It rewards popularity, which the no-likes rule keeps out.
- **Reactivate.** Never.

### Force-directed layouts as the home view (2026-12-11)

- **Pattern.** A force-directed graph that settles differently on each load, as the main view.
- **Excluded.** The graph appears to change when nothing changed; the layered layout
  (`periphery/graph-layout.js`, `build/check-graph.mjs`) and the starfield's fixed placement stay put.
- **Reactivate.** As an occasional overview only, seeded so that the same graph settles the same way,
  never as the home view.

## Format

- **Pattern.** What was considered.
- **Excluded.** Why, naming the constraint it would violate (a governing-trellis constraint id where
  applicable).
- **Reactivate.** The condition under which it would be reconsidered, or "never" where none exists.
