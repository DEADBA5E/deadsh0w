# Visualizer porting notes

How the visualizers map onto deadsh0w's kit math, and what is left to port.
Three sources feed the catalog:

1. `~/projects/sync-the-cuts/public/viz/` — 49 types, the JS renderer's set.
2. `~/projects/show-the-cuts` — the Swift app whose visualizers are those
   types; its *additions* are the per-parameter automation model.
3. Noah's **V1Z** (`github.com/DEADBA5E/V1Z`) — a MilkDrop renderer, a
   different family entirely.

## The follow declaration

Every registry entry declares its follow kinds in `Viz.follow: Vec<FollowKind>`
(`crates/rend3r/src/model.rs`), and `describe` carries it to the editor. Three
categories:

- **supports moments** — `[low, mid, high, moments]`: a generative viz rides
  the energy bands *and* the drop/build/breakdown/phrase moments.
- **bands only** — `[low, mid, high]`: it rides the energy bands and has no
  notion of the moments (MilkDrop/V1Z).
- **nothing (media)** — `[]`: its picture is the media, not the reading
  (`clip`, `image`).

The editor (`crates/deadsh0w/src/app.rs`) reads `Viz.follow` and only offers a
viz the follow kinds it declares, so "supports moments" is visible in the
follow picker (a media viz shows `media` with no choices).

## Ported (draw + declare follow)

| name | kit | stateful | follow |
| --- | --- | --- | --- |
| `loom`, `sand`, `wave` | `paint` + reading bands | sand is (`init/step/clone/rate`) | moments + bands |
| `turing` | `field` (Gray-Scott: `lap`, `kick`, `wipe`, `paint_liquid`) | `init/step` at 60 Hz | moments + bands |
| `bz` | `field` (Barkley: `lap`, `kick`, cut) | `init/step` at 60 Hz | moments + bands |
| `landscape` | `paint` (`fill_rect`) | no (seeded jitter) | moments + bands |
| `e8` | `paint` (`blend_line`) | no (seeded points) | moments + bands |
| `sandplate` | `cymatics::plate` (`Plate::field`, `scatter`, `step`, `reach`) | `init/step_to` at 60 Hz | moments + bands |
| `rings` | per-pixel, table-driven | the roll's phase, at 60 Hz | moments + bands |
| `clip` | `paint` placeholder | no | nothing (media) |

`turing` and `bz` are the first liquid ports: each is one registry entry, pure
in `t` (the state is stepped to `t` from its seed, rewinding on seek), and
they declare `supports_moments()`.

`landscape`, `e8`, `sandplate` and `rings` are V1Z's cuts
(`V1Z/web/site/src/play`: `deadsh0w/sketches.ts`, `sayless/sandPlate.ts`,
`rings.ts`), ported so every cut the web player draws is native here:

- `landscape` and `e8` are V1Z's sketches of those names: a skyline of bars
  and a seeded constellation whose links breathe with the follow signal. They
  are not sync-the-cuts' `landscape` and `e8` below (the reading's spectrum as
  geometry, the E8 root system), which are still to port.
- `sandplate` is sync-the-cuts' `sand · plate` as V1Z plays it: the bass
  drives one note of a chord, the highs its fifth, a drop moves to the next
  note and throws fresh sand. V1Z finds its drops from the audio (a kick after
  six quiet seconds); here that rule runs on the low band, beside the
  reading's own drop moments.
- `rings` is V1Z's fragment shader on the CPU: tables for the ring profile and
  the hue, and the six lobes from `(p/r)⁶` instead of an angle. The shader's
  roll is `time × speed(mids)`, which jumps when the mids move late in a
  track; here the roll is that speed's integral.

## One constructor for a host

`viz::live(name, seed)` returns a long-lived `Box<dyn Draw + Send>` for every
catalog viz but the media. A host that draws frame after frame (the droid's
cuts) keeps it and calls `draw(t, ctx)`: a stateful viz steps forward from
where it is, and rewinds from its seed only when `t` goes backwards. The
renderer core's `draw` builds one per frame from the section's seed, which is
the same picture, stepped from zero.

`cargo run --release --offline -p rend3r --example cuts -- <dir>` times every
live viz at the droid's size and writes a frame of each.

## sync-the-cuts — the rest, and what each needs

The kit math these ride on is already ported to Rust: `field` (the liquid
family), `hyper` (the higher-dimensional family), `cymatics` (the plate),
`filters` (the image filters), `paint` (2D primitives). What remains per type
is its own equation + drawing, over that math.

