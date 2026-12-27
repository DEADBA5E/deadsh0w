#!/bin/sh
# deadsh0w gate: the repo kit's files exist, the descriptor (repo.json) names its scripts,
# and the Rust workspace builds and tests. v0 is CPU-only with no external crates, so the
# build needs no network. On wing1 (NixOS) cargo/rustc come from nix when not already on PATH.
set -e
cd "$(dirname "$0")" || exit 1

for f in \
  README.md AGENTS.md repo.json validate.json public/index.html \
  Cargo.toml \
  crates/rend3r/Cargo.toml crates/rend3r/src/lib.rs \
  crates/deadsh0w/Cargo.toml crates/deadsh0w/src/main.rs; do
  [ -e "$f" ] || { echo "missing $f" >&2; exit 1; }
done
for k in name about platforms queue host public scripts test merge check build; do
  grep -q "\"$k\"" repo.json || { echo "repo.json has no $k" >&2; exit 1; }
done

if command -v cargo >/dev/null 2>&1 && command -v rustc >/dev/null 2>&1; then
  cargo build
  cargo test
elif command -v nix >/dev/null 2>&1; then
  nix shell nixpkgs#cargo nixpkgs#rustc -c sh -c 'cargo build && cargo test'
else
  echo "no cargo/rustc and no nix to fetch them" >&2
  exit 1
fi

hive build -check . || exit 1
echo ok
