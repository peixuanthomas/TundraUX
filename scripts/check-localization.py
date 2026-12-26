#!/usr/bin/env python3
"""Check literal production message references against the canonical English pack.

Fluent syntax, references and parameter contracts are validated by i18n's build
and behavioral tests. This check catches misspelled IDs at Rust call sites.
"""
from pathlib import Path
import re
import sys

ROOT = Path(__file__).resolve().parents[1]
LOCALES = ROOT / "crates/ascii-assets/assets/locales"
ENTRY = re.compile(r"^([A-Za-z][A-Za-z0-9_-]*)\s*=", re.MULTILINE)
CALL = re.compile(r'(?:(?:(?:i18n|tundra_sdk)::(?:msg|tr)|msg)!\s*\(\s*|localize!\s*\([^,]+,\s*)"([A-Za-z][A-Za-z0-9_-]*)"')


def entries(code, root):
    result = set()
    for path in sorted((root / code).rglob("*.ftl")):
        for identifier in ENTRY.findall(path.read_text(encoding="utf-8")):
            if identifier in result:
                raise ValueError(f"{path.relative_to(ROOT)}: duplicate message {identifier}")
            result.add(identifier)
    return result


def main():
    english = entries("en-US", LOCALES)
    chinese = entries("zh-CN", LOCALES)
    errors = []
    owners = [manifest.parent for manifest in (ROOT / "apps").glob("*/Cargo.toml")]
    owners += [module.parent for module in (ROOT / "crates/shell/src/components").glob("*/mod.rs")]
    for owner in sorted(owners):
        app = owner.name.replace("_", "-")
        directory = owner / "locales"
        for code, catalog in (("en-US", english), ("zh-CN", chinese)):
            local = entries(code, directory)
            if not local:
                errors.append(f"{app}/{code}: missing application translations")
            for key in sorted(catalog):
                if key.startswith((f"app-{app}-", f"sdk-{app}-")):
                    errors.append(f"{app}/{code}: {key} belongs in {directory.relative_to(ROOT)}")
            for key in sorted(local):
                if not key.startswith(f"app-{app}-"):
                    errors.append(f"{app}/{code}: foreign key {key}")
                if key in catalog:
                    errors.append(f"{app}/{code}: duplicate message {key}")
            catalog.update(local)
    for identifier in sorted(english - chinese):
        errors.append(f"zh-CN: missing bundled translation {identifier}")
    for identifier in sorted(chinese - english):
        errors.append(f"zh-CN: unknown bundled message {identifier}")
    count = 0
    sources = (path for root in ("crates", "apps") for path in (ROOT / root).glob("*/src/**/*.rs"))
    for path in sorted(sources):
        if "tests" in path.parts or path.name == "tests.rs":
            continue
        source = path.read_text(encoding="utf-8")
        # Inline test fixtures intentionally reference synthetic resource IDs.
        source = source.split("#[cfg(test)]\nmod tests", 1)[0]
        for match in CALL.finditer(source):
            count += 1
            relative = path.relative_to(ROOT)
            if relative.parts[0] == "apps" and not match[1].startswith(f"app-{relative.parts[1]}-"):
                errors.append(f"{relative}: use an application-owned message for {match[1]}")
            if match[1] not in english:
                line = source.count("\n", 0, match.start()) + 1
                errors.append(f"{path.relative_to(ROOT)}:{line}: unknown message {match[1]}")
    if errors:
        print("\n".join(errors), file=sys.stderr)
        return 1
    print(f"Validated {count} literal call sites and {len(english)} paired en-US/zh-CN messages.")
    return 0


if __name__ == "__main__":
    sys.exit(main())
