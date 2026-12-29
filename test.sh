#!/bin/sh
# deadsh0w gate: the repo kit's files exist, the descriptor (repo.json) names its
# scripts, and the Rust workspace is formatted, clippy-clean, and tested.
#
# The build needs no network: every dependency (the eframe/wgpu/egui stack and
# the serde stack) is vendored under vendor/ and wired in via .cargo/config.toml,
# so cargo resolves from the local directory. On wing1 (NixOS) the toolchain
# (cargo, rustc, rustfmt, clippy) comes from nix when it is not already on PATH.
set -e
cd "$(dirname "$0")" || exit 1

for f in \
  README.md AGENTS.md repo.json validate.json public/mockups.html public/index.html \
  Cargo.toml .cargo/config.toml \
  crates/rend3r/Cargo.toml crates/rend3r/src/lib.rs \
  crates/rend3r/src/model.rs crates/rend3r/src/paint.rs \
  crates/rend3r/src/cue.rs \
  crates/rend3r/src/export.rs \
  crates/rend3r/src/viz/mod.rs crates/rend3r/src/viz/catalog.rs \
  crates/rend3r/src/viz/loom.rs crates/rend3r/src/viz/sand.rs \
  crates/rend3r/src/viz/wave.rs \
  crates/deadsh0w/Cargo.toml crates/deadsh0w/src/main.rs \
  crates/deadsh0w/src/lib.rs crates/deadsh0w/src/cli.rs \
  crates/deadsh0w/src/deck.rs crates/deadsh0w/src/app.rs \
  crates/deadsh0w/src/readings.rs crates/deadsh0w/src/show.rs \
  crates/deadsh0w/src/show_screen.rs crates/deadsh0w/src/sources.rs crates/deadsh0w/src/theme.rs \
  crates/deadsh0w/assets/fonts/Orbitron-Bold.ttf \
  crates/deadsh0w/assets/fonts/JetBrainsMono-Regular.ttf \
  crates/deadsh0w/assets/fonts/JetBrainsMono-Bold.ttf \
  crates/deadsh0w/assets/fonts/OFL-Orbitron.txt \
  crates/deadsh0w/assets/fonts/OFL-JetBrainsMono.txt \
  crates/droid/Cargo.toml crates/droid/src/lib.rs crates/droid/src/mic.rs \
  crates/droid/src/model.rs crates/droid/src/air.rs crates/droid/src/qr.rs \
  crates/droid/src/scenes.rs crates/droid/src/lights.rs \
  crates/tracker/Cargo.toml crates/whep/Cargo.toml crates/prodjlink/Cargo.toml \
  ios/DEADSHOWHand.xcodeproj/project.pbxproj \
  ios/DEADSHOWHand.xcodeproj/xcshareddata/xcschemes/DEADSHOWHand.xcscheme \
  ios/DEADSHOWHand/DEADSHOWHandApp.swift \
  ios/DEADSHOWHand/ContentView.swift \
  ios/DEADSHOWHand/HandClient.swift \
  scripts/validate-ios; do
  [ -e "$f" ] || { echo "missing $f" >&2; exit 1; }
done
for k in name about platforms queue host public scripts test merge check build validate; do
  grep -q "\"$k\"" repo.json || { echo "repo.json has no $k" >&2; exit 1; }
done

# The whole gate runs in one toolchain shell, so nix (when used) is entered once.
# `--offline` keeps every cargo step on the vendored sources, never the network.
# `prodjlink` is a member of the workspace, so the three checks above cover it;
# `tracker`, `whep` and `droid` are their own workspaces (own lockfiles, built
# apart), so the same three checks run from each, where the vendored-sources
# config still applies (their deps are in vendor/ too).
#
# `crates/scenes` (the native scenes and their harness) and `crates/android`
# (the phone crate) sit outside the offline workspace: scenes needs wgpu 31
# (now vendored, so it builds offline too), and android is `cfg`-gated to the
# Android NDK and needs V1Z, so a host cannot build it. The scenes crate is
# built and tested; the android crate's own code is type-checked against the
# stub crates in crates/android/check/stubs and the real droid/tracker/mix/
# scenes crates, so a rename or a changed return type in crates/droid goes red
# here, before the phone does.
gate='set -e
# The gate builds six workspaces from scratch, and `cargo test` is the one
# step that codegens and links. Debug symbols make each test binary hundreds
# of MB and bloat every .rlib, and the incremental cache is pure overhead on
# a fresh build: together they once filled the disk and the gate died at the
# final links with "No space left on device". The gate checks fmt, clippy and
# tests; none of those needs debug symbols or an incremental cache, so build
# lean.
export CARGO_INCREMENTAL=0
export CARGO_PROFILE_DEV_DEBUG=0
export CARGO_PROFILE_TEST_DEBUG=0
cargo fmt --all --check
cargo clippy --offline --all-targets --all-features -- -D warnings
cargo test --offline
for c in crates/tracker crates/whep crates/droid; do
  (cd "$c" && cargo fmt --check && cargo clippy --offline --all-targets --all-features -- -D warnings && cargo test --offline)
done
cargo test --offline --manifest-path crates/scenes/Cargo.toml
cargo check --offline --manifest-path crates/scenes/Cargo.toml --features harness
# remote.rs embeds the trackweb build and the cut page with include_str!/include_bytes!;
# empty placeholders stand in for them, since a type-check never reads their bytes.
mkdir -p target/trackweb/dist target/v1z/web/hud/dist
: > target/trackweb/dist/index.html
: > target/trackweb/dist/manager.html
: > target/trackweb/dist/trackweb.js
: > target/trackweb/dist/trackweb_bg.wasm
: > target/v1z/web/hud/dist/display.html
RUSTFLAGS="-D warnings" cargo check --offline --manifest-path crates/android/check/Cargo.toml --all-targets --all-features
'

if command -v cargo >/dev/null 2>&1 \
  && command -v rustc >/dev/null 2>&1 \
  && command -v rustfmt >/dev/null 2>&1 \
  && command -v clippy-driver >/dev/null 2>&1; then
  sh -c "$gate"
elif command -v nix >/dev/null 2>&1; then
  nix shell \
    nixpkgs#cargo nixpkgs#rustc nixpkgs#rustfmt nixpkgs#clippy \
    -c sh -c "$gate"
else
  echo "no cargo/rustc/rustfmt/clippy toolchain and no nix to fetch them" >&2
  exit 1
fi

hive build -check . || exit 1
echo ok
