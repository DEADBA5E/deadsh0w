#!/bin/sh
set -eu
repo="$(cd "$(dirname "$0")/.." && pwd)"
sdk="${ANDROID_HOME:-$HOME/Library/Android/sdk}"
ndk="${ANDROID_NDK_HOME:-$sdk/ndk/27.2.12479018}"
tools="$sdk/build-tools/34.0.0"
platform="$sdk/platforms/android-34/android.jar"
out="$repo/target/android"
bin="$(ls -d "$ndk"/toolchains/llvm/prebuilt/*/bin)"
clang="$bin/armv7a-linux-androideabi28-clang"

export CC_armv7_linux_androideabi="$clang" CXX_armv7_linux_androideabi="$clang++" AR_armv7_linux_androideabi="$bin/llvm-ar"
export CARGO_TARGET_ARMV7_LINUX_ANDROIDEABI_LINKER="$clang"

cargo build --manifest-path "$repo/Cargo.toml" -p deadsh0w-android --release --target armv7-linux-androideabi

rm -rf "$out"
mkdir -p "$out/apk/lib/armeabi-v7a" "$out/classes"
"$bin/llvm-strip" -o "$out/apk/lib/armeabi-v7a/libdeadsh0w_android.so" "$repo/target/armv7-linux-androideabi/release/libdeadsh0w_android.so"

javac -nowarn --release 8 -cp "$platform" -d "$out/classes" "$repo"/android/java/com/deadguild/deadsh0w/*.java
"$tools/d8" --release --min-api 28 --lib "$platform" --output "$out/apk" "$out"/classes/com/deadguild/deadsh0w/*.class

"$tools/aapt2" compile --dir "$repo/android/res" -o "$out/res.zip"
"$tools/aapt2" link -o "$out/base.apk" -I "$platform" --manifest "$repo/android/AndroidManifest.xml" --min-sdk-version 28 --target-sdk-version 34 --version-code "$(date +%s)" ${DEBUG:+--debug-mode} "$out/res.zip"
(cd "$out/apk" && zip -qr "$out/base.apk" classes.dex && zip -qr0 "$out/base.apk" lib)
"$tools/zipalign" -f -p 4 "$out/base.apk" "$out/aligned.apk"

keystore="${KEYSTORE:-$HOME/.android/debug.keystore}"
if [ ! -f "$keystore" ]; then
	mkdir -p "$(dirname "$keystore")"
	keytool -genkeypair -keystore "$keystore" -storepass android -keypass android -alias androiddebugkey -keyalg RSA -keysize 2048 -validity 10000 -dname "CN=Android Debug,O=Android,C=US"
fi
"$tools/apksigner" sign --ks "$keystore" --ks-pass "pass:${KEYSTORE_PASS:-android}" --out "$out/DEADSH0W.apk" "$out/aligned.apk"
echo "$out/DEADSH0W.apk"
