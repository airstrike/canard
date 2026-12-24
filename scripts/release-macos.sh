#!/usr/bin/env bash
# Makes a Canard.app that other people can open, and that updates itself:
# signed with a Developer ID, notarized by Apple and packed by Velopack.
#
#   scripts/release-macos.sh
#   scripts/release-macos.sh --skip-notarization    # stops after the signature
#   scripts/release-macos.sh --rehearsal 0.1.1 /tmp/releases
#
# In target/release/dist are then the files for the release on GitHub:
#
#   Canard-<version>-macos-<arch>.zip            the app, for people
#   Canard-<version>-macos-<arch>-full.nupkg     the app, for older versions
#   releases.macos-<arch>.json                   where those find it
#
# A rehearsal puts the files of an app that is not Canard into a folder, in the
# way GitHub offers them. Nothing is notarized. The app asks for new versions
# where CANARD_RELEASES says, such as http://127.0.0.1:8000, which `python3 -m
# http.server --directory <folder>` answers for.
#
# Apple's notary gets its credentials from the Keychain, where
# `xcrun notarytool store-credentials canard-notary` has saved them.
# CANARD_NOTARY_PROFILE names another profile, CANARD_SIGN_IDENTITY another
# certificate.
set -euo pipefail

fail() {
  echo "error: $*" >&2
  exit 1
}

cd "$(dirname "$0")/.."

package="$(cargo pkgid -p canard)"
version="${package##*[#@]}"
name="Canard"
dist="target/release/dist"
notarize=true
rehearsal=""
case "$#:${1:-}" in
  0:) ;;
  1:--skip-notarization) notarize=false ;;
  3:--rehearsal)
    [[ -n "${CANARD_RELEASES:-}" ]] || fail "CANARD_RELEASES does not say where the releases will be"
    notarize=false
    version="$2"
    rehearsal="$3"
    name="CanardRehearsal"
    dist="$rehearsal/download/v$version"
    ;;
  *) fail "usage: scripts/release-macos.sh [--skip-notarization | --rehearsal <version> <folder>]" ;;
esac
[[ -n "$rehearsal" || -z "${CANARD_RELEASES:-}" ]] || fail "CANARD_RELEASES is only for a rehearsal"
[[ -z "${CANARD_DEV+set}" ]] || fail "CANARD_DEV is set, which would build \"Canard Dev\""
[[ "$version" =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]] || fail "no version for a release in '$version'"

identity="${CANARD_SIGN_IDENTITY:-Developer ID Application}"
profile="${CANARD_NOTARY_PROFILE:-canard-notary}"
app="$dist/Canard.app"

# Checked before the build, which takes a while.
identities="$(security find-identity -v -p codesigning)"
[[ "$identities" == *"$identity"* ]] ||
  fail "the Keychain has no valid signing identity that matches '$identity'"

# What packs the app has to fit what is in it.
PATH="$PATH:$HOME/.dotnet/tools"
velopack="$(sed -n '/^name = "velopack"$/ { n; s/^version = "\(.*\)"$/\1/p; }' Cargo.lock)"
tools="$(dotnet tool list --global)"
[[ "$(awk '$1 == "vpk" { print $2 }' <<<"$tools")" == "$velopack" ]] ||
  fail "vpk $velopack is missing: 'dotnet tool update --global vpk --version $velopack'"

# Nothing of an earlier release may stay in the bundle or beside it.
work="$(mktemp -d)"
mkdir -p "$dist"
for earlier in "$app" "$dist/$name"-*-macos-* "$dist"/releases.macos-*.json; do
  [[ ! -e "$earlier" ]] || mv "$earlier" "$work/"
done

# Panic messages name source files, by default with their full path and so with
# the home folder of whoever builds. trim-paths shortens them. Other flags mean
# that everything compiles again, so this build has a target folder of its own
# and the ordinary release build keeps its cache.
built="$work/built/Canard.app"
CARGO_TARGET_DIR="target/trimmed" CARGO_PROFILE_RELEASE_TRIM_PATHS="all" \
  CANARD_APP_DIR="$work/built" scripts/build-macos.sh

