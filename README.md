# deadsh0w

deadsh0w (DEADSHOW): the deadguild renderer — one renderer, two renders (the live show, the insta export).

The UI mockup at `public/mockups.html` describes the app: sources → cut → render · show.
The window opens to the show screen (auto-pilot on air), with the sources and
cut screens beside it: browse a cdb library or a rekordbox USB to pick a
reading, build a timeline of sections (viz + patch) in the cut editor, watch
the renderer draw live, and render offline to mp4.

**v0 is the native window + the offline renderer: a reading + a timeline → an
mp4.** That is what ships and what the gate tests. The sources screen, the show
screen, and the show's auto-pilot service (`deadsh0w::show`) are built; go-live
works with nothing prepared.

## not yet

- **the sources screen's live deck feed** — the deck view is drawn, but it
  reads empty: the live listener that feeds a `ProDJLink` watcher from the
  network is not wired yet. The packet client is ported (`deadsh0w::prodjlink`
  reads a deck's state from the wire or a recorded capture).
- **the iOS hand** — built (see below): the phone remote for the show service.

## the droid app

`crates/android` is DEADSH0W on an Android phone: one native lib and a few Java
classes (the activity, the microphone, the DMX adapter, the keep-alive service),
no sidecar processes.

- **the droid's screen is the tracker** (`crates/tracker`, egui): a header with
  the live output preview and the decks, then four timelines filling the rest,
  top-to-bottom in portrait and left-to-right in landscape: the waveform on its
  beat grid, V1Z's cues (next/random/named preset, blackout), the cuts' cues
  (a cut by name, or cut off) and the lights' cues (next look, a named look,
  strobe, lights off/on, follow). Tap a lane to drop that lane's cue on the grid,
  drag to move it, tap it to pick what it does or delete it. Cues are saved per
  track and fire when the deck crosses them. No keyboard anywhere.
  A track has a delay (`- +0 ms +`, 5 ms a tap) that trues its grid up. A cue is
  for V1Z, the cuts, or both. Tap the output preview for the MIX drawer: prev,
  random, next, blackout (a switch: it dims V1Z — MilkDrop and art — and
  leaves the cut, without touching the V1Z level), the audio source, art and
  the rest of the renderer's switches and levels, and the cuts by picture.
- **the same tracker in a browser**: `http://DROID:8790/tracker` is
  `crates/trackweb`, the tracker crate compiled to wasm. The droid sends it the
  model it draws from and takes back what was touched; cues are the droid's to
  keep and the two stay in step. Its preview is the stream.
