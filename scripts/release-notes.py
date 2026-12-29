"""Prints the changelog of one version as release text: python scripts/release-notes.py v0.1.0

This is the version's section in CHANGELOG.md. If it has none, the commits since the previous
version are listed instead, so a release never goes out without its changes.
"""

import pathlib
import re
import subprocess
import sys

CHANGELOG = pathlib.Path(__file__).parent.parent / "CHANGELOG.md"


def git(*args):
    return subprocess.run(["git", *args], capture_output=True, text=True, encoding="utf-8")


def section(version):
    text = CHANGELOG.read_text(encoding="utf-8")
    found = re.search(rf"^## {re.escape(version)}[ \t]*\n(.*?)(?=^## |\Z)", text, re.M | re.S)
    return found.group(1).strip() if found else ""


def commits(tag):
    previous = git("describe", "--tags", "--abbrev=0", "--match", "v*", f"{tag}^")
    changes = f"{previous.stdout.strip()}..{tag}" if previous.returncode == 0 else tag
    log = git("log", "--no-merges", "--format=- %s", changes)
    if log.returncode != 0:
        sys.exit(log.stderr.strip())
    # The release workflow makes these commits itself.
    lines = [line for line in log.stdout.splitlines() if "Update Scoop package to" not in line]
    return "\n".join(lines)


def main():
    tag = sys.argv[1]
    notes = section(tag.removeprefix("v")) or commits(tag)
    if not notes:
        sys.exit(f"no changes found for {tag}")
    sys.stdout.reconfigure(encoding="utf-8", newline="\n")
    print(f"## What's new\n\n{notes}")


main()
