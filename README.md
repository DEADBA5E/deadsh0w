# deadsh0w

deadsh0w (DEADSHOW): the deadguild renderer — one renderer, two renders (the live show, the insta export).

The UI mockup at `public/mockups.html` describes the app: sources → cut → render · show.

## v0 — the Rust skeleton

v0 is a Cargo workspace with two crates, CPU-only (no GPU deps yet):

- `rend3r` — the renderer library. A frame is a flat RGBA8 buffer; every frame is
  deterministic from its `(viz, size, seed)`. The v0 viz set matches the mockup:
  loom, landscape, e8, sand, clip. The data model lives in `rend3r::model`: a
  `Reading` (a track's analysis), a `Timeline` of `Section`s, a `Look` (viz id +
  `Patch` + `Follow`), and a `Viz` contract (`describe` returns its params, lanes,
  choices, and patch bank).
- `deadsh0w` — the app binary. For v0 it renders one default frame (9:16 loom, or a
  named viz) through `rend3r` and reports the result, proving the two crates link.

Build and test with cargo: `cargo build` and `cargo test`. The gate is `sh test.sh`,
which runs both and fails on a missing file. The serde stack (serde, serde_json, and
their transitive deps) is vendored under `vendor/` and pinned in `[patch.crates-io]`,
so the build still needs no network.