- **the manager**: `http://DROID:8790/dig` is the scene and cut browser
  and manager — the afternoon-before screen, an egui page in the same wasm
  app as the tracker (so it has the tracker's look and code). Every scene,
  preset and cut is a picture in a grid that reflows from a phone's portrait
  to a desktop's landscape: folders (MilkDrop's, `native`, the cut families by
  prefix) as a side list on a desk and a top strip on a phone, a search box,
  and filters by kind, state and tag, with the counts over the grid ("412
  new, 96 kept, 31 hidden"). One tap fires a piece on the output, to judge it
  on the projector (arrow keys walk the grid firing each on a desktop); a tap
  on a piece's badge marks it keep, the next marks it hide. A hidden piece is
  never dealt by NEXT, RANDOM or the autopilot: it joins the droid's one
  skipped list (`skipped.txt`, which the show already reads), and the
  decision — keep, hide, tags, and the scene-and-cut harness's `checked`
  verdict — lives in a state file, keyed by kind then name. SAVE LOOK takes
  what is on air now — the scene, the cut, the cut text and the drawer's
  settings — and saves it under a name; looks are listed by their scene's
  picture, fired with one tap, renamed and deleted.
- **the library contract** (one contract, two servers: the droid and
  deadstream; the manager page speaks only this, and the base URL is one
  constant). All JSON. A piece is a scene (kind `scene`: a native WGSL or
  kernel scene; kind `preset`: a MilkDrop `.milk`) or a cut (kind `cut`: a
  `.js` cut). Names may hold slashes, so a name is always a query parameter,
  never a path segment.
  - `GET  /api/v1z/library` → `{"pieces":[{"kind","name","rev","folder","state":"new"|"keep"|"hide","tags":[..],"checked":true|false|null,"thumb":true|false,"source":true|false}],"looks":[Look]}`
    (`rev` = first 12 hex of the sha256 of the source, "" when the server has
    no source, e.g. a kernel scene compiled into the app; `checked` = the
    harness's verdict, `null`: never run; `source` = whether GET piece answers).
  - `GET  /api/v1z/piece?kind=&name=` → the source text (`.wgsl`, `.js`, `.milk`); 404 when it has none
  - `GET  /api/v1z/thumb?kind=&name=` → `image/jpeg`; 404 when it has none
  - `PUT  /api/v1z/piece?kind=&name=` body = source, header `X-Rev` → 204 (kinds scene and cut only; a contribution or a sync)
  - `PUT  /api/v1z/thumb?kind=&name=` body = jpeg → 204
  - `PATCH /api/v1z/piece?kind=&name=` body `{"state"?,"tags"?,"checked"?}` → 204
  - `DELETE /api/v1z/piece?kind=&name=` → 204 (the piece, its thumb, its state)
  - a Look is csquared's "preset": `{"name","scene":{"kind","name"},"cut":"<cut name or ''>","text":"<cut text or ''>","settings":{"<control key>":<number|bool|string>},"updated":RFC3339}`
  - `PUT /api/v1z/look?name=` body Look → 204; `DELETE /api/v1z/look?name=` → 204
  - Unknown kind or a bad name (empty, "..", a leading "/", over 200 bytes) → 400. Sources over 256 KB, thumbs over 512 KB → 413.
  - The state file and the looks file live in the app's files dir (`library.json`
    and `looks.json`); the logic that reads, writes and bounds them is in
    `crates/droid` (tested). `sh android/web.sh` builds the wasm with no npm
    and no rustup.
- **the deadstream sync**: the library — scenes, cuts, presets' state and
  looks — syncs with deadstream, the same account a phone uses. The droid has
  no keyboard, so signing in is one step done in the web tracker: DEADSTREAM
  shows a code, it is typed in the drawer's INPUT page (a `Setting::Text`,
  shown only where there is a keyboard), and the droid claims a device named
  `deadsh0w` (`POST /api/devices/claim`). The token is kept in the app's files
  dir (`stream.json`), never logged and never served by any route; SIGN OUT
  forgets it and deletes the device. The INPUT page says whose account it is,
  and "offline" while the sync cannot reach the server. The sync is pure logic
  in `crates/droid` (`droid::sync`, tested): two manifests in, a list of
  actions out — pieces by kind+name and rev (the server's copy is the newer;
  the loser's source is kept beside it with a `.conflict` suffix, never
  dropped silently), state and looks by last-write-wins. It runs on a background thread, never on
  the frame loop — on launch, when the server's inbox ticks, and after a
  local change — and the show runs exactly as before with no network.
- **no accounts** (the tracker itself): like V1Z's own, this is a LAN
  controller by design, and anyone on the wifi can drive it. Only the library
  sync signs in, and its token is the droid's alone.
