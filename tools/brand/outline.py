"""Outlines text to one SVG path each, for the wordmark and the tagline in `outlines.json`.

The wordmark is "estia" in Sora SemiBold: the mark stands in for the H. The tagline is Geist Regular.
Run once when the words or the fonts change; the build reads the JSON, so it needs neither Python nor the fonts.
Needs fontTools (`pip install fonttools`). From the repository root:

    python3 tools/brand/outline.py > tools/brand/outlines.json
"""

import json
import sys
from pathlib import Path

from fontTools.pens.boundsPen import BoundsPen
from fontTools.pens.svgPathPen import SVGPathPen
from fontTools.pens.transformPen import TransformPen
from fontTools.ttLib import TTFont
from fontTools.varLib import instancer

ROOT = Path(__file__).resolve().parents[2]
SORA = Path(__file__).resolve().parent / "fonts" / "sora.ttf"
GEIST = ROOT / "crates" / "client-gpui" / "assets" / "fonts" / "geist-regular.ttf"
# The em size the paths are drawn at. Lockups scale them down.
EM = 100.0
# Each line: its key, its font file, the weight of a variable font, its words and its tracking in ems.
LINES = [
    ("wordmark", SORA, 600, "estia", -0.02),
    ("tagline", GEIST, None, "Control plane for on-premises infrastructure", -0.01),
]


def load(path: Path, weight: int | None) -> TTFont:
    """The font, pinned to `weight` when it is variable."""
    font = TTFont(path)
    if weight is not None and "fvar" in font:
        axes = {axis.axisTag: axis.defaultValue for axis in font["fvar"].axes}
        axes["wght"] = weight
        font = instancer.instantiateVariableFont(font, axes)
    return font


def outline(path: Path, weight: int | None, text: str, tracking: float) -> dict:
    """The text as one path, baseline at y = 0 and the first glyph's ink at x = 0, with the measures a layout needs."""
    font = load(path, weight)
    glyphs = font.getGlyphSet()
    cmap = font.getBestCmap()
    scale = EM / font["head"].unitsPerEm
    pen = SVGPathPen(glyphs, ntos=lambda value: f"{round(value, 2):g}")
    bounds = BoundsPen(glyphs)
    first = cmap[ord(text[0])]
    x = -font["hmtx"][first][1] * scale
    for index, char in enumerate(text):
        name = cmap[ord(char)]
        transform = (scale, 0, 0, -scale, x, 0)
        glyphs[name].draw(TransformPen(pen, transform))
        glyphs[name].draw(TransformPen(bounds, transform))
        x += font["hmtx"][name][0] * scale + (tracking * EM if index < len(text) - 1 else 0)
    _, top, right, _ = bounds.bounds
    return {
        "text": text,
        "d": pen.getCommands(),
        "width": round(right, 2),
        "capHeight": round(font["OS/2"].sCapHeight * scale, 2),
        # The highest ink, as a negative y: the dot of the i rises past the capitals in some faces.
        "top": round(top, 2),
    }


if __name__ == "__main__":
    sys.stdout.write(json.dumps({"em": EM, **{key: outline(path, weight, text, tracking) for key, path, weight, text, tracking in LINES}}, indent=2) + "\n")
