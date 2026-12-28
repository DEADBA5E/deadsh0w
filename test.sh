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
gate='set -e
cargo fmt --all --check
cargo clippy --offline --all-targets --all-features -- -D warnings
cargo test --offline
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
