#!/usr/bin/env bash
set -euo pipefail

apk="${1:?Supply the signed APK}"
abi="${2:-arm64-v8a}"
sdk="${ANDROID_HOME:-${ANDROID_SDK_ROOT:-}}"
tools="$sdk/build-tools/36.0.0"
"$tools/apksigner" verify --verbose "$apk"
"$tools/zipalign" -c -P 16 -v 4 "$apk" > /dev/null
"$tools/aapt" dump permissions "$apk" | grep -F 'android.permission.INTERNET' >/dev/null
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
    name = "assets/models/gemma-3-1b-it-Q4_K_M.gguf.ggz"
    info = archive.getinfo(name)
    models = [entry for entry in archive.namelist() if entry.endswith((".gguf", ".ggz"))]
    if models != [name] or info.compress_type != ZIP_STORED or info.file_size >= 806058240:
        raise SystemExit("Incorrect model asset size or compression")
    with archive.open(info) as packed, gzip.GzipFile(fileobj=packed) as model:
        if hashlib.file_digest(model, "sha256").hexdigest() != "8ccc5cd1f1b3602548715ae25a66ed73fd5dc68a210412eea643eb20eb75a135":
            raise SystemExit("APK model hash mismatch")
    for name in ("Gemma-LICENSE.txt", "llama.cpp-LICENSE.txt", "NOTICE.txt"):
        archive.getinfo(f"assets/models/{name}")
PY
