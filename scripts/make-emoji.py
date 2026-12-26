#!/usr/bin/env -S uv run --script
# /// script
# requires-python = "==3.12.*"
# dependencies = [
#     "nanoemoji==0.16.0", "fonttools==4.69.1", "ufo2ft==3.11.0",
#     "picosvg==0.23.0", "skia-pathops==0.9.2",
#     "resvg-cli==0.44.0", "pillow==13.0.0",
# ]
# ///
"""Rebuild the Canard Emoji vector font, app font and coverage list."""

import os
import re
import subprocess
import sys
import tempfile
import xml.etree.ElementTree as ET
from concurrent.futures import ProcessPoolExecutor
from io import BytesIO
from pathlib import Path

from fontTools.subset import Subsetter
from fontTools.ttLib import TTFont, newTable
from fontTools.ttLib.tables._c_m_a_p import CmapSubtable
from fontTools.ttLib.tables.sbixGlyph import Glyph
from fontTools.ttLib.tables.sbixStrike import Strike
from nanoemoji import features, glyph, glyphmap
from PIL import Image
from picosvg.svg import SVG as Drawing

ASSETS = Path(__file__).resolve().parents[1] / "ui/assets/fonts/canard-emoji"
FONT = "CanardEmoji.ttf"
PPEM = 128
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
        groups = {part.attrib["id"]: part for part in parts}
        if len(groups) != len(parts):
            raise ValueError(f"Duplicate ID in {path}")

        # Include only the reusable parts that each drawing references.
        def dependencies(name, selected):
            if name in selected:
                return
            selected[name] = groups[name]
            for use in groups[name].iter(f"{{{SVG}}}use"):
                dependencies(use.attrib[f"{{{XLINK}}}href"].removeprefix("#"), selected)

        for name in groups:
            if not re.fullmatch(r"u[0-9a-f]{4,6}(?:_[0-9a-f]{4,6})*", name):
                continue
            points = tuple(int(s, 16) for s in name[1:].split("_"))
            selected = {}
            dependencies(name, selected)
            definitions = ET.Element(f"{{{SVG}}}defs")
            definitions.extend(selected.values())
            drawing = ET.tostring(definitions, encoding="unicode")
            drawing += f'<use xlink:href="#{name}"/>'
            yield points, drawing
            if sheet.get("data-tones") == "true":
                for tone, (fill, shadow) in TONES.items():
                    toned = drawing.replace("#FFCF50", fill).replace("#F39A34", shadow)
                    yield (*points, tone), toned

    for tone, (fill, _) in TONES.items():
        swatch = f'<rect x="10" y="10" width="28" height="28" rx="8" fill="{fill}"/>'
        yield (tone,), swatch


def filename(points):
    return "emoji_u" + "_".join(f"{cp:04x}" for cp in points) + ".svg"


def render(path, drawing):
    """Expand transforms and strokes once, then rasterize the same outlines."""
    svg = Drawing.fromstring(
        f'<svg xmlns="{SVG}" xmlns:xlink="{XLINK}" viewBox="0 0 48 48">'
        f"{drawing}</svg>"
    ).topicosvg()
    svg.clip_to_viewbox(inplace=True)
    path.write_text(svg.tostring(pretty_print=True), encoding="utf-8")
    return png(path)


def prepare(work):
    jobs = {}
    with ProcessPoolExecutor(max_workers=3) as workers:
        for points, drawing in drawings():
            name = filename(points)
            if points in jobs:
                raise ValueError(f"Duplicate drawing for {name}")
            if 0xFE0F in points:
                raise ValueError(f"Omit the variation selector in {name}")
            jobs[points] = workers.submit(render, work / name, drawing)
        return {points: job.result() for points, job in jobs.items()}


