# Canard Emoji

Canard draws all 3,963 fully qualified emoji and nine components in Unicode
Emoji 18.0. The UI tests compare the sorted coverage list against the pinned
[Unicode inventory](../../../tests/data/emoji-test.txt) and shape every
spelling, including keycaps, regional flags and subdivision tag sequences.

The same SVG drawings produce two fonts with identical Unicode mappings,
ligatures and advances. `CanardEmoji.ttf` is the vector font (COLR v0/CPAL).
The app embeds only `CanardEmoji-App.ttf`. It uses one 128 px sbix strike
with straight-alpha PNGs so Swash preserves the full drawing and blends
its edges correctly. Both fonts accept U+FE0F on base characters.

Cargo uses the checked-in app font and `coverage.txt` directly. Coverage
lists whole sequences in code point order, one per line, without U+FE0F.

Most drawings live in the SVG sheets in `artwork/`. Each exported group
in `<defs>` uses a 48 × 48 grid and a lowercase Unicode ID such as `u1f986`
or `u2764_200d_1f525`. Other IDs name reusable parts and preview layouts.
On sheets marked `data-tones="true"`, the builder replaces `#FFCF50` and
`#F39A34` with each skin tone's fill and shadow. It also draws the swatches.

The Python modules in `scripts/people/` draw people and hair on the same
grid. Edit a pose there to update its variants. `variants.py` assembles their
Unicode sequences. In two-person designs the first skin tone belongs to
the person on the left. The right-facing variants mirror the finished pose.

After editing either source, run `uv run scripts/make-emoji.py` from the
repository root and commit the artwork with both fonts and the coverage
list. Only maintainers rebuilding the fonts need uv and the pinned tools.

The builder uses picosvg 0.23.0 to expand each drawing and its referenced
parts, then passes a glyph map and ligature rules to nanoemoji 0.16.0's
`write_font` module. These APIs are version-specific. When updating the pins,
rebuild twice and check the glyphs and coverage against the previous build.
