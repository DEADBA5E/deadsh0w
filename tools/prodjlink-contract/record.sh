#!/bin/sh
# Regenerate the L1NK golden files (crates/deadsh0w/tests/fixtures/*.l1nk) from
# the recorded captures. The deck-state parsers in main.go are L1NK's, verbatim
# (DEADBA5E/L1NK at commit 857b76a): ParseStatus, PlayerStatus and its String
# from announce.go, and Kind, kindOf and the keep-alive field extraction from
# l1nk.go's Discovery.Read. When L1NK changes its reading, run this and the
# diff is what to port into the Rust side.
set -e
cd "$(dirname "$0")" || exit 1
go build -o /tmp/prodjlink-contract .

fixtures=../../crates/deadsh0w/tests/fixtures
for session in "$fixtures"/*.session; do
  name="${session%.session}"
  /tmp/prodjlink-contract "$session" >"$name.l1nk"
done
echo "wrote $(find "$fixtures" -name '*.l1nk' | wc -l) golden files"
