#!/bin/sh
# deploy.sh — build and install DEADSH0W on the laptop (macOS).
# The deadsh0w binary is a native desktop app (winit + wgpu + egui); on a Mac it is
# bundled into DEADSH0W.app and installed to /Applications, with a `deadsh0w` link in
# ~/.local/bin. On a non-mac host there is nothing to install, so it exits 0 (the linux
# gate stays green). Running it again is safe: it rebuilds and replaces the bundle.
set -eu
cd "$(dirname "$0")"
export PATH="$HOME/.cargo/bin:$PATH"

[ "$(uname)" = Darwin ] || { echo "deploy: this host is not macOS; DEADSH0W is a Mac app" >&2; exit 0; }

NAME=DEADSH0W
BIN=target/release/deadsh0w
APP="$NAME.app"
N=$(git rev-list --count HEAD)
SHA=$(git rev-parse --short HEAD)

# 1. build the release binary (the laptop has the toolchain)
cargo build --release

# 2. bundle it as a .app
rm -rf "build/$APP"
mkdir -p "build/$APP/Contents/MacOS"
cp "$BIN" "build/$APP/Contents/MacOS/deadsh0w"
cat > "build/$APP/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleName</key><string>$NAME</string>
  <key>CFBundleDisplayName</key><string>$NAME</string>
  <key>CFBundleExecutable</key><string>deadsh0w</string>
  <key>CFBundleIdentifier</key><string>io.deadguild.deadsh0w</string>
  <key>CFBundleVersion</key><string>$N</string>
  <key>CFBundleShortVersionString</key><string>$SHA</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>LSMinimumSystemVersion</key><string>14.0</string>
  <key>NSHighResolutionCapable</key><true/>
</dict>
</plist>
PLIST

# 3. ad-hoc sign so Gatekeeper stays quiet (the real Developer ID signing is v1)
codesign --force --deep --sign - "build/$APP" 2>/dev/null || true

# 4. install, replacing the old bundle
rm -rf "/Applications/$APP"
ditto "build/$APP" "/Applications/$APP"

# 5. a CLI link for the terminal
mkdir -p "$HOME/.local/bin"
ln -sf "/Applications/$APP/Contents/MacOS/deadsh0w" "$HOME/.local/bin/deadsh0w"

echo "deployed: DEADSH0W $SHA (build $N) to /Applications"
