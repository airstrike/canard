#!/usr/bin/env bash
# Makes a zip with Canard.exe in target/<target>/release/dist, in the Git Bash of
# Windows. Nothing is signed.
set -euo pipefail

fail() {
  echo "error: $*" >&2
  exit 1
}

cd "$(dirname "$0")/.."

package="$(cargo pkgid --locked -p canard)"
version="${package##*[#@]}"
[[ "$version" =~ ^[0-9]+\.[0-9]+\.[0-9]+ ]] || fail "no version in '$package'"

# The C runtime goes into the program, so that nobody has to install it. The
# target is named so that this counts only for the program, not for what builds
# it. As in release-macos.sh, panic messages name no folders of whoever builds.
CARGO_PROFILE_RELEASE_TRIM_PATHS="all" \
  CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_RUSTFLAGS="-C target-feature=+crt-static" \
  cargo build --release --locked -p canard --target x86_64-pc-windows-msvc

target="target/x86_64-pc-windows-msvc/release"
binary="$target/canard.exe"
if LC_ALL=C grep -a -o -i -E "users[\\/]+${USERNAME:?}[\\/][[:alnum:]_.@+\\/-]*" "$binary" |
  sort -u | sed -n '1,5p' | grep .; then
  fail "the binary names the home folder, for example as above"
fi
if LC_ALL=C grep -a -q -i "vcruntime140" "$binary"; then
  fail "the binary needs the C runtime to be installed"
fi

name="Canard-$version-windows-x86_64"
dist="$target/dist"
# Nothing of an earlier build may stay in the zip.
[[ ! -e "$dist" ]] || rm -r "$dist"
mkdir -p "$dist/$name"
cp "$binary" "$dist/$name/Canard.exe"
PYTHON=python scripts/copy-licenses.sh "$dist/$name/licenses"
(cd "$dist" && 7z a -bso0 "$name.zip" "$name")

echo "Created '$dist/$name.zip'"
