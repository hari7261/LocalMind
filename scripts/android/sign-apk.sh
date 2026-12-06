#!/usr/bin/env bash
set -euo pipefail

src="${1:?Supply unsigned release APK}"
dest="${2:?Supply output APK path}"
key="${3:?Supply development keystore path}"
sdk="${ANDROID_HOME:-${ANDROID_SDK_ROOT:-}}"
tools="$sdk/build-tools/36.0.0"
mkdir -p "$(dirname "$dest")" "$(dirname "$key")"
if [[ ! -f "$key" ]]; then
  keytool -genkeypair -keystore "$key" -storepass android -keypass android \
    -alias localmind-development -keyalg RSA -keysize 2048 -validity 3650 \
    -dname 'CN=LocalMind Android Development'
fi
aligned="$(mktemp --suffix=.apk)"
trap 'rm -f "$aligned"' EXIT
"$tools/zipalign" -f -P 16 4 "$src" "$aligned"
"$tools/apksigner" sign --ks "$key" --ks-key-alias localmind-development \
  --ks-pass pass:android --key-pass pass:android --out "$dest" "$aligned"
