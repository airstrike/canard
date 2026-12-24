#!/usr/bin/env bash
# Builds Canard.app in target/release/macos, or in the folder CANARD_APP_DIR.
# release-macos.sh assembles its bundle with this too.
#
# With CANARD_DEV set to a commit it builds "Canard Dev.app" instead, which can
# be installed beside Canard. install-dev-macos.sh does that.
set -euo pipefail
cd "$(dirname "$0")/.."

built="${CARGO_TARGET_DIR:-target}/release"
name="Canard"
icon="canard.icns"
if [[ -n "${CANARD_DEV+set}" ]]; then
  name="Canard Dev"
  icon="canard-dev.icns"
fi
app="${CANARD_APP_DIR:-$built/macos}/$name.app"
contents="$app/Contents"
licenses="$contents/Resources/licenses"

echo "Building $name..."
cargo build --release -p canard

echo "Assembling $app..."
mkdir -p "$contents/MacOS" "$contents/Resources"
cp assets/macos/Info.plist "$contents/Info.plist"
cp "assets/macos/$icon" "$contents/Resources/canard.icns"
cp "$built/canard" "$contents/MacOS/canard"

if [[ -n "${CANARD_DEV+set}" ]]; then
  plutil -replace CFBundleIdentifier -string fyi.airstrike.canard.dev "$contents/Info.plist"
  plutil -replace CFBundleName -string "$name" "$contents/Info.plist"
  plutil -replace CFBundleDisplayName -string "$name" "$contents/Info.plist"
  # zulip: links stay with the released app.
  plutil -remove CFBundleURLTypes "$contents/Info.plist"
fi

scripts/copy-licenses.sh "$licenses"

# macOS shows notifications only for an app whose signature covers its
# Info.plist. This one names nobody and needs no certificate.
codesign --force --sign - "$app"
touch -r "$built/canard" "$app"

echo "Created '$app'"
