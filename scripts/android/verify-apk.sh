#!/usr/bin/env bash
set -euo pipefail

apk="${1:?Supply the signed APK}"
abi="${2:-arm64-v8a}"
sdk="${ANDROID_HOME:-${ANDROID_SDK_ROOT:-}}"
tools="$sdk/build-tools/36.0.0"
"$tools/apksigner" verify --verbose "$apk"
"$tools/zipalign" -c -P 16 -v 4 "$apk" > /dev/null
if "$tools/aapt" dump permissions "$apk" | grep -F 'android.permission.INTERNET'; then
  echo "The packaged app requests Internet access." >&2
  exit 1
fi
python3 - "$apk" "$abi" <<'PY'
import hashlib
import sys
from zipfile import ZIP_STORED, ZipFile

apk, abi = sys.argv[1:]
with ZipFile(apk) as archive:
    native = [name for name in archive.namelist() if name.startswith("lib/") and name.endswith(".so")]
    if not native or any(not name.startswith(f"lib/{abi}/") for name in native):
        raise SystemExit(f"Unexpected APK ABIs: {native}")
    for expected in ("liblocalmind_android.so", "liblocalmind_engine.so"):
        if f"lib/{abi}/{expected}" not in native:
            raise SystemExit(f"Missing native dependency: {expected}")
    name = "assets/models/Qwen3-0.6B-Q4_K_M.gguf"
    info = archive.getinfo(name)
    if info.compress_type != ZIP_STORED or info.file_size != 396705472:
        raise SystemExit("Incorrect model asset size or compression")
    with archive.open(info) as model:
        if hashlib.file_digest(model, "sha256").hexdigest() != "ac2d97712095a558e31573f62f466a3f9d93990898b0ec79d7c974c1780d524a":
            raise SystemExit("APK model hash mismatch")
    for name in ("Qwen3-LICENSE.txt", "llama.cpp-LICENSE.txt", "NOTICE.txt"):
        archive.getinfo(f"assets/models/{name}")
PY
