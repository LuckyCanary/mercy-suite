"""Collects the licences of the crates in the programs: licenses.py <Cargo.toml>... > <file>"""

import json
import pathlib
import re
import subprocess
import sys

TARGET = "x86_64-pc-windows-msvc"
NAMES = re.compile(r"(licen[sc]e|copying|notice|copyright|ofl|ufl)", re.I)
sys.stdout.reconfigure(encoding="utf-8", newline="\n")


def cargo(*args):
    return subprocess.run(["cargo", *args], check=True, capture_output=True, encoding="utf-8").stdout


crates = {}
for manifest in sys.argv[1:]:
    tree = cargo("tree", "--locked", "--manifest-path", manifest, "--target", TARGET, "-e", "normal", "--prefix", "none", "-f", "{p}")
    used = {tuple(line.split()[:2]) for line in tree.splitlines() if line}
    data = json.loads(cargo("metadata", "--locked", "--manifest-path", manifest, "--format-version", "1"))
    for crate in data["packages"]:
        if crate["id"] != data["resolve"]["root"] and (crate["name"], "v" + crate["version"]) in used:
            crates[crate["name"], crate["version"]] = crate

print("Mercy Suite and Mercy Studio contain these libraries. Their licences follow.\n")
for (name, version), crate in sorted(crates.items()):
    print(f"{name} {version}: {crate['license'] or 'see below'}")
shown = set()
for (name, version), crate in sorted(crates.items()):
    folder = pathlib.Path(crate["manifest_path"]).parent
    print(f"\n{'=' * 80}\n{name} {version}, {crate['license']}\n{crate['repository'] or ''}")
    if crate["authors"]:
        print("By", ", ".join(re.sub(r"\s*<.*?>", "", author) for author in crate["authors"]))
    for path in sorted(folder.rglob("*")):
        if path.is_file() and NAMES.search(path.name) and path.suffix.lower() in ("", ".txt", ".md", ".mit", ".apache", ".zlib"):
            text = path.read_text(encoding="utf-8", errors="replace").strip()
            if text in shown:
                print(f"\n{path.name}: the same text as above")
            else:
                shown.add(text)
                print(f"\n{text}")
