#!/usr/bin/env bash
# Makes the Linux packages in target/release/dist: an AppImage, which runs on
# most distributions without being installed, and a tar.gz whose folders fit
# into ~/.local or /usr/local. With the .zsync file beside the AppImage, tools
# such as AppImageUpdate download only the changed parts of a new version.
#
# The program needs the glibc of the system that builds it, or a newer one, so
# .github/workflows/release.yml runs this on Ubuntu 22.04 (glibc 2.35). Needs
# curl, gcc, make, perl, pkg-config, python3 and file.
set -euo pipefail

fail() {
  echo "error: $*" >&2
  exit 1
}

cd "$(dirname "$0")/.."

# What starts an AppImage: it mounts the file system behind it.
runtime_version="20251108"
# appimagetool makes the AppImage and its .zsync file.
tool_version="1.9.1"
arch="$(uname -m)"
case "$arch" in
  x86_64)
    runtime_sum="2fca8b443c92510f1483a883f60061ad09b46b978b2631c807cd873a47ec260d"
    tool_sum="ed4ce84f0d9caff66f50bcca6ff6f35aae54ce8135408b3fa33abfc3cb384eb0"
    ;;
  aarch64)
    runtime_sum="00cbdfcf917cc6c0ff6d3347d59e0ca1f7f45a6df1a428a0d6d8a78664d87444"
    tool_sum="f0837e7448a0c1e4e650a93bb3e85802546e60654ef287576f46c71c126a9158"
    ;;
  *) fail "no AppImage runtime or appimagetool is known for $arch" ;;
esac

package="$(cargo pkgid --locked -p canard)"
version="${package##*[#@]}"
[[ "$version" =~ ^[0-9]+\.[0-9]+\.[0-9]+ ]] || fail "no version in '$package'"

# As in release-macos.sh: panic messages name no folders of whoever builds.
# For openssl-sys, a flag of rustc does that. With trim-paths, the flags that it
# compiles OpenSSL with name the folders, and OpenSSL keeps its flags in the
# library.
CARGO_PROFILE_RELEASE_TRIM_PATHS="all" \
  cargo build --release --locked -p canard --features vendored-openssl \
  -Zprofile-rustflags \
  --config "profile.release.package.openssl-sys.trim-paths='none'" \
  --config "profile.release.package.openssl-sys.rustflags=['--remap-path-prefix=$HOME=/home']"

target="${CARGO_TARGET_DIR:-target}/release"
binary="$target/canard"
if LC_ALL=C grep -a -o -E "${HOME}/[[:alnum:]_./@+-]*" "$binary" | sort -u | sed -n '1,5p' | grep .; then
  fail "the binary names the home folder, for example as above"
fi

# Every distribution has these. What draws the window is loaded at run time.
ldd "$binary"
needed="$(objdump -p "$binary" | awk '$1 == "NEEDED" { print $2 }')"
for library in $needed; do
  case "$library" in
    libc.so.6 | libm.so.6 | libgcc_s.so.1 | libdl.so.2 | libpthread.so.0 | ld-linux-*) ;;
    *) fail "the binary needs $library, which not every distribution has" ;;
  esac
done
echo "Needs $(objdump -T "$binary" | grep -o 'GLIBC_[0-9.]*' | sort -Vu | tail -n 1) or newer"

work="$(mktemp -d)"
trap 'rm -r "$work"' EXIT
dist="$target/dist"
name="Canard-$version-linux-$arch"
tree="$work/$name"
mkdir -p "$dist"

install -Dm755 "$binary" "$tree/bin/canard"
strip "$tree/bin/canard"
install -Dm644 assets/linux/canard.desktop "$tree/share/applications/canard.desktop"
mkdir -p "$tree/share/icons"
cp -R assets/linux/hicolor "$tree/share/icons/hicolor"
scripts/copy-licenses.sh "$tree/share/licenses/canard"
# OpenSSL is only in these packages, so its license is not among those.
openssl="$(sed -n '/^name = "openssl-src"$/ { n; s/^version = "\(.*\)"$/\1/p; }' Cargo.lock)"
cp "${CARGO_HOME:-$HOME/.cargo}"/registry/src/*/"openssl-src-$openssl"/openssl/LICENSE.txt \
  "$tree/share/licenses/canard/OpenSSL.txt"
chmod -R u=rwX,go=rX "$tree"
tar --owner=0 --group=0 --numeric-owner -C "$work" -czf "$dist/$name.tar.gz" "$name"

# An AppImage is this runtime with a squashfs right behind it.
app="$work/AppDir"
mkdir "$app"
cp -R "$tree" "$app/usr"
ln -s usr/bin/canard "$app/AppRun"
cp assets/linux/canard.desktop "$app/canard.desktop"
cp assets/linux/hicolor/256x256/apps/canard.png "$app/canard.png"
ln -s canard.png "$app/.DirIcon"
curl -fsSL --retry 3 -o "$work/runtime" \
  "https://github.com/AppImage/type2-runtime/releases/download/$runtime_version/runtime-$arch"
echo "$runtime_sum  $work/runtime" | sha256sum --check --quiet
curl -fsSL --retry 3 -o "$work/appimagetool" \
  "https://github.com/AppImage/appimagetool/releases/download/$tool_version/appimagetool-$arch.AppImage"
echo "$tool_sum  $work/appimagetool" | sha256sum --check --quiet
chmod +x "$work/appimagetool"
# AppImageUpdate looks for the new version in the latest GitHub release.
updates="gh-releases-zsync|airstrike|canard|latest|Canard-*-linux-$arch.AppImage.zsync"
cd "$dist"
APPIMAGE_EXTRACT_AND_RUN=1 ARCH="$arch" "$work/appimagetool" \
    --runtime-file "$work/runtime" -u "$updates" "$app" "$name.AppImage"

echo "Created '$dist/$name.tar.gz', '$dist/$name.AppImage' and '$dist/$name.AppImage.zsync'"
