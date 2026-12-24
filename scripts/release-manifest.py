#!/usr/bin/env python3
"""Check a release and write the files that go with its installers (ADR-025).

    python3 scripts/release-manifest.py check v0.2.0
        The tag matches the workspace version and CHANGELOG.md has notes for it.
    python3 scripts/release-manifest.py write v0.2.0 DIR
        Also requires every installer and its signature in DIR, then writes DIR/latest.json
        (what installed apps read to find the update) and DIR/notes.md (the release text).
"""
import base64
import json
import re
import sys
import tomllib
from datetime import datetime, timezone
from pathlib import Path
from urllib.parse import quote

ROOT = Path(__file__).resolve().parent.parent
REPO = "Leac1m/novel2audiobook"
# Updater target name -> installer file pattern. All are required: an app whose package is
# missing from latest.json could not update.
PACKAGES = {
    "linux-x86_64-appimage": "*.AppImage",
    "linux-x86_64-deb": "*.deb",
    "windows-x86_64-nsis": "*-setup.exe",
}


def fail(message):
    sys.exit(f"release check failed: {message}")


def checked_version(tag):
    version = tomllib.loads((ROOT / "Cargo.toml").read_text(encoding="utf-8"))["workspace"]["package"]["version"]
    if tag != f"v{version}":
        fail(f"the tag is {tag} but the version in Cargo.toml is {version} (expected tag v{version})")
    return version


def notes_for(version):
    text = (ROOT / "CHANGELOG.md").read_text(encoding="utf-8")
    m = re.search(rf"^## {re.escape(version)}\b[^\n]*\n(.*?)(?=^## |\Z)", text, re.M | re.S)
    if not m or not m.group(1).strip():
        fail(f"CHANGELOG.md has no notes under '## {version}'")
    # Join wrapped list items: the app shows the text as it is.
    return re.sub(r"\n[ \t]+(?=[^\s-])", " ", m.group(1).strip())


def signature(package, version):
    sig = package.with_name(package.name + ".sig")
    if not sig.is_file():
        fail(f"{package.name} has no signature ({sig.name})")
    text = sig.read_text(encoding="utf-8").strip()
    # The app refuses a package whose signature names another version, or none.
    comment = base64.b64decode(text).decode("utf-8")
    if f"version:{version}" not in re.split(r"[\t\n]", comment):
        fail(f"{sig.name} was not signed for version {version}")
    return text


def write(tag, folder):
    version, platforms = checked_version(tag), {}
    notes = notes_for(version)
    for target, pattern in PACKAGES.items():
        found = sorted(folder.glob(pattern))
        if len(found) != 1:
            fail(f"expected one {pattern} in {folder}, found {[f.name for f in found]}")
        platforms[target] = {
            "signature": signature(found[0], version),
            "url": f"https://github.com/{REPO}/releases/download/{quote(tag)}/{quote(found[0].name)}",
        }
    manifest = {
        "version": version,
        "notes": notes,
        "pub_date": datetime.now(timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ"),
        "platforms": platforms,
    }
    (folder / "latest.json").write_text(json.dumps(manifest, indent=2) + "\n", encoding="utf-8")
    (folder / "notes.md").write_text(notes + "\n", encoding="utf-8")
    print(f"wrote latest.json for {version}: {', '.join(platforms)}")


def main():
    match sys.argv[1:]:
        case ["check", tag]:
            notes_for(checked_version(tag))
            print(f"{tag} is ready to build")
        case ["write", tag, folder]:
            write(tag, Path(folder))
        case _:
            sys.exit(__doc__)


main()
