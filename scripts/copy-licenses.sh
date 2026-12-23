#!/usr/bin/env bash
# Copies the license of Canard, and those of what is in it, into the folder $1.
# Needs Python 3, which PYTHON can name.
set -euo pipefail

folder="$(mkdir -p "$1" && cd "$1" && pwd)"
cd "$(dirname "$0")/.."

cp LICENSE "$folder/Canard.txt"
cp ui/assets/fonts/hanken-grotesk/OFL.txt "$folder/Hanken Grotesk.txt"
cp ui/assets/fonts/ibm-plex-mono/OFL.txt "$folder/IBM Plex Mono.txt"
cp licenses/*.txt "$folder"
# Without this, Python on Windows does not write UTF-8.
PYTHONUTF8=1 "${PYTHON:-python3}" scripts/crate-licenses.py "$folder/Rust crates.txt"
