#!/bin/sh
# Run the cuts harness: fetch V1Z if missing (the build's own pin), copy the
# dead-* cuts into V1Z's tree exactly as android/build.sh does, serve the
# harness, then drive headless Chromium for screenshots and a bench run.
set -eu
repo="$(cd "$(dirname "$0")/../../.." && pwd)"
# The harness has its own V1Z tree, so it never moves target/v1z (the one the
# build uses), and it reads the build's pin from the one place: android/v1z-commit.
v1z="${V1Z_DIR:-$repo/target/v1z-harness}"
v1z_commit="$(cat "$repo/android/v1z-commit")"
out="${SHOTS_DIR:-$repo/target/cut-shots}"

if [ ! -d "$v1z/.git" ]; then
  git clone -q https://github.com/DEADBA5E/V1Z.git "$v1z"
fi
git -C "$v1z" checkout -q "$v1z_commit"

# The same copy android/build.sh performs: the dead-* cuts join V1Z's own.
cp "$repo"/android/cuts/*.js "$v1z/web/ui/cuts/"
mkdir -p "$v1z/web/ui/cuts/thumbs"
cp "$repo"/android/cuts/thumbs/*.jpg "$v1z/web/ui/cuts/thumbs/"

PORT="${PORT:-8791}"
CUTS_ROOT="$v1z/web/ui/cuts" node "$repo/android/cuts/harness/serve.js" &
srv=$!
trap 'kill $srv 2>/dev/null || true' EXIT
sleep 1

OUT="$out" PORT="$PORT" node "$repo/android/cuts/harness/shots.js"