# trim-paths reaches only Rust code; C code and build scripts can add paths too.
binary="$built/Contents/MacOS/canard"
paths="$(LC_ALL=C grep -a -o -F "$HOME" "$binary" | wc -l | tr -d ' ' || true)"
if [[ "$paths" != 0 ]]; then
  LC_ALL=C grep -a -o -E "${HOME}[[:alnum:]_./@+-]*" "$binary" | sort -u | sed -n '1,5p' >&2
  fail "the binary names the home folder $paths times, for example as above"
fi

for key in CFBundleShortVersionString CFBundleVersion; do
  plutil -replace "$key" -string "$version" "$built/Contents/Info.plist"
done
if [[ -n "$rehearsal" ]]; then
  # It must not get the notifications and the links that are for Canard.
  plutil -replace CFBundleIdentifier -string fyi.airstrike.canard.rehearsal "$built/Contents/Info.plist"
  plutil -remove CFBundleURLTypes "$built/Contents/Info.plist"
fi

# Velopack adds the program that replaces the app, signs both with the hardened
# runtime, has Apple notarize them, and packs them. Canard needs no
# entitlements. Without these Velopack would give it some.
entitlements="$work/none.entitlements"
plutil -create xml1 "$entitlements"
case "$(lipo -archs "$binary")" in
  arm64) arch=arm64 runtime=osx-arm64 ;;
  x86_64) arch=x86_64 runtime=osx-x64 ;;
  *) fail "no release is known for these processors: $(lipo -archs "$binary")" ;;
esac
channel="macos-$arch"
options=(--packId "$name" --packTitle Canard --packAuthors "Andy Terra" --packVersion "$version"
  --packDir "$built" --mainExe canard --runtime "$runtime" --channel "$channel"
  --signAppIdentity "$identity" --signEntitlements "$entitlements" --signDisableDeep
  --noInst --delta None --outputDir "$work/packed")
if $notarize; then
  options+=(--notaryProfile "$profile")
fi
vpk pack --skip-updates "${options[@]}"

# What people get, as they get it.
packed="$work/packed/$name-$channel-Portable.zip"
ditto -x -k "$packed" "$work/unpacked"
mv "$work/unpacked/Canard.app" "$app"

echo "Verifying the signature..."
codesign --verify --strict --deep --verbose=2 "$app"
for code in "$app" "$app/Contents/MacOS/UpdateMac"; do
  signature="$(codesign --display --verbose=2 "$code" 2>&1)"
  grep -E '^(Identifier|Authority=Developer ID|TeamIdentifier|Timestamp)|flags=' <<<"$signature" || true
  grep -q '^Authority=Developer ID Application' <<<"$signature" ||
    fail "the certificate is not a Developer ID Application"
  grep -Eq 'flags=[^ ]*\([^)]*runtime' <<<"$signature" ||
    fail "the signature lacks the hardened runtime"
  grep -q '^Timestamp=' <<<"$signature" || fail "the signature has no secure timestamp"
  grep -Eq '^TeamIdentifier=[A-Z0-9]{10}$' <<<"$signature" || fail "the signature names no team"
done
given="$(codesign --display --entitlements - --xml "$app" 2>/dev/null)"
[[ "$given" != *"<key>"* ]] || fail "the app has entitlements"

if ! $notarize && [[ -z "$rehearsal" ]]; then
  echo
  echo "Signed but NOT notarized: '$app' is not for other people."
  echo "macOS will refuse to open it on their computers."
  exit 0
fi

if $notarize; then
  xcrun stapler validate "$app"
  spctl --assess --type execute --verbose=2 "$app"
fi

zip="$dist/$name-$version-$channel.zip"
update="$dist/$name-$version-$channel-full.nupkg"
list="$dist/releases.$channel.json"
cp "$packed" "$zip"
cp "$work/packed/${update##*/}" "$update"
cp "$work/packed/${list##*/}" "$list"
if [[ -n "$rehearsal" ]]; then
  mkdir -p "$rehearsal/latest/download"
  cp "$list" "$rehearsal/latest/download/"
fi

echo "Created '$zip', '$update' and '$list'"
