# unicode-linebreak 0.1.5 — Canard patch

Copied from the [0.1.5 crate](https://crates.io/crates/unicode-linebreak/0.1.5)
by Axel Forsman. The original Apache 2.0 [license](../../licenses/unicode-linebreak.txt)
ships with Canard. The upstream crate archive has SHA-256
`3b09c83c3c29d37506a3e260c08c03743a6bb66a9cd432c6934ab501a190571f`.

The Unicode 15 tables classify U+1FAF9 and U+1FAFA as ideographs. That lets
cosmic-text break a word between either sideways thumb and its skin tone
before the font can shape the pair. Canard's change in `src/lib.rs` gives
just those two characters the `EmojiBase` property and adds a regression
test. The tables are unchanged. The manifest disables publishing.

Remove the Cargo patch when the upstream crate keeps these pairs together.
The UI coverage test in `ui/src/component/emoji.rs` checks all ten
combinations against the bundled font.
