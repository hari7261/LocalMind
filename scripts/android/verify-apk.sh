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
import gzip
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
    name = "assets/models/Qwen3-0.6B-Q3_K_S.gguf.ggz"
    info = archive.getinfo(name)
    models = [entry for entry in archive.namelist() if entry.endswith((".gguf", ".ggz"))]
    if models != [name] or info.compress_type != ZIP_STORED or info.file_size >= 323075776:
        raise SystemExit("Incorrect model asset size or compression")
    with archive.open(info) as packed, gzip.GzipFile(fileobj=packed) as model:
        if hashlib.file_digest(model, "sha256").hexdigest() != "1d61e10a443e3e335a979eecde30bab6c2489a1e876632e22e0695178d368b67":
            raise SystemExit("APK model hash mismatch")
    for name in ("Qwen3-LICENSE.txt", "llama.cpp-LICENSE.txt", "NOTICE.txt"):
        archive.getinfo(f"assets/models/{name}")
PY
