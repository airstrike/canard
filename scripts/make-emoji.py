#!/usr/bin/env -S uv run --script
# /// script
# requires-python = "==3.12.*"
# dependencies = [
#     "nanoemoji==0.16.0", "fonttools==4.69.1", "ufo2ft==3.11.0",
#     "picosvg==0.23.0", "skia-pathops==0.9.2",
# ]
# ///
"""Rebuild Canard Emoji and its sorted list of supported Unicode sequences."""

import os
import re
import subprocess
import tempfile
import xml.etree.ElementTree as ET
from pathlib import Path

from fontTools.ttLib import TTFont
from fontTools.ttLib.tables._c_m_a_p import CmapSubtable

ASSETS = Path(__file__).resolve().parents[1] / "ui/assets/fonts/canard-emoji"
FONT = "CanardEmoji.ttf"
SVG = "http://www.w3.org/2000/svg"
XLINK = "http://www.w3.org/1999/xlink"
TONES = {
    0x1F3FB: ("#FFDFC3", "#DFA078"),
    0x1F3FC: ("#F2BD91", "#CA8154"),
    0x1F3FD: ("#D99462", "#A85E39"),
    0x1F3FE: ("#A96545", "#743E2D"),
    0x1F3FF: ("#734532", "#482C25"),
}


def drawings():
    """Export one 48-unit drawing per Unicode ID. Keep shared parts in scope."""
    ET.register_namespace("", SVG)
    ET.register_namespace("xlink", XLINK)
    for path in sorted((ASSETS / "artwork").glob("*.svg")):
        sheet = ET.parse(path).getroot()
        parts = sheet.find(f"{{{SVG}}}defs")
        if parts is None:
            raise ValueError(f"Missing <defs> in {path}")
        definitions = ET.tostring(parts, encoding="unicode")
        for part in parts:
            name = part.get("id", "")
            if not re.fullmatch(r"u[0-9a-f]{4,6}(?:_[0-9a-f]{4,6})*", name):
                continue
            points = tuple(int(s, 16) for s in name[1:].split("_"))
            drawing = f'{definitions}<use xlink:href="#{name}"/>'
            yield points, drawing
            if sheet.get("data-tones") == "true":
                for tone, (fill, shadow) in TONES.items():
                    toned = drawing.replace("#FFCF50", fill).replace("#F39A34", shadow)
                    yield (*points, tone), toned

    for tone, (fill, _) in TONES.items():
        swatch = f'<rect x="10" y="10" width="28" height="28" rx="8" fill="{fill}"/>'
        yield (tone,), swatch


def compile_font(work):
    sequences = set()
    for points, drawing in drawings():
        name = "_".join(f"{cp:04x}" for cp in points)
        if points in sequences:
            raise ValueError(f"Duplicate drawing for u{name}")
        if 0xFE0F in points:
            raise ValueError(f"Omit the variation selector in u{name}")
        sequences.add(points)
        (work / f"emoji_u{name}.svg").write_text(
            f'<svg xmlns="{SVG}" xmlns:xlink="{XLINK}" viewBox="0 0 48 48">'
            f"{drawing}</svg>",
            encoding="utf-8",
        )

    # Keep the original font's creation time and a stable glyph order.
    subprocess.run(
        [
            "nanoemoji",
            "--family=Canard Emoji",
            f"--output_file={FONT}",
            "--color_format=glyf_colr_0",
            "--upem=1024",
            "--width=1024",
            "--ascender=850",
            "--descender=-174",
            *sorted(path.name for path in work.glob("*.svg")),
        ],
        cwd=work,
        env={**os.environ, "SOURCE_DATE_EPOCH": "1798305743", "PYTHONHASHSEED": "0"},
        check=True,
    )
    return sorted(sequences)


def main():
    with tempfile.TemporaryDirectory() as folder:
        work = Path(folder)
        sequences = compile_font(work)
        font = TTFont(work / "build" / FONT, recalcTimestamp=False)
        layers = font["COLR"].ColorLayers
        if len(layers) != len(sequences) or not all(layers.values()):
            raise ValueError("Expected one layered color glyph per sequence")

        # Map the emoji presentation selector to the same glyph as the base.
        cmap = font.getBestCmap()
        bases = [s[0] for s in sequences if len(s) == 1 and s[0] not in TONES]
        variants = CmapSubtable.newSubtable(14)
        variants.platformID, variants.platEncID, variants.language = 0, 5, 255
        variants.cmap = {}
        variants.uvsDict = {0xFE0F: [(cp, cmap[cp]) for cp in bases]}
        font["cmap"].tables.append(variants)
        font.save(ASSETS / FONT)

        coverage = "".join("".join(map(chr, s)) + "\n" for s in sequences)
        (ASSETS / "coverage.txt").write_text(coverage, encoding="utf-8", newline="\n")


if __name__ == "__main__":
    main()