### Liquid family (`field.rs` has the full kit: `advect`, `project`, `diffuse`, `kick`, `wipe`, `paint_liquid`, `Stepper`)

- `ink` — Navier-Stokes ink: needs the ink-density force + `advect`/`project`
  loop and a draw, ~150 lines.
- `faraday` — a standing-wave field on the grid; needs its wave equation.
- `marbling` — dye advected in a velocity field; needs the curl-noise field.
- `crystallise` — anisotropic phase-field growth; needs its stencil.
- `circular · well` — a radial (non-cartesian) field; `field.rs` is planar, so
  it needs a polar grid or a remap.

### The plate (`cymatics.rs` has the full physics: `plate::Plate`, `sand::Sand`, `field`, `step`)

- `sand · plate` — ported as `sandplate` (V1Z's playing of it: a chord by
  section, not the melody/helix, which is still open).
- `chladni plate`, `chladni board` — draw the Chladni lines from the plate's
  modes; same physics, line rendering instead of grains.

### Higher-dimensional family (`hyper.rs` has rotations, projection, `bands`, `band_turns`, `Scene`, `plan`, `draw_scene`)

- `e8` — the E8 root system. Needs `roots()` (240 vectors), the Coxeter
  element + eigenplanes, the 8-band turn, and the scene draw, ~300 lines.
- `polychora`, `hopf fibration`, `calabi-yau`, `quasicrystal`, `slices` —
  each needs its polytope/vertex construction and projection; the rotation
  and scene drawing are done for them.
- `3d bands`, `wave packet`, `landscape` — the reading's spectrum as geometry;
  `hyper::bands` and `cymatics::landscape` are the inputs, the drawing is the
  rest.

### Canvas family (`paint.rs` has `polyline`, `fill_rect`, `hsla`, the mulberry RNG)

`cue stack`, `patch`, `patch · lattice`, `score` (×2), `desk`, `orrery`,
`seismograph`, `loom`, `example`, and the **wol** series (`borders burn`,
`bleached strip`, `level of detail`, `carving out`, `what is left`,
`amplituhedrons`, `routed/drilled gasket`, `chaos sine`, `strip`,
`chladni board`, `inside the hole`, `chaos tetrahedron`, `five pads`,
`carving strip`, `round in three`, `carved board`, `six chaos games`,
`pascal pyramid`).

These are 2D canvas drawings driven by the reading's *beat clock*. What they
all need first is the missing piece in the Rust model: an `at(reading, t)`
that returns the beat, bar, phase, beat-in-bar, and the last drop/build/
breakdown with its age — the JS `chassis.at()`. `model::Reading` has the
energy bands, moments, and beat grid but not that beat-clock. Once that
helper exists, each is a short `paint`-primitive port.

### Media

- `clip` — ported as a placeholder; real playback needs media decoding
  (frames) fed through `filters`/`paint`.
- `image` — needs the media image source + `filters.rs` (already ported) +
  a draw; the filters are the bulk, and they are done.

## show-the-cuts (Swift)

No new viz *types*: it uses sync-the-cuts' types. Its addition is the
automation model — per-parameter follow and lanes, in `Patches.swift`:

- `PatchFollow { by, amount }` — a parameter times the track, by a band or the
  moments, *per key*.
- `KitPoint { t, v }` — per-parameter lane points in seconds.

deadsh0w's model has one `Follow { by, amount }` per look (a single band or the
moments), not a per-parameter map. To carry the Swift model it needs `Look.follow`
(or `Patch`) widened to `BTreeMap<String, Follow>` (parameter key → follow) and a
per-parameter lane set. The follow *kinds* are already the same four
(`low`/`mid`/`high`/`moments`).

## V1Z (MilkDrop)

`github.com/DEADBA5E/V1Z` runs MilkDrop 2 presets: a **GPU feedback** renderer
— last frame is warped through a mesh, shapes/waves are drawn on top, and the
result feeds back into next frame. Its audio is `bass`/`mid`/`treb` (three
bands, no moments), so it is the canonical **bands-only** family
(`follow: [low, mid, high]`).

It is not portable onto the CPU pure-in-`t` kit: it is inherently stateful
(per-frame feedback), shader- and EEL-driven, and needs wgpu (the deadsh0w
binary already links wgpu for its window, so a MilkDrop path would be a
separate GPU renderer beside this CPU one, keyed by the same `FollowKind`
bands). Noted, not ported.