- **the cuts** are V1Z's own (70: gaskets, plates, polychora), JavaScript on a
  canvas. The phone's WebView runs V1Z's display page on a display nobody
  sees; each frame is laid over MilkDrop, so a cut is in everything the
  renderer puts out. This repo's own cuts are `android/cuts/dead-*.js`, in
  V1Z's format and copied in beside V1Z's at build (`dead-bz` is the
  Belousov–Zhabotinsky reaction's wave fronts over the scene).
- **the HUD** is V1Z's own (now playing, track IDs, meters), drawn natively
  by the droid as a layer over the cuts: the WebView's frames come back
  opaque, and brightness keying can't keep a HUD's dark plates and exact
  colors, so the droid draws it from the hub state with true alpha. HUD mode
  (full panel / compact strip / hidden), HUD opacity and ID (the track IDs)
  are in the MIX drawer. The QR stays the droid's own, at the bottom right.
- **the renderer never draws on the droid's screen.** V1Z's MilkDrop composes
  offscreen; the finished frame goes to the external display (HDMI, cast), to
  the stream, and into the tracker's small preview.
- **the stream** is the phone's H.264 encoder (1080p30, 7 Mbps CBR, 1 s
  keyframes, no B-frames) served as WebRTC by `crates/whep`: `/rtc` is the
  endpoint (WHEP) and `http://DROID:8889/sh0w` the page that plays it. Any
  other word works as MediaMTX's paths do
  (`http://DROID:8889/live/?controls=false&muted=true&autoplay=true`, endpoint
  `/live/whep`). A browser that offers no H.264 is sent VP8. An encoder only
  runs while someone is watching it.
- **V1Z** (MIT, github.com/DEADBA5E/V1Z) is fetched at one pinned commit into
  `target/v1z` by the build; its page is built by `android/hud.sh` with
  esbuild alone (no npm) and is kept only as the cut layer the phone's own
  WebView loads (`/display`). The controller at `http://DROID:8790/play` is
  the tracker's drawers with no lanes; `/` goes to the tracker.
- **networks**: the phone can be on three at once and serves on all of
  them: a venue's wifi, a hotspot of its own, and the USB-C ethernet (the
  decks, a stream's uplink). INPUT in the drawer says which it is on and
  holds HOTSPOT: Android makes a network (its name and passphrase are
  Android's, new each time) and the drawer shows two codes, one to join it
  and one to open `/tracker` on it. The first switching-on asks for the
  "nearby devices" permission. TETHER SETTINGS opens the system's page where
  ethernet tethering is switched: with it on the phone hands out addresses
  on the wire, for decks with no DHCP server of their own. The decks are
  read on whichever interface hears them; the stream answers on whichever a
  viewer arrives by. (`crates/droid/src/net.rs`, `Hotspot.java`.)
- **cut text**: the type cuts set one word or phrase, SAYLESS unless another
  is picked, in SAYLESS's face (Stencil Gothic BE, `android/cuts/font/`, free
  for personal use and redistributed with its read-me as its license asks;
  commercial use needs Brain Eaters' license). The CUTS page of the drawer
  picks among the phrases kept; a new one is typed in the web tracker (NEW
  PHRASE, then enter), where there is a keyboard, and FORGET THIS PHRASE drops
  the one on air. A cut reads the word as `globalThis.CUT_TEXT || "SAYLESS"`
  and draws with the family `"Stencil Gothic"`, which the cut page (and the
  harness) loads before a frame is drawn; `android/cuts/dead-word.js` is the
  model. The harness also pictures such a cut with VIVA LA UNDERGROUND
  (`<name>-long.png`), since a type cut has to hold a phrase.
- **DEVICE**: one deck, always listed after the players, under a device and no
  deck number; the microphone is folded into it. Tap it to put it in the lane,
  tap it again for its INPUT page, which picks the source: CLOCK or MIC. MIC is
  the microphone tape as before (LISTEN — Android asks once —, gain, the
  15-minute tape that fills with what is heard under a grid at a tempo you
  nudge, TAP or set with the BPM slider). CLOCK has no sound in: the same
  tempo, grid and playhead give the show a beat and bar, and a generator makes
  the levels and spectrum — a beat pulse (kick on the beat, decay), pink noise,
  a slow sine swell, or a curve (ramp per bar, saw per four bars, random walk),
  driven by a level. The generator reaches everything sound reaches: MilkDrop's
  levels, the native scenes' spectrum, the cuts' energy and the lights, so
  energy-driven cuts move with no music. The clock runs listening or not, so
  cues can be laid ahead on the tempo alone and still fire, and with no deck
  playing the DEVICE's beat drives the cuts and the lights. Saved mic settings
  and the mic tape's cues are kept (the same track key). With a deck playing,
  MilkDrop hears the lead deck's track played back from its waveform (V1Z's
  synth); the drawer's AUDIO pick still overrides that.
