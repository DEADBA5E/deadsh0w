#!/bin/sh
# Build, install and start DEADSH0W on the connected droid.
set -eu
repo="$(cd "$(dirname "$0")/.." && pwd)"
sh "$repo/android/build.sh" | tail -1
adb install -r "$repo/target/android/DEADSH0W.apk" | tail -1
adb shell am force-stop com.deadguild.deadsh0w
adb logcat -c
adb shell am start -n com.deadguild.deadsh0w/.MainActivity | tail -1
