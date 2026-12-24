#!/usr/bin/env bash
# Builds the current code as "Canard Dev" and installs it as
# "/Applications/Canard Dev.app". Run it again to update.
#
# "Canard Dev" has its own bundle id, icon and data folders, so it can run beside
# the released Canard. This script never touches /Applications/Canard.app.
#
# The app is signed with the Developer ID certificate if the Keychain has one.
# macOS then sees each build as the same app and keeps its notification
# permission. Otherwise the signature is ad hoc and macOS can ask again.
# CANARD_SIGN_IDENTITY names another certificate.
set -euo pipefail
cd "$(dirname "$0")/.."

name="Canard Dev"
app="/Applications/$name.app"
identity="${CANARD_SIGN_IDENTITY:-Developer ID Application}"

# About shows this next to the version.
commit="$(git rev-parse --short HEAD)"
if [[ -n "$(git status --porcelain)" ]]; then
  commit="$commit, uncommitted changes"
fi

work="$(mktemp -d)"
trap 'rm -r "$work"' EXIT

CANARD_DEV="$commit" CANARD_APP_DIR="$work" scripts/build-macos.sh
built="$work/$name.app"

identities="$(security find-identity -v -p codesigning)"
if [[ "$identities" == *"$identity"* ]]; then
  codesign --force --timestamp=none --sign "$identity" "$built"
else
  echo "No certificate matches '$identity', so the signature stays ad hoc."
fi
codesign --verify --strict --deep "$built"

# An app that is running keeps the files it has open after its bundle is
# replaced, so it goes on as the old version.
running=false
if pgrep -qf "^$app/Contents/MacOS/"; then
  running=true
fi

if [[ -e "$app" ]]; then
  mv "$app" "$work/previous.app"
fi
if ! mv "$built" "$app"; then
  echo "error: the new app could not be moved to '$app'" >&2
  if [[ -e "$work/previous.app" && ! -e "$app" ]]; then
    mv "$work/previous.app" "$app"
  fi
  exit 1
fi

echo "Installed '$app' ($commit)"
if $running; then
  echo "$name is still running as the old version. Quit it and open it again."
fi