- **scenes**: the MIX drawer's SCENES page picks a preset by folder and
  picture. No preset ships with a picture, so the droid takes one of each
  scene once it has played six seconds and keeps it in `pictures/` in its own
  storage; the web tracker gets them at `/tracker/scene/<preset>.jpg`.
- **QR**: the tracker's address, drawn by the droid at the output's bottom right.
- **lights**: an Open DMX USB adapter (FTDI FT232R) on a USB hub beside the
  display runs V1Z's `dmx` rig (a 14-channel fixture): its colours are the
  show's, it moves to the lead deck's beat or, with no deck, the DEVICE's
  clock, and it takes its next scene (beams, ball, UV) with every scene and
  cut change. LIGHTS, STROBE and a level are in the MIX drawer. A lights cue
  in the tracker's LIGHTS lane holds a look, the strobe, or the dark until
  the next lights cue; FOLLOW hands the lights back to the visuals. The lane
  is optional: LIGHTS LANE in the MIX drawer turns it off — the other lanes
  take its room, the sheet's line selector drops it, and its cues stay
  stored but do not fire — and it defaults to on only while lights are in
  use (a DMX adapter connected or Art-Net on). The fixture is configurable
  with no keyboard: ADDRESS (its DMX start address, 1..512), UNIVERSE (the
  Art-Net universe, 0..15) and USB (whether the adapter sends the frame) are
  a +/- stepper or a switch in the drawer, kept in one small file in the
  app's storage. Android asks once to allow it.
- **only the deck on air fires cues.** The lane can show another deck, to lay
  cues for what comes next; the deck on air keeps firing its own.
- **autopilot**: the MIX drawer's AUTOPILOT switch is the one switch — it folds
  V1Z's old AUTO timer into the droid's own pilot (`crates/droid/src/pilot.rs`,
  host-testable), built beside V1Z's and used instead of it; there is no
  separate AUTO control. It learns a tiny model of csquared's taste — a
  `Beta(yes, no)` count per scene folder, per individual scene and cut with
  any evidence, per musical context (quiet/build/drop/steady, read from
  MilkDrop's three bands), and a small folder-transition table — kept in a
  bounded, human-readable `pilot.txt` in the app's files dir. It picks scenes
  by Thompson sampling (folder first, then the preset in it), never repeats a
  preset until its folder's bag is spent, never plays two folders in a row,
  and walks the unknown folders by a golden-ratio low-discrepancy sequence so
  an hour covers the library. It changes scene on an 8-bar phrase boundary
  when there is a beat (a deck, or the DEVICE), never sooner than 16 bars nor
  later than 64, and on a 30-second timer when there is none; it puts a cut on
  at a drop and takes it off at the next break, and logs each choice as one
  line (`pilot: ...`). The seed is the clock mixed with the track on air, so no
  two nights and no two tracks start alike. PILOT FORGET clears what it
  learned; the skipped list is "never".
- **co-pilot**: a second switch beside AUTOPILOT. It never changes anything on
  air: it writes cues ahead of the lane's playhead for the track in the lane
  (scene changes on phrases, a cut at each moment and cut off after), using the
  same taste model, marked as its own — a field on the cue, drawn with a
  different outline — so csquared can move, edit or delete them like any cue;
  a cue csquared edits becomes theirs. It never sits on a cue csquared placed,
  tops up as the track plays, and switching it off removes only its own
  untouched cues.
- **Back does nothing**, and the show keeps running behind another app: a
  foreground service (`Keep.java`) holds the process, so the output, the
  stream, the web tracker and the lights carry on.
- **Art-Net**: ART-NET in the MIX drawer broadcasts the lights' frame as
  ArtDmx (the universe the drawer's UNIVERSE stepper picks, UDP 6454, 40 a
  second) on the wifi, with or without the USB adapter.
- **a cue's sheet** is one line of buttons (which line it is on, the quick
  choices, delete) and then the choices by picture. A cue is moved by
  dragging it. The sheet and the MIX drawer close by the X box at their
  corner and resize by the grip on their edge.
