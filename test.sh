#!/bin/sh
# deadsh0w gate: the repo kit's files exist, the descriptor (repo.json) names its
# scripts, and the Rust workspace is formatted, clippy-clean, and tested at 100%
# line and function coverage. v0 is CPU-only with no external crates beyond the
# vendored serde stack, so the build needs no network. On wing1 (NixOS) the
# toolchain (cargo, rustc, rustfmt, clippy, cargo-llvm-cov, llvm) comes from nix
# when it is not already on PATH.
set -e
cd "$(dirname "$0")" || exit 1

for f in \
  README.md AGENTS.md repo.json validate.json public/index.html \
  Cargo.toml \
  crates/rend3r/Cargo.toml crates/rend3r/src/lib.rs \
  crates/rend3r/src/model.rs crates/rend3r/src/paint.rs \
  crates/rend3r/src/cue.rs \
  crates/rend3r/src/export.rs \
  crates/rend3r/src/viz/mod.rs crates/rend3r/src/viz/catalog.rs \
  crates/rend3r/src/viz/loom.rs crates/rend3r/src/viz/sand.rs \
  crates/rend3r/src/viz/wave.rs \
  crates/deadsh0w/Cargo.toml crates/deadsh0w/src/main.rs \
  crates/deadsh0w/src/lib.rs crates/deadsh0w/src/cli.rs \
  crates/deadsh0w/src/deck.rs crates/deadsh0w/src/server.rs \
  crates/deadsh0w/src/show.rs; do
  [ -e "$f" ] || { echo "missing $f" >&2; exit 1; }
done
for k in name about platforms queue host public scripts test merge check build validate; do
  grep -q "\"$k\"" repo.json || { echo "repo.json has no $k" >&2; exit 1; }
done

# The whole gate runs in one toolchain shell, so nix (when used) is entered once.
gate='set -e
cargo fmt --all --check
cargo clippy --all-targets --all-features -- -D warnings
export LLVM_COV="$(command -v llvm-cov)"
export LLVM_PROFDATA="$(command -v llvm-profdata)"
cargo llvm-cov --fail-under-lines 100 --fail-under-functions 100 --summary-only
'

if command -v cargo >/dev/null 2>&1 \
  && command -v rustc >/dev/null 2>&1 \
  && command -v rustfmt >/dev/null 2>&1 \
  && command -v clippy-driver >/dev/null 2>&1 \
  && command -v cargo-llvm-cov >/dev/null 2>&1 \
  && command -v llvm-cov >/dev/null 2>&1 \
  && command -v llvm-profdata >/dev/null 2>&1; then
  sh -c "$gate"
elif command -v nix >/dev/null 2>&1; then
  nix shell \
    nixpkgs#cargo nixpkgs#rustc nixpkgs#rustfmt nixpkgs#clippy \
    nixpkgs#cargo-llvm-cov nixpkgs#llvm \
    -c sh -c "$gate"
else
  echo "no cargo/rustc/rustfmt/clippy/llvm toolchain and no nix to fetch them" >&2
  exit 1
fi

hive build -check . || exit 1
echo ok
