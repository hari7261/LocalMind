#!/usr/bin/env bash
set -euo pipefail

apk="${1:?Supply the signed emulator APK}"
fixture="${2:?Supply the document fixture}"
if ! python3 scripts/android/e2e.py "$apk" "$fixture"; then
  mkdir -p target/android/test-results
  adb logcat -d > target/android/test-results/logcat.txt
  adb exec-out screencap -p > target/android/test-results/screenshot.png
  exit 1
fi