- **presets**: the apk carries a handful; `sh android/presets.sh` pushes the
  whole Cream of the Crop library to the droid.
- **native scenes** sit in the same rotation as the presets under a top
  `native/` folder, so NEXT, RANDOM, cues and the SCENES page treat them
  alike. They draw into the same target MilkDrop blits to (under the art).
  There are two kinds:
  - **drop-ins**: `android/scenes/*.wgsl`, one fragment shader a scene; one
    that won't compile is logged and skipped. The Mandelbrots are these:
    eight zooms that never end or start over, each into a different
    self-similar point (`android/scenes/mandelbrots.py` writes them from a
    table of points; each names the depth of one repeat in a
    `// zoom-period:` comment, which the depth is kept inside), colored by
    the palette's accents.
  - **kernel scenes**: Rust compiled into the app (`crates/scenes/src/kernel/`,
    one line in its `SCENES` table). A kernel scene is handed the GPU and
    the frame and does what it likes. The first is `native/sandplate`:
    90,000 fine grains (stepped on four threads) on a driven Chladni plate, stepped on the CPU and drawn
    as instanced quads, stretched over the whole frame. `native/bz` is the
    Belousov–Zhabotinsky reaction run on the GPU (two small float textures,
    a step reading one and writing the other), its three species in the
    palette's accents; the bass speeds it. `native/spectr3-*` is csquared's
    spectr3 3D spectrum: the constant-Q spectrum (C1 up nine octaves, one
    bin a semitone) scrolling back four seconds in time as a lit surface,
    one scene per camera — flyover, cliff, topdown, orbit, pushin, canyon
    — six ways of seeing the same surface, each moved by the music (a nudge
    on the kick, a drift with the mids) and coloured by the palette's
    accents. Every scene is handed the spectrum in `Frame::spectrum`; the
    droid computes it from the microphone's recent samples (a small FFT in
    `droid::spectrum`), or, when a deck plays and the mic is off, from the
    deck's three bands spread across the bins.
- **the scene and cut harness**: `sh android/harness.sh` renders every native
  scene and every `dead-*` cut with no phone and writes
  `target/harness/index.html` (pictures and a verdict for each, a
  `report.json` beside them); it exits non-zero when one fails.
  `sh android/harness.sh scenes [name..]` or `cuts [name..]` runs a part. It
  needs a GPU for the scenes (Metal, Vulkan or a software Vulkan) and a
  Chromium or Chrome for the cuts (`CHROME`). On a linux host with no GPU it
  fetches mesa's software Vulkan with nix and draws with that: a few minutes
  a scene, and still a fair judge of the GPU's cost, since the yardstick is
  drawn again beside every scene. What such a host cannot judge it says it
  has not judged: a kernel scene's CPU time, a WebGL cut's cost, and the
  canvas's raster of a Canvas 2D cut (its own JavaScript is timed
  everywhere, against limits scaled to the machine). Several runs on one host do not meet (each
  takes its own ports).
  - a scene must compile with no GPU error, dissolve in over the frame
    before it, cover the frame, not be blank, move, wrap clean if it is an
    endless zoom, and be fast enough: its GPU cost at most 1.5x a yardstick
    drawn on the same machine in the same run (the `mandelbrot-three`
    drop-in, which holds 60 fps on the Pixel 10a), its own `frame` call at
    most 1 ms of an M1 Max's CPU, scaled to the machine it runs on.
  - a cut must load, draw without throwing, light something, move, leave
    the scene under it showing (cover under 90% of the frame), and average
    under 4 ms a frame with 98 frames in 100 under 16 (an M1 Max's
    milliseconds, scaled to the machine it runs on).
  - the scenes are the `scenes` crate (`crates/scenes`: the `Native` trait,
    the drop-in runner, the kernel scenes, and the `scene-harness` binary),
    which the droid app draws with and which builds on any machine.
