#!/usr/bin/env python3
"""Writes the licenses of all crates in Canard into the file $1.

  scripts/crate-licenses.py licenses.txt [target]

Reads the sources that cargo has downloaded, for the system it runs on or for
`target`, such as x86_64-pc-windows-msvc.
"""

import json
import re
import subprocess
import sys
from pathlib import Path

NAMED = re.compile(r"(licen[sc]e|copying|copyright|notice|unlicense)", re.IGNORECASE)
CODE = {".rs", ".py", ".sh", ".toml", ".json", ".html", ".c", ".h"}
RULE = "-" * 80


def run(*command):
    return subprocess.run(command, check=True, capture_output=True, text=True).stdout


def shipped(metadata):
    """The packages that are compiled into Canard."""
    nodes = {node["id"]: node for node in metadata["resolve"]["nodes"]}
    waiting = [it["id"] for it in metadata["packages"] if it["name"] == "canard"]
    found = set()
    while waiting:
        package = waiting.pop()
        if package in found:
            continue
        found.add(package)
        for dependency in nodes[package]["deps"]:
            if any(kind["kind"] is None for kind in dependency["dep_kinds"]):
                waiting.append(dependency["pkg"])
    packages = [it for it in metadata["packages"] if it["id"] in found and it["source"]]
    return sorted(packages, key=lambda it: (it["name"], it["version"]))


def texts(package):
    """The license files of a package, also of code that it brings along."""
    folder = Path(package["manifest_path"]).parent
    if package["source"].startswith("git+"):
        # A crate of a workspace often has its license at the root.
        root = next(it for it in [folder, *folder.parents] if (it / ".git").exists())
        files = [*folder.iterdir(), *root.iterdir(), *root.glob("assets/*")]
    else:
        files = folder.rglob("*")
    named = {it for it in files if NAMED.search(it.name) and it.suffix not in CODE}
    # Where the GPL is one of several licenses, Canard uses another.
    named = {it for it in named if "GPL" not in it.name}
    return [it.read_text(errors="replace").strip() for it in sorted(named) if it.is_file()]


def main():
    target = sys.argv[2] if len(sys.argv) > 2 else None
    if target is None:
        target = re.search(r"host: (\S+)", run("rustc", "-vV")).group(1)
    metadata = run(
        *("cargo", "metadata", "--locked", "--format-version", "1"),
        *("--filter-platform", target),
    )
    mit = Path("LICENSE").read_text().split("\n\n", 2)[2].strip()

    # Many crates have the same text, which is written once.
    users = {}
    for package in shipped(json.loads(metadata)):
        license = package["license"] or "see below"
        name = f"{package['name']} {package['version']} ({license})"
        if package["repository"]:
            name += f"\n  {package['repository']}"
        found = texts(package)
        if not found:
            authors = ", ".join(re.sub(r" <.*?>", "", it) for it in package["authors"])
            found = [f"Copyright (c) {authors or 'the authors of ' + package['name']}"]
            if "MIT" in license:
                found[0] += f"\n\n{mit}"
        for text in dict.fromkeys(found):
            users.setdefault(text, []).append(name)

    with open(sys.argv[1], "w") as file:
        file.write("Canard contains these crates, under these licenses.\n")
        for text, names in users.items():
            file.write(f"\n{RULE}\n" + "\n".join(names) + f"\n{RULE}\n\n{text}\n")


if __name__ == "__main__":
    main()
