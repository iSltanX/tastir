"""measure-text and ink-prediction: HarfBuzz shaping plus analytic outline bounds.

Ported from research/decisive/d1-kernel-parity/ref_python.py (D1) and
research/decisive/d2-arabic-ink-in-browser/analyze.py (D2). Units: font units, y up, pen origin at
the baseline start, for everything except `predict_ink`, which returns CSS px with y down.
"""
from pathlib import Path

import uharfbuzz as hb
from fontTools.pens.boundsPen import BoundsPen, ControlBoundsPen
from fontTools.pens.transformPen import TransformPen
from fontTools.ttLib import TTFont


class Font:
    def __init__(self, path):
        path = Path(path)
        self.tt = TTFont(path)
        self.glyph_set = self.tt.getGlyphSet()
        self.order = self.tt.getGlyphOrder()
        self.hb = hb.Font(hb.Face(path.read_bytes()))
        self.units_per_em = self.tt["head"].unitsPerEm

    def glyph_bounds(self, gid, dx, dy):
        """(tight, control) bounds of one glyph moved by (dx, dy); None for a glyph without outline."""
        tight, control = BoundsPen(self.glyph_set), ControlBoundsPen(self.glyph_set)
        glyph = self.glyph_set[self.order[gid]]
        glyph.draw(TransformPen(tight, (1, 0, 0, 1, dx, dy)))
        glyph.draw(TransformPen(control, (1, 0, 0, 1, dx, dy)))
        return tight.bounds, control.bounds

    def shape(self, text):
        """Glyphs in visual order: [glyph_id, cluster, x_advance, y_advance, x_offset, y_offset].

        `Buffer.add_str` makes HarfBuzz count clusters in code points (checked with an astral
        character: U+1F600 between two letters gives clusters 0, 1, 2), the unit the scene uses.
        """
        buf = hb.Buffer()
        buf.add_str(text)
        buf.guess_segment_properties()
        hb.shape(self.hb, buf)
        return [
            [i.codepoint, i.cluster, p.x_advance, p.y_advance, p.x_offset, p.y_offset]
            for i, p in zip(buf.glyph_infos, buf.glyph_positions)
        ]

    def measure(self, text):
        glyphs = self.shape(text)
        x, tight, control = 0, None, None
        for gid, _cluster, x_advance, _y_advance, x_offset, y_offset in glyphs:
            t, c = self.glyph_bounds(gid, x + x_offset, y_offset)
            tight, control = _union(tight, t), _union(control, c)
            x += x_advance
        return {
            "glyphs": glyphs,
            "advance": x,
            "ink": list(tight) if tight else None,
            "control": list(control) if control else None,
        }


def _union(a, b):
    if a is None:
        return b
    if b is None:
        return a
    return (min(a[0], b[0]), min(a[1], b[1]), max(a[2], b[2]), max(a[3], b[3]))


_FONTS = {}


def load_font(path):
    """Fonts are cached by path; the path is relative to the working directory (the repository root)."""
    if path not in _FONTS:
        _FONTS[path] = Font(path)
    return _FONTS[path]


def measure_text(inp):
    return load_font(inp["font"]).measure(inp["text"])


def predict_ink(inp):
    """Ink rectangle in CSS px (y down) of `text` whose pen origin sits on the baseline at `origin`.

    pred = [ox + xmin*s, oy - ymax*s, ox + xmax*s, oy - ymin*s] with s = font_size / units_per_em
    (D2 analyze.py, with `run[0]` as ox and the DOM baseline as oy).
    """
    ink = load_font(inp["font"]).measure(inp["text"])["ink"]
    if ink is None:
        return {"ink": None}
    s = inp["font_size"] / inp["units_per_em"]
    ox, oy = inp["origin"]["x"], inp["origin"]["y"]
    xmin, ymin, xmax, ymax = ink
    return {"ink": [ox + xmin * s, oy - ymax * s, ox + xmax * s, oy - ymin * s]}
