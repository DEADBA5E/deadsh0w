#!/bin/sh
# the repo kit's test: the files the descriptor promises exist, the descriptor (repo.json) names its
# scripts, and the build a build box would run here passes (hive build -check: scripts.build for each
# arch of each declared platform, as the box runs it; a repo with no build script builds nothing)
cd "$(dirname "$0")" || exit 1
for f in README.md AGENTS.md repo.json public/index.html; do
  [ -e "$f" ] || { echo "missing $f" >&2; exit 1; }
done
for k in name about platforms queue host public scripts test merge check build; do
  grep -q "\"$k\"" repo.json || { echo "repo.json has no $k" >&2; exit 1; }
done
hive build -check . || exit 1
echo ok
