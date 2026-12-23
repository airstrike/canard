#!/usr/bin/env bash
# Builds Canard.app in target/release/macos, or in the folder CANARD_APP_DIR.
# release-macos.sh assembles its bundle with this too.
set -euo pipefail
cd "$(dirname "$0")/.."

built="${CARGO_TARGET_DIR:-target}/release"
app="${CANARD_APP_DIR:-$built/macos}/Canard.app"
contents="$app/Contents"
licenses="$contents/Resources/licenses"

echo "Building Canard..."
cargo build --release -p canard

echo "Assembling $app..."
mkdir -p "$contents/MacOS" "$contents/Resources"
cp assets/macos/Info.plist "$contents/Info.plist"
cp assets/macos/canard.icns "$contents/Resources/canard.icns"
cp "$built/canard" "$contents/MacOS/canard"

scripts/copy-licenses.sh "$licenses"

# macOS shows notifications only for an app whose signature covers its
# Info.plist. This one names nobody and needs no certificate.
codesign --force --sign - "$app"
touch -r "$built/canard" "$app"

echo "Created '$app'"
