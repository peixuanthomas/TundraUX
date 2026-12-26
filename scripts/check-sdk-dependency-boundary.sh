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

def check_catalog(directory, name):
    for locale in ("en-US", "zh-CN"):
        directory_locale = directory / "locales" / locale
        keys = [key for source in directory_locale.glob("*.ftl")
                for key in re.findall(r"^([a-zA-Z][\w-]*)\s*=", source.read_text(encoding="utf-8"), re.M)]
        if any(not key.startswith(name + "-") for key in keys):
            raise SystemExit(f"non-namespaced application message in {directory_locale}")
        if not {name + "-name", name + "-description"} <= set(keys):
            raise SystemExit(f"missing catalog labels in {directory_locale}")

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
    check_catalog(directory, name)
    checked += 1

component_labels = set()
for module in Path("crates/shell/src/components").glob("*/mod.rs"):
    directory = module.parent
    name = "app-" + directory.name.replace("_", "-")
    if name in packages or (directory / "Cargo.toml").is_file():
        raise SystemExit(f"{directory} must be a Shell module only")
    check_catalog(directory, name)
    component_labels.add(name)

app_crates = {p["name"] for p in workspace["packages"] if p["name"].startswith("app-")}
if "app" in packages or Path("crates/app/Cargo.toml").exists():
    raise SystemExit("The retired app package must not be linked or recreated")
services = {"session-core", "document-engine", "file-service", "launch-service",
            "diagnostic-service", "update-service"}
if missing := services - packages.keys():
    raise SystemExit(f"missing shared services: {missing}")

links = {name: {dep["name"] for dep in p["dependencies"] if dep.get("path")} for name, p in packages.items()}
for name, dependencies in links.items():
    linked = dependencies & app_crates
    if name == "shell":
        if linked != app_crates:
            raise SystemExit(f"unregistered applications: {app_crates - linked}")
    elif linked:
        raise SystemExit(f"{name} depends on concrete applications: {linked}")

def check_dependencies(root, forbidden):
    seen = set()
    pending = [root]
    while pending:
        current = pending.pop()
        if current in seen:
            continue
        seen.add(current)
        if blocked := links.get(current, set()) & forbidden:
            raise SystemExit(f"{root}: {current} depends on {blocked}")
        pending.extend(links.get(current, set()))

for service in services:
    check_dependencies(service, {"ui", "shell"} | app_crates)
check_dependencies("ui", {"shell", "file-service", "launch-service", "diagnostic-service", "update-service"})

app_import = re.compile(r"\b(?:" + "|".join(sorted(name.replace("-", "_") for name in app_crates)) + r")\s*::")
for export in re.finditer(r"\bpub(?:\([^)]*\))?\s+use\s+[^;]+;", entries):
    if app_import.search(export[0]):
        raise SystemExit(f"{registry}: bind App behavior to SDK contracts instead of re-exporting it")
for path in Path("crates/shell/src").rglob("*.rs"):
    if path != registry and app_import.search(path.read_text(encoding="utf-8")):
        raise SystemExit(f"{path}: access concrete applications through the executable registry")

app_label = re.compile(r'"(?:' + "|".join(sorted(app_crates | component_labels)) + r')-[\w-]+"')
for path in Path("crates/ui/src").rglob("*.rs"):
    if match := app_label.search(path.read_text(encoding="utf-8")):
        raise SystemExit(f"{path}: supply {match[0]} through the template")

sdk = packages["tundra-sdk"]
if {dep["name"] for dep in sdk["dependencies"]} - {"i18n", "serde", "url"}:
    raise SystemExit("unexpected SDK dependency")
drawing = re.compile(r"\b(Rect|Frame|Buffer|KeyEvent|MouseEvent|HitMap|ShellCommand|ratatui|crossterm)\b")
for path in [*Path("apps").glob("*/src/**/*.rs"), *Path("crates/sdk/src").rglob("*.rs")]:
    if match := drawing.search(path.read_text(encoding="utf-8")):
        raise SystemExit(f"{path}: renderer-specific identifier {match[0]}")
print(f"Checked {checked} independent applications, {len(component_labels)} Shell components, SDK and {len(services)} shared services.")
PY

cargo tree --locked -p tundra-sdk --all-features --prefix none |
  awk '$1 ~ /^(app|app-.*|shell|platform|ui|ratatui.*|crossterm|auto-admin|.*-runtime|workspace-protocol)$/ { print "Unexpected dependency:", $1; bad = 1 } END { exit bad }'
