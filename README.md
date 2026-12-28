# deadsh0w

deadsh0w (DEADSHOW): the deadguild renderer — one renderer, two renders (the live show, the insta export).

The UI mockup at `public/mockups.html` describes the app: sources → cut → render · show.
The served app (`public/index.html`, at `/` when you run `deadsh0w serve`) is the
cut + render editor: pick a reading, build a timeline of sections (viz + patch),
render to mp4.

**v0 is the offline renderer: a reading + a timeline → an mp4.** That is what
ships and what the gate tests. The other screens are the target, not built yet.

## not yet

- **ProDJLink** — the `sources` screen's deck view (tracks, waveforms, BPM, the
  beat clock), reading the players over the network.
- **the live show** — the `show` screen's auto-pilot: a 60 fps frame on air,
  following the deck and firing the queue on moments, never the clock.
- **the iOS hand** — the phone in the `show` screen: queue looks and take them on
  air, shot/band/opacity hands, blackout, from the phone.

## v0 — the Rust skeleton

v0 is a Cargo workspace with two crates, CPU-only (no GPU deps yet):

- `rend3r` — the renderer library. A frame is a flat RGBA8 buffer; every frame is
  deterministic from its `(viz, size, seed)`. The renderer core is
  `rend3r::draw(t, reading, timeline, size) -> Frame`: it resolves the section
  active at `t`, follows the reading's band or moments, and dispatches to that
  section's viz. The v0 core viz set is `loom` (a 2D weave of threads), `sand` (a
  stateful grain field: `init`/`step`/`clone`/`rate`/`lookahead`), and `wave` (a
  waveform-driven bar field), one file each under `rend3r::viz`. The earlier mockup
  viz set (loom, landscape, e8, sand, clip) stays as `rend3r::render`. The data
  model lives in `rend3r::model`: a `Reading` (a track's analysis), a `Timeline` of
  `Section`s, a `Look` (viz id + `Patch` + `Follow`), a `Viz` contract
  (`describe` returns its params, lanes, choices, and patch bank), and a `Set`
  (an ordered tracklist from a cdb playlist, with a look — viz + patch — per
  track, matched by title/artist/tempo/key). The moment-anchored cue engine lives
  in `rend3r::cue`: a `Cue` is `{ action, anchor }` — `action` takes a `Look`
  (viz + patch) or a `Blackout`, and `anchor` names the moment (`now`,
  `next-drop`, `next-build`, `next-break`, `next-phrase`, or `bar-N`).
  `Cue::fire_at` computes the next time the deck crosses the anchor's moment from
  a `Reading` and the deck's position (pure, deterministic, no wall clock), and a
  `CueQueue` holds ordered cues and fires each exactly once as the deck crosses
  its moment. The insta
  export lives in `rend3r::export`: `render_mp4(reading, timeline, spec)` draws
  the same `draw` over a `[start, end)` range at a `Shape` (1:1 1080x1080, 4:5
  1080x1350, 9:16 1080x1920) and `fps` (24/30/60), then encodes + muxes to mp4 —
  via ffmpeg when it is on `PATH`, else a pure-Rust Motion-JPEG encoder + mp4 muxer.
- `deadsh0w` — the app binary. `deadsh0w` renders one default frame (9:16 loom, or
  a named viz) through `rend3r`; `deadsh0w render OUT.mp4 [--shape 1:1|4:5|9:16]
  [--fps 24|30|60] [--start S] [--end E]` renders a cut to a playable mp4.
  `deadsh0w serve [--port N] [--public DIR]` serves the web app (cut + render
  screens) and its JSON API on `http://127.0.0.1:N`.

The deck source lives in `deadsh0w::deck`: a `DeckWatcher` trait giving live
state (track id, position, bpm, grid), with a fully-tested `Simulated` scripted
deck (position advances, moments fire) and a best-effort `ProDJLink` that reads
cdj10k's `follow` lines — tested against a recorded capture, since the real
players are not on the VPN.

## the web app

`deadsh0w serve` serves the editor and a small JSON API (std-only HTTP, no
framework):

- `GET /` — the cut + render editor (`public/index.html`).
- `GET /api/describe` — the viz catalog (each viz's params, lanes, choices, patches).
- `GET /api/describe/<viz>` — one viz's contract.
- `GET /api/readings` — the readings the editor can cut from.
- `POST /api/render` — `{ reading, timeline, shape, rate }` → mp4 bytes. `shape`
  is `1:1` | `4:5` | `9:16` (the goal's `shapes` spelling is also accepted),
  `rate` is the fps (24/30/60), and the render range defaults to the timeline's
  span unless `start`/`end` are given.

The gate is `sh test.sh`: `cargo fmt --check`, `cargo clippy -D warnings`, and
`cargo test` at 100% line and function coverage (`cargo llvm-cov`). The serde
stack (serde, serde_json, and their transitive deps) is vendored under `vendor/`
and pinned in `[patch.crates-io]`, so the build still needs no network.
