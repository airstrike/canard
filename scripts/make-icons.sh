#!/usr/bin/env bash
# Makes the icons of every platform from the drawings in ui/assets/logo, and the
# icon of "Canard Dev" from those in assets/macos.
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
# simpler form.
draw() {
    mkdir -p "$(dirname "$2")"
    if (($1 <= 32)); then
        fit "$LOGO_DIR/icon-small.svg" "$1" 97 109 -84 -36 216
    else
        fit "$LOGO_DIR/icon.svg" "$1" 132 137 -78 -30 204
    fi | rsvg-convert --output "$2"
}

# Draws the icon for macOS as wide and high as $1 pixels into $2: a full square
# without a margin. macOS 26 rounds its corners. If the picture has round corners
# itself, macOS 26 adds a gradient and soft edges to the mark.
draw_square() {
    mkdir -p "$(dirname "$2")"
    sed -e 's/viewBox="[^"]*"/viewBox="100 100 824 824"/' -e 's/ rx="185"//' "$LOGO_DIR/icon.svg" \
        | rsvg-convert --width "$1" --height "$1" --output "$2"
}

# The same for "Canard Dev": the logo as a sketched blueprint. Small ones have
# thicker lines.
draw_dev() {
    mkdir -p "$(dirname "$2")"
    local drawing="assets/macos/dev.svg"
    if (($1 <= 256)); then
        drawing="assets/macos/dev-small.svg"
    fi
    rsvg-convert --width "$1" --height "$1" --output "$2" "$drawing"
}

# Without smaller sizes, macOS 26 scales the 128 one down. It would put a smaller
# picture on a gray square.
for size in 128 256 512; do
    draw_square "$size" "$ICONSET_DIR/icon_${size}x${size}.png"
    draw_square "$((size * 2))" "$ICONSET_DIR/icon_${size}x${size}@2x.png"
    draw_dev "$size" "$DEV_ICONSET_DIR/icon_${size}x${size}.png"
    draw_dev "$((size * 2))" "$DEV_ICONSET_DIR/icon_${size}x${size}@2x.png"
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

# The icon in the menu bar of macOS, 16 points wide and high on a Retina display.
# macOS uses only its shape.
rsvg-convert --width 32 --height 32 --output assets/macos/tray.png "$LOGO_DIR/mark-small.svg"
