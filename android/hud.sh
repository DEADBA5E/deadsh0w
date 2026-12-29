#!/bin/sh
# Build V1Z's HUD (the web /admin) into web/hud/dist with esbuild alone: no
# npm, no node_modules. The one runtime dependency (@msgpack/msgpack) is
# fetched as a pinned tarball from the registry and checked by sha256.
set -eu
repo="$(cd "$(dirname "$0")/.." && pwd)"
v1z="${V1Z_DIR:-$repo/../V1Z}"
hud="$v1z/web/hud"
cache="$repo/target/hud"
msgpack_version=3.1.3
msgpack_sha=1fef5cd691fbe3ea2695ca12c8c01a5c2c50e7014486d32037e0242c1c24bd36

command -v esbuild >/dev/null || { echo "esbuild is not on PATH (brew install esbuild)" >&2; exit 1; }

pkg="$cache/msgpack-$msgpack_version"
if [ ! -d "$pkg/package" ]; then
	mkdir -p "$pkg"
	curl -fsSL "https://registry.npmjs.org/@msgpack/msgpack/-/msgpack-$msgpack_version.tgz" -o "$pkg.tgz"
	got="$(shasum -a 256 "$pkg.tgz" | cut -d' ' -f1)"
	[ "$msgpack_sha" = "$got" ] || { echo "msgpack tarball sha256 is $got, not the pinned one" >&2; rm -rf "$pkg" "$pkg.tgz"; exit 1; }
	tar -xzf "$pkg.tgz" -C "$pkg"
fi

rm -rf "$hud/dist"
mkdir -p "$hud/dist/assets"
esbuild "$hud/src/main.ts" --bundle --format=esm --target=es2022 --minify \
	--alias:@v1z/ui="$v1z/web/ui/src" \
	--alias:@msgpack/msgpack="$pkg/package/dist.esm/index.mjs" \
	--loader:.woff2=file --loader:.svg=file --loader:.png=file \
	--asset-names=[name]-[hash] \
	--outfile="$hud/dist/assets/main.js" --log-level=warning
[ -d "$hud/public" ] && cp -R "$hud/public/." "$hud/dist/"
cat >"$hud/dist/index.html" <<'HTML'
<!doctype html>
<html lang="en">
  <head>
    <meta charset="utf-8" />
    <meta name="viewport" content="width=device-width, initial-scale=1, viewport-fit=cover" />
    <meta name="theme-color" content="#0b0d14" />
    <title>DEADSH0W</title>
    <link rel="stylesheet" href="/assets/main.css" />
  </head>
  <body>
    <div id="root"></div>
    <script type="module" src="/assets/main.js"></script>
  </body>
</html>
HTML
echo "$hud/dist"
