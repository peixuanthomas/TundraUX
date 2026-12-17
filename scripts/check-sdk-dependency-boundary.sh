#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."

# Check all target-specific, test and build dependencies, even on a different host OS.
python3 - <<'PY'
import json
import re
import subprocess
from pathlib import Path

workspace = json.loads(subprocess.check_output(["cargo", "metadata", "--no-deps", "--locked", "--format-version=1"]))
registry = Path("crates/shell/src/process_host/registry.rs")
entries = registry.read_text(encoding="utf-8")
packages = {p["name"]: p for p in workspace["packages"]}
checked = 0
for manifest in sorted(Path("apps").glob("*/Cargo.toml")):
    directory = manifest.parent
    key = directory.name
    name = "app-" + key
    package = packages[name]
    if Path(package["manifest_path"]).resolve() != manifest.resolve():
        raise SystemExit(f"wrong manifest for {name}")
    if {dep["name"] for dep in package["dependencies"]} != {"tundra-sdk"}:
        raise SystemExit(f"{name} must depend only on tundra-sdk")
    if not (directory / "README.md").is_file() or f'"{key}", {name.replace("-", "_")},' not in entries:
        raise SystemExit(f"missing README or registration for {name}")
    for locale in ("en-US", "zh-CN"):
        directory_locale = directory / "locales" / locale
        keys = [key for source in directory_locale.glob("*.ftl")
                for key in re.findall(r"^([a-zA-Z][\w-]*)\s*=", source.read_text(encoding="utf-8"), re.M)]
        if any(not key.startswith(name + "-") for key in keys):
            raise SystemExit(f"non-namespaced application message in {directory_locale}")
        if not {name + "-name", name + "-description"} <= set(keys):
            raise SystemExit(f"missing catalog labels in {directory_locale}")
    checked += 1

app_crates = {p["name"] for p in workspace["packages"] if p["name"].startswith("app-")}
for package in workspace["packages"]:
    linked = {dep["name"] for dep in package["dependencies"]} & app_crates
    if package["name"] == "shell":
        if linked != app_crates:
            raise SystemExit(f"unregistered applications: {app_crates - linked}")
    elif linked:
        raise SystemExit(f"{package['name']} depends on concrete applications: {linked}")

app_import = re.compile(r"\b(?:" + "|".join(sorted(name.replace("-", "_") for name in app_crates)) + r")\s*::")
for path in Path("crates/shell/src").rglob("*.rs"):
    if path != registry and app_import.search(path.read_text(encoding="utf-8")):
        raise SystemExit(f"{path}: access concrete applications through the executable registry")

sdk = packages["tundra-sdk"]
if {dep["name"] for dep in sdk["dependencies"]} - {"i18n", "serde", "url"}:
    raise SystemExit("unexpected SDK dependency")
drawing = re.compile(r"\b(Rect|Frame|Buffer|KeyEvent|MouseEvent|HitMap|ShellCommand|ratatui|crossterm)\b")
for path in [*Path("apps").glob("*/src/**/*.rs"), *Path("crates/sdk/src").rglob("*.rs")]:
    if match := drawing.search(path.read_text(encoding="utf-8")):
        raise SystemExit(f"{path}: renderer-specific identifier {match[0]}")
print(f"Checked {checked} independent application manifests and their public contracts.")
PY

cargo tree --locked -p tundra-sdk --all-features --prefix none |
  awk '$1 ~ /^(app|app-.*|shell|platform|ui|ratatui.*|crossterm|auto-admin|.*-runtime|workspace-protocol)$/ { print "Unexpected dependency:", $1; bad = 1 } END { exit bad }'
