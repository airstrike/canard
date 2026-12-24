#!/usr/bin/env bash
# Makes the icons of every platform from the drawings in ui/assets/logo.
#
# The icons are committed, so run this only after a drawing changed. Needs
# rsvg-convert (`brew install librsvg`), magick (`brew install imagemagick`) and
# the iconutil of macOS.
set -euo pipefail
cd "$(dirname "$0")/.."

LOGO_DIR="ui/assets/logo"
LINUX_DIR="assets/linux/hicolor"
WORK_DIR="$(mktemp -d)"
ICONSET_DIR="$WORK_DIR/canard.iconset"
DEV_ICONSET_DIR="$WORK_DIR/canard-dev.iconset"
trap 'rm -r "$WORK_DIR"' EXIT

# Prints the drawing $1 for an icon as wide and high as $2 pixels: the square
# and the left and upper edges of the mark move to the nearest whole pixels, so
# that no straight edge is blurred. $3 and $4 are where the mark is in the
# square of 824, $5 and $6 where its path starts, and $7 how wide that is.
fit() {
    awk -v size="$2" -v left="$3" -v top="$4" -v path_x="$5" -v path_y="$6" -v path_width="$7" '
        function whole(value) { return int(value + 0.5) }
        # The square is 824 of 1024 wide. An even number leaves equal margins.
        BEGIN {
            square = size * 824 / 1024
            half = int(square / 2)
            if (half * 2 < square) half++
            square = half * 2
            left = whole(left * square / 824)
            top = whole(top * square / 824)
            scale = (square - 2 * left) / path_width
            margin = (size - square) / 2
        }
        {
            sub(/viewBox="[^"]*"/, sprintf("viewBox=\"0 0 %d %d\"", size, size))
            sub(/<rect [^>]*rx="185"/, sprintf("<rect x=\"%d\" y=\"%d\" width=\"%d\" height=\"%d\" rx=\"%.3f\"", \
                margin, margin, square, square, 185 * square / 824))
            sub(/transform="[^"]*"/, sprintf("transform=\"translate(%.4f %.4f) scale(%.5f)\"", \
                margin + left - path_x * scale, margin + top - path_y * scale, scale))
            print
        }' "$1"
}

# Draws the icon as wide and high as $1 pixels into $2. Small ones have a
# simpler form. $3 is "dev" for the icon of "Canard Dev", which has the two
# colors the other way round.
draw() {
    mkdir -p "$(dirname "$2")"
    if (($1 <= 32)); then
        fit "$LOGO_DIR/icon-small.svg" "$1" 97 109 -84 -36 216
    else
        fit "$LOGO_DIR/icon.svg" "$1" 132 137 -78 -30 204
    fi | if [[ "${3:-}" == dev ]]; then
        sed -e 's/#08333D/#dark/g' -e 's/#FFB545/#08333D/g' -e 's/#dark/#FFB545/g'
    else
        cat
    fi | rsvg-convert --output "$2"
}

for size in 16 32 128 256 512; do
    draw "$size" "$ICONSET_DIR/icon_${size}x${size}.png"
    draw "$((size * 2))" "$ICONSET_DIR/icon_${size}x${size}@2x.png"
    draw "$size" "$DEV_ICONSET_DIR/icon_${size}x${size}.png" dev
    draw "$((size * 2))" "$DEV_ICONSET_DIR/icon_${size}x${size}@2x.png" dev
done
iconutil --convert icns --output assets/macos/canard.icns "$ICONSET_DIR"
iconutil --convert icns --output assets/macos/canard-dev.icns "$DEV_ICONSET_DIR"

for size in 16 32 48 64 128 256 512; do
    draw "$size" "$LINUX_DIR/${size}x${size}/apps/canard.png"
done

# The icon of the program on Windows, which has all sizes in one file.
for size in 16 32 48 64 128 256; do
    draw "$size" "$WORK_DIR/windows/$size.png"
done
magick "$WORK_DIR"/windows/{16,32,48,64,128,256}.png assets/windows/canard.ico

# The icon of the window on Windows and Linux.
draw 64 "$LOGO_DIR/window.png"