- **the output's HUD** (V1Z's strip with the track on air) starts hidden;
  HUD MODE in the MIX drawer shows it, and TITLE turns the track's name off.
- **the decks** are read in-process by `prodjlink` (read only: nothing is ever
  sent that controls a deck).

Build and run it (arm64; needs the Android SDK/NDK, esbuild, the
`wasm32-unknown-unknown` target and `wasm-bindgen` 0.2.131):

```
sh android/run.sh        # build, install on the connected droid, start
sh android/build.sh      # just target/android/DEADSH0W.apk
```

These crates (`android`, `tracker`, `trackweb`, `whep`) sit outside the offline workspace:
they take crates from the network, so `android/cargo.sh` runs cargo from
outside the repo, where the vendored-sources config does not apply.
V1Z is built as it is upstream: the offscreen target this app draws to is in
V1Z's `render` crate (DEADBA5E/V1Z#33).
With no external display attached, `adb shell settings put global
overlay_display_devices 1920x1080/320` gives a simulated one.

## v0 — the Rust app

v0 is a Cargo workspace with two crates:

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
- `deadsh0w` — the app binary. A bare `deadsh0w` opens a native window
  (winit + wgpu + egui, via eframe's wgpu renderer) on the show screen, and
  switches to the sources and cut screens. The editor lives in `deadsh0w::app`
  (testable without a window), the show screen in `deadsh0w::show_screen`, the
  sources browser in `deadsh0w::sources` (a cdb library via `deadsh0w::cdb`, a
  rekordbox USB via `deadsh0w::rekordbox`, the deck via `deadsh0w::deck`), and
  the editor-facing `ReadingListing` in `deadsh0w::readings` (whose synthetic
  tracks are test fixtures only).
  `deadsh0w render OUT.mp4 [--shape 1:1|4:5|9:16] [--fps 24|30|60] [--start S]
  [--end E]` renders the same cut headlessly to a playable mp4; a bare viz name
  renders one default frame through `rend3r`.

The deck source lives in `deadsh0w::deck`: a `DeckWatcher` trait giving live
state (track id, position, bpm, grid, track identity), with a fully-tested
`Simulated` scripted deck (position advances, moments fire) and a `ProDJLink`
that reads the Pro DJ Link packets a deck sends — its status, beat and precise
position — straight off the wire or a recorded capture, since the real players
are not on the VPN. A `Source` wraps the deck, the mic (line-in), and a
rehearsal deck so the show screen can switch its live source. The wire parsers
live in the dependency-free `prodjlink` crate (re-exported as
`deadsh0w::prodjlink`), ported from L1NK's status reading and cdj10k's
beat/position reading; the differential test holds the status reading to
L1NK's own output on the same recorded captures (`tests/fixtures/*.l1nk`,
regenerated by `tools/prodjlink-contract`).

The live show lives in `deadsh0w::show`: a `Show` service that tracks a
`DeckWatcher`, matches the playing track to a `Set`, resolves the active cut (a
reading + timeline), draws the frame on air, and fires queued cues when the
deck crosses their moment anchors. It exposes a `ShowState` snapshot (on air,
queue, matched, next, track, hands) and the commands — `queue`, `take_now`,
`take_next`, and the hands (shot / band / opacity) — so a simulated deck drives
the whole show end to end. `Show::empty` goes live with nothing prepared: an
empty set and no cuts draw the fallback (a default reading cycling the core
vizzes) until a track matches a prepared set.