def compile_font(work, sequences):
    # Write a glyph map in filename order instead of passing thousands of paths
    # on the command line. Only the SVG font formats need nanoemoji's parts pass.
    with (work / "glyphmap.csv").open("w", encoding="utf-8") as mapping:
        for points in sorted(sequences, key=filename):
            row = glyphmap.GlyphMapping(
                Path(filename(points)), None, points, glyph.glyph_name(points)
            )
            print(row.csv_line(), file=mapping)
    (work / "features.fea").write_text(features.generate_fea(sequences), encoding="utf-8")
    subprocess.run(
        [
            sys.executable,
            "-m",
            "nanoemoji.write_font",
            "--glyphmap_file=glyphmap.csv",
            "--family=Canard Emoji",
            f"--output_file={FONT}",
            "--color_format=glyf_colr_0",
            "--upem=1024",
            "--width=1024",
            "--ascender=850",
            "--descender=-174",
        ],
        cwd=work,
        env={**os.environ, "SOURCE_DATE_EPOCH": "1798305743", "PYTHONHASHSEED": "0"},
        check=True,
    )


def png(path):
    """Keep resvg's straight RGBA pixels and recompress the PNG losslessly."""
    data = subprocess.check_output(
        ["resvg", "--skip-system-fonts", "-w", str(PPEM), path, "-c"]
    )
    output = BytesIO()
    with Image.open(BytesIO(data)) as image:
        if image.mode != "RGBA" or image.size != (PPEM, PPEM):
            raise ValueError(f"Expected a square RGBA strike for {path}")
        image.save(output, format="PNG", compress_level=9)
    return output.getvalue()


def app_font(font, images):
    """Replace COLR layers with one full-em bitmap per glyph for Swash."""
    # Recover the source sequence from the cmap and nanoemoji's ligatures.
    cmap = font.getBestCmap()
    points = {glyph: (cp,) for cp, glyph in cmap.items()}
    for lookup in font["GSUB"].table.LookupList.Lookup:
        for table in lookup.SubTable:
            for first, ligatures in table.ligatures.items():
                for ligature in ligatures:
                    parts = [first, *ligature.Component]
                    points[ligature.LigGlyph] = tuple(points[p][0] for p in parts)

    glyphs = font["COLR"].ColorLayers.keys()
    if {points[g] for g in glyphs} != images.keys():
        raise ValueError("Font mappings differ from the SVG sequences")
    baseline = round(font["hhea"].descent * PPEM / font["head"].unitsPerEm)
    strike = Strike(ppem=PPEM)
    for glyph in glyphs:
        strike.glyphs[glyph] = Glyph(
            glyphName=glyph,
            originOffsetY=baseline,
            graphicType="png ",
            imageData=images[points[glyph]],
        )

    # Drop outline glyphs used only by the color layers.
    del font["COLR"], font["CPAL"]
    subset = Subsetter()
    subset.populate(glyphs=glyphs, unicodes=[*cmap, 0xFE0F])
    subset.subset(font)
    font["sbix"] = newTable("sbix")
    font["sbix"].strikes[PPEM] = strike
    font.save(ASSETS / "CanardEmoji-App.ttf")


def main():
    with tempfile.TemporaryDirectory() as folder:
        work = Path(folder)
        images = prepare(work)
        sequences = sorted(images)
        compile_font(work, sequences)
        font = TTFont(work / FONT, recalcTimestamp=False)
        layers = font["COLR"].ColorLayers
        if len(layers) != len(sequences) or not all(layers.values()):
            raise ValueError("Expected one layered color glyph per sequence")

        # Map the emoji presentation selector to the same glyph as the base.
        cmap = font.getBestCmap()
        # Keycaps need this too, even though their digits have no drawing.
        bases = {s[0] for s in sequences if len(s) == 1 or s[-1] == 0x20E3}
        bases.difference_update(TONES)
        variants = CmapSubtable.newSubtable(14)
        variants.platformID, variants.platEncID, variants.language = 0, 5, 255
        variants.cmap = {}
        variants.uvsDict = {0xFE0F: [(cp, cmap[cp]) for cp in sorted(bases)]}
        font["cmap"].tables.append(variants)
        font.save(ASSETS / FONT)
        app_font(font, images)

        coverage = "".join("".join(map(chr, s)) + "\n" for s in sequences)
        (ASSETS / "coverage.txt").write_text(coverage, encoding="utf-8", newline="\n")


if __name__ == "__main__":
    main()
