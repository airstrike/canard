# Canard Emoji

Canard ships its original artwork as a COLR v0/CPAL font. Cargo uses the
checked-in `CanardEmoji.ttf` and `coverage.txt` directly. Coverage lists
whole Unicode sequences in code point order, one per line, without U+FE0F.
The font accepts the emoji selector on base characters.

To change a drawing, edit the SVG sheets in `artwork/`. Each exported group
in `<defs>` uses a 48 × 48 grid and a lowercase Unicode ID such as `u1f986`
or `u2764_200d_1f525`. Other IDs name reusable parts and preview layouts.
On sheets marked `data-tones="true"`, the builder replaces `#FFCF50` and
`#F39A34` with each skin tone's fill and shadow. It also draws the swatches.

After editing the sheets, run `uv run scripts/make-emoji.py` from the
repository root and commit the artwork with both generated files. Only
maintainers rebuilding the font need uv and the script's pinned tools.
