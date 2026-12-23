#!/usr/bin/env bash
# Makes the Linux packages in target/release/dist: an AppImage, which runs on
# most distributions without being installed, and a tar.gz whose folders fit
# into ~/.local or /usr/local.
#
# The program needs the glibc of the system that builds it, or a newer one, so
# .github/workflows/release.yml runs this on Ubuntu 22.04 (glibc 2.35). Needs
# curl, gcc, make, perl, pkg-config, python3 and squashfs-tools.
set -euo pipefail

fail() {
  echo "error: $*" >&2
  exit 1
}

cd "$(dirname "$0")/.."

# What starts an AppImage: it mounts the file system behind it.
runtime_version="20251108"
arch="$(uname -m)"
case "$arch" in
  x86_64) runtime_sum="2fca8b443c92510f1483a883f60061ad09b46b978b2631c807cd873a47ec260d" ;;
  aarch64) runtime_sum="00cbdfcf917cc6c0ff6d3347d59e0ca1f7f45a6df1a428a0d6d8a78664d87444" ;;
  *) fail "no AppImage runtime is known for $arch" ;;
esac

package="$(cargo pkgid --locked -p canard)"
version="${package##*[#@]}"
[[ "$version" =~ ^[0-9]+\.[0-9]+\.[0-9]+ ]] || fail "no version in '$package'"

# As in release-macos.sh: panic messages name no folders of whoever builds.
CARGO_PROFILE_RELEASE_TRIM_PATHS="all" \
  cargo build --release --locked -p canard --features vendored-openssl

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
mksquashfs "$app" "$work/squashfs" -root-owned -noappend -comp zstd -quiet -no-progress
cat "$work/runtime" "$work/squashfs" >"$dist/$name.AppImage"
chmod 755 "$dist/$name.AppImage"

echo "Created '$dist/$name.tar.gz' and '$dist/$name.AppImage'"