## the window

`deadsh0w` opens to the **show** screen and switches among three screens:

- **show** — the on-air frame, drawn live from `deadsh0w::show`, plus the
  controls: the deck watch (source + track + bpm + position), the queue (cue an
  action to a moment — next drop / build / break / phrase / bar / now),
  take-now, the hands (shot / band / opacity + blackout), and the next track.
  It goes live with nothing prepared: an empty set draws the fallback while the
  live source is the deck (ProDJLink) or the mic (line-in); a prepared set
  matches when the deck plays one of its tracks.
- **sources** — the mockup's four tabs. `cdb` browses a library's playlists and
  tracks, `USB` browses a mounted rekordbox export, and `ProDJLink` and `input`
  show the deck and the room meter (both read empty until their live feeds are
  wired). Picking a track loads its parsed reading and switches to cut.
- **cut** — `rend3r::draw(t, reading, timeline, size)` drawn live into the
  central panel at the export shape's aspect, plus the reading picker (the
  tracks opened from sources), the timeline (a list of sections; each a viz +
  patch + follow + span, add and remove), the export shape (1:1 / 4:5 / 9:16),
  the fps, and the render range. `render → mp4` runs the offline export on a
  background thread and writes an mp4 to the working directory.

The sources the app browses are discovered at startup: the cdb library from
`DEADSH0W_CDB` (else `~/Music/main.cdb`) and the rekordbox USB from
`DEADSH0W_USB` (else the first `PIONEER/rekordbox.xml` on a mounted volume).

## the iOS hand

The phone in the `show` screen is a native Swift app (`ios/`, DEADSHOW·hand),
built with Xcode and run in the simulator. It is a remote for the desktop app,
never a web client: it reads the show's state and sends commands over a small
local channel — a newline-delimited JSON socket on `127.0.0.1:7399`.

- **the channel** lives in `deadsh0w::channel` and runs as `deadsh0w hand
  [--port N]`. It hosts the show service (`deadsh0w::show`) on a simulated
  deck, advances it on a wall clock, and answers each request line with the
  full `ShowState` snapshot. Commands: `state`, `queue` (a cue), `take` (the
  next queued cue, now), `take-now` (an action), and the hands (`shot`, `band`,
  `opacity`). The show gains `Show::take_next` for the hand's big NOW button.
- **the phone** (`ios/DEADSHOWHand/`) shows on air (the program), the queue
  (cue a viz/patch to a moment — now / next drop / break / phrase / bar), a big
  NOW button, the hands (shot / band / opacity + blackout), and the next track.
  It connects over `Network.framework` (raw TCP, no ATS), polls the state, and
  sends the same commands its buttons call.

Build and run it (`sh scripts/validate-ios` does the whole loop):

    xcodebuild -project ios/DEADSHOWHand.xcodeproj -scheme DEADSHOWHand \
      -sdk iphonesimulator -derivedDataPath ios/build build
    ./target/debug/deadsh0w hand &           # the desktop channel
    xcrun simctl install booted ios/build/Build/Products/Debug-iphonesimulator/DEADSHOWHand.app
    xcrun simctl launch booted io.deadguild.deadsh0w.hand

Launching the app with `-uiWriteTest` exercises the phone's own write path
(queue → take → hands) so a screenshot and a `state` query show it landed.

## offline build

The gate is `sh test.sh`: `cargo fmt --check`, `cargo clippy -D warnings`, and
`cargo test`, all offline. Every dependency — the eframe/wgpu/egui stack and the
serde stack — is vendored under `vendor/` and wired in via `.cargo/config.toml`
(a `[source]` replacement), so cargo resolves from the local directory and never
touches the network.

`crates/android/src/show.rs` and `bundle.rs` are ported from V1Z (MIT, DEADBA5E/V1Z).
