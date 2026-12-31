#!/usr/bin/env bash
# The Linux checks of .github/workflows/ci.yml, in an Apple container.
#
# Needs `container system start` first. The toolchain and the build are kept in
# a volume between runs; `container volume rm canard-linux` throws them away.
set -euo pipefail

VOLUME="canard-linux"
IMAGE="ubuntu:26.04"
REPO="$(cd "$(dirname "$0")/.." && pwd)"

container volume inspect "$VOLUME" >/dev/null 2>&1 || container volume create "$VOLUME"

# Works on a copy, since the build of `ui` writes into its source folder.
container run --rm --cpus 6 --memory 12G \
    --volume "$REPO:/repo:ro" --volume "$VOLUME:/work" \
    --env CARGO_HOME=/work/cargo --env RUSTUP_HOME=/work/rustup \
    --env RUST_TEST_THREADS=1 \
    "$IMAGE" bash -euxo pipefail -c '
export DEBIAN_FRONTEND=noninteractive PATH="/work/cargo/bin:$PATH"
apt-get -qq update
apt-get -qq install --no-install-recommends \
    ca-certificates curl dbus-daemon fonts-noto-color-emoji gcc git libc6-dev libssl-dev \
    mesa-vulkan-drivers pkg-config rsync tzdata >/dev/null
command -v rustup || curl -sSf https://sh.rustup.rs | sh -s -- -y --default-toolchain none

rsync --archive --delete --exclude=/.git --exclude=/target \
    --exclude=/ui/src/icon.rs --exclude=/ui/assets/fonts/lucide.ttf /repo/ /work/canard
cd /work/canard
rustup toolchain install --profile minimal

# Formatting comes after a build, which writes `ui/src/icon.rs`.
cargo clippy --workspace --all-targets --locked --message-format=short -- -D warnings
cargo fmt --check
cargo test --workspace --locked --no-fail-fast --message-format=short
'
