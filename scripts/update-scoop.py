"""Points bucket/tidyrust.json at a published release: python scripts/update-scoop.py v0.1.0

Downloads the zip and checks it against the release's own checksum before writing anything.
"""

import hashlib
import json
import pathlib
import re
import sys
import urllib.request

MANIFEST = pathlib.Path(__file__).parent.parent / "bucket" / "tidyrust.json"


def download(url):
    with urllib.request.urlopen(url, timeout=60) as response:
        return response.read()


def main():
    tag = sys.argv[1]
    if not re.fullmatch(r"v\d+\.\d+\.\d+", tag):
        sys.exit(f"{tag} is not a release tag such as v0.1.0")
    version = tag[1:]

    manifest = json.loads(MANIFEST.read_text(encoding="utf-8"))
    template = manifest["autoupdate"]["architecture"]["64bit"]["url"]
    url = template.replace("$version", version)
    digest = hashlib.sha256(download(url)).hexdigest()
    published = download(url + ".sha256").decode().split()[0]
    if digest != published:
        sys.exit(f"checksum mismatch: the zip has {digest}, the release says {published}")

    manifest["version"] = version
    manifest["architecture"]["64bit"] = {"url": url, "hash": digest}
    text = json.dumps(manifest, indent=4) + "\n"
    MANIFEST.write_text(text, encoding="utf-8", newline="\n")
    print(f"Scoop package is at {version}")


main()
