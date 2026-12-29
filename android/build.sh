#!/bin/sh
# Build DEADSH0W.apk for an arm64 droid: the native lib (cargo, outside the
# offline workspace), the web admin (esbuild, no npm), the Java classes, and
# the bundle of presets and textures. PRESETS and TEXTURES pick other folders.
set -eu
repo="$(cd "$(dirname "$0")/.." && pwd)"
. "$repo/android/env.sh"
presets="${PRESETS:-$v1z/web/site/public/presets}"
textures="${TEXTURES:-$v1z/web/site/public/milkdrop/textures}"
out="$repo/target/android"
abi=arm64-v8a

# V1Z is pinned (android/v1z-commit is the one place): one commit of the
# public repo, fetched once into target/v1z, unpatched. No sibling checkout,
# no npm, no rustup.
v1z_commit="$(cat "$repo/android/v1z-commit")"
if [ -z "${V1Z_DIR:-}" ]; then
	[ -d "$v1z/.git" ] || git clone -q https://github.com/DEADBA5E/V1Z.git "$v1z"
	if [ "$(git -C "$v1z" rev-parse HEAD)" != "$v1z_commit" ]; then
		git -C "$v1z" checkout -q -- . && { git -C "$v1z" cat-file -e "$v1z_commit" 2>/dev/null || git -C "$v1z" fetch -q origin; }
		git -C "$v1z" checkout -q "$v1z_commit"
	fi
fi
# The dead-* cuts join V1Z's own cuts before the HUD catalog (hud.sh) and the
# hud crate's build.rs list them: each module and its thumbnail into V1Z's tree.
mkdir -p "$v1z/web/ui/cuts/thumbs"
cp "$repo"/android/cuts/*.js "$v1z/web/ui/cuts/"
cp "$repo"/android/cuts/thumbs/*.jpg "$v1z/web/ui/cuts/thumbs/"
sh "$repo/android/hud.sh" >/dev/null
sh "$repo/android/web.sh"
sh "$repo/android/cargo.sh" build --release

rm -rf "$out"
mkdir -p "$out/apk/lib/$abi" "$out/apk/assets" "$out/bundle" "$out/classes"
"$bin/llvm-strip" -o "$out/apk/lib/$abi/libdeadsh0w.so" "$CARGO_TARGET_DIR/aarch64-linux-android/release/libdeadsh0w.so"
if "$bin/llvm-readelf" -d "$out/apk/lib/$abi/libdeadsh0w.so" | grep -q 'libc++_shared'; then
	cp "$bin/../sysroot/usr/lib/aarch64-linux-android/libc++_shared.so" "$out/apk/lib/$abi/"
fi

javac -nowarn --release 8 -cp "$platform" -d "$out/classes" "$repo"/android/java/com/deadguild/deadsh0w/*.java
"$tools/d8" --release --min-api 28 --lib "$platform" --output "$out/apk" "$out"/classes/com/deadguild/deadsh0w/*.class

cp -R "$v1z/crates/milkdrop/root/data" "$out/bundle/data"
cp -RL "$presets" "$out/bundle/presets"
cp -RL "$textures" "$out/bundle/textures"
cp "$v1z/assets/presets.json" "$out/bundle/presets.json"
# The droid's own scenes: WGSL fragment shaders, one file a scene, under a top
# `native/` folder in the bundle, so NEXT/RANDOM/cues list them with the presets.
mkdir -p "$out/bundle/native"
cp "$repo"/android/scenes/*.wgsl "$out/bundle/native/"
# and the picture the harness took of each (sh android/harness.sh), for the
# tracker's tiles before the scene has ever played on this droid
mkdir -p "$out/bundle/native-pictures/native"
cp "$repo"/android/scenes/thumbs/*.jpg "$out/bundle/native-pictures/native/" 2>/dev/null || true
# V1Z's cuts by name, and the thumbnail it ships for each
mkdir -p "$out/bundle/cuts"
cp "$v1z"/web/ui/cuts/thumbs/*.jpg "$out/bundle/cuts/"
(cd "$v1z/web/ui/cuts" && ls *.js *.ts | sed 's/\.[jt]s$//' | LC_ALL=C sort) >"$out/bundle/cuts.txt"
COPYFILE_DISABLE=1 tar -C "$out/bundle" --format pax -cf "$out/apk/assets/bundle.tar" cuts cuts.txt data native native-pictures presets presets.json textures
(cd "$out/bundle" && find . -type f -print0 | LC_ALL=C sort -z | xargs -0 shasum -a 256) | shasum -a 256 | cut -c1-16 >"$out/apk/assets/bundle.id"

"$tools/aapt2" compile --dir "$repo/android/res" -o "$out/res.zip"
"$tools/aapt2" link -o "$out/base.apk" -I "$platform" --manifest "$repo/android/AndroidManifest.xml" --min-sdk-version 28 --target-sdk-version 34 --version-code "$(date +%s)" ${DEBUG:+--debug-mode} "$out/res.zip"
(cd "$out/apk" && zip -qr9 "$out/base.apk" assets classes.dex lib)
"$tools/zipalign" -f -p 4 "$out/base.apk" "$out/aligned.apk"

keystore="${KEYSTORE:-$HOME/.android/debug.keystore}"
if [ ! -f "$keystore" ]; then
	mkdir -p "$(dirname "$keystore")"
	keytool -genkeypair -keystore "$keystore" -storepass android -keypass android -alias androiddebugkey -keyalg RSA -keysize 2048 -validity 10000 -dname "CN=Android Debug,O=Android,C=US"
fi
"$tools/apksigner" sign --ks "$keystore" --ks-pass "pass:${KEYSTORE_PASS:-android}" --out "$out/DEADSH0W.apk" "$out/aligned.apk"
ls -l "$out/DEADSH0W.apk"
