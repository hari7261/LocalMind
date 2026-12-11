"""Check all package manifests before producing either installer."""
import json
import re
import tomllib
from pathlib import Path

root = Path(__file__).resolve().parents[1]
version = (root / "VERSION").read_text().strip()
assert re.fullmatch(r"\d+\.\d+\.\d+", version), "Invalid release version"
for platform in ("android", "desktop"):
    app = root / "apps" / platform
    for manifest in (app / "package.json", app / "src-tauri/tauri.conf.json"):
        assert json.loads(manifest.read_text())["version"] == version, str(manifest)
android = root / "apps/android"
lock = json.loads((android / "package-lock.json").read_text())
assert lock["version"] == lock["packages"][""]["version"] == version
assert tomllib.loads((root / "Cargo.toml").read_text())["workspace"]["package"]["version"] == version
assert tomllib.loads((android / "src-tauri/Cargo.toml").read_text())["package"]["version"] == version
packages = tomllib.loads((android / "src-tauri/Cargo.lock").read_text())["package"]
assert next(p for p in packages if p["name"] == "localmind-android")["version"] == version
print(f"Android and Windows manifests agree on {version}")
