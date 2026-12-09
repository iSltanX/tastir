"""Text kinds: HarfBuzz shaping plus analytic outline bounds.

Ported from research/decisive/d1-kernel-parity/ref_python.py (D1) and
research/decisive/d2-arabic-ink-in-browser/analyze.py (D2), then extended for P1.1 (variable fonts,
single glyphs, marks apart from bases, ink statistics of a corpus). It never calls the Rust code.
Units: font units, y up, pen origin at the baseline start, for everything except `predict_ink`, which
returns CSS px with y down.

Variation locations are in user space (the `fvar` values, as CSS `font-variation-settings` gives
them). HarfBuzz normalises them (with `avar`) to 2.14 fixed-point coordinates, as the OpenType
specification requires; fontTools' own `normalizeLocation` does not round to 2.14, so the outlines
are drawn at HarfBuzz's normalised coordinates (`getGlyphSet(..., normalized=True)`). Shaping and
outlines then use one location, the specified one.
"""
from pathlib import Path

import uharfbuzz as hb
from fontTools.pens.boundsPen import BoundsPen, ControlBoundsPen
from fontTools.pens.transformPen import TransformPen
from fontTools.ttLib import TTFont

MARK_CLASS = 3  # GDEF glyph class of a mark


class Font:
    def __init__(self, path, variations=None):
        path = Path(path)
        self.tt = TTFont(path)
        self.order = self.tt.getGlyphOrder()
        self.face = hb.Face(path.read_bytes())
        self.hb = hb.Font(self.face)
        self.units_per_em = self.tt["head"].unitsPerEm
        self.variations = dict(variations or {})
        if self.variations:
            axes = [a.axisTag for a in self.tt["fvar"].axes]
            unknown = sorted(set(self.variations) - set(axes))
            if unknown:
                raise ValueError(f"the font has no variation axis {unknown}")
            self.hb.set_variations(self.variations)
            normalized = dict(zip(axes, self.hb.get_var_coords_normalized()))
            self.glyph_set = self.tt.getGlyphSet(location=normalized, normalized=True)
        else:
            self.glyph_set = self.tt.getGlyphSet()

    def glyph_bounds(self, gid, dx=0, dy=0):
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

    def placed(self, text):
        """(glyph row, tight, control) for every glyph of the shaped text, at its pen position."""
        x, out = 0, []
        for row in self.shape(text):
            gid, _cluster, x_advance, _y_advance, x_offset, y_offset = row
            t, c = self.glyph_bounds(gid, x + x_offset, y_offset)
            out.append((row, t, c))
            x += x_advance
        return out

    def measure(self, text):
        glyphs, tight, control, x = [], None, None, 0
        for row, t, c in self.placed(text):
            glyphs.append(row)
            tight, control = _union(tight, t), _union(control, c)
            x += row[2]
        return {
            "glyphs": glyphs,
            "advance": x,
            "ink": list(tight) if tight else None,
            "control": list(control) if control else None,
        }

    def is_mark(self, gid):
        return self.face.get_layout_glyph_class(gid) == MARK_CLASS

    def ink_top_of(self, char):
        """Ink top of the cmap glyph of `char`, unshaped; None when unmapped or without outline."""
        name = self.tt.getBestCmap().get(ord(char))
        if name is None:
            return None
        t, _ = self.glyph_bounds(self.order.index(name))
        return t[3] if t else None

    def arabic_body(self):
        """arabic-body/v1: ink band of the glyphs in cluster 1 when shaping U+0640 U+0633 U+0640."""
        if 0x0633 not in self.tt.getBestCmap():
            return None
        band = None
        for row, t, _c in self.placed("ـسـ"):
            if row[1] == 1:
                band = _union(band, t)
        return [band[1], band[3]] if band else None


def _union(a, b):
    if a is None:
        return b
    if b is None:
        return a
    return (min(a[0], b[0]), min(a[1], b[1]), max(a[2], b[2]), max(a[3], b[3]))


_FONTS = {}


def load_font(path, variations=None):
    """Fonts are cached by path and location; the path is relative to the working directory (the
    repository root)."""
    key = (path, tuple(sorted((variations or {}).items())))
    if key not in _FONTS:
        _FONTS[key] = Font(path, variations)
    return _FONTS[key]


def _font(inp):
    return load_font(inp["font"], inp.get("variations"))


def measure_text(inp):
    return _font(inp).measure(inp["text"])


def predict_ink(inp):
    """Ink rectangle in CSS px (y down) of `text` whose pen origin sits on the baseline at `origin`.

    pred = [ox + xmin*s, oy - ymax*s, ox + xmax*s, oy - ymin*s] with s = font_size / units_per_em
    (D2 analyze.py, with `run[0]` as ox and the DOM baseline as oy).
    """
    ink = _font(inp).measure(inp["text"])["ink"]
    if ink is None:
        return {"ink": None}
    s = inp["font_size"] / inp["units_per_em"]
    ox, oy = inp["origin"]["x"], inp["origin"]["y"]
    xmin, ymin, xmax, ymax = ink
    return {"ink": [ox + xmin * s, oy - ymax * s, ox + xmax * s, oy - ymin * s]}


def glyph_bounds(inp):
    """Ink and control box of one glyph at its own origin."""
    t, c = _font(inp).glyph_bounds(inp["glyph_id"])
    return {"ink": list(t) if t else None, "control": list(c) if c else None}


def mark_split(inp):
    """Ink of base glyphs and of marks (GDEF class 3), the text shaped as one buffer."""
    font = _font(inp)
    if not font.face.has_layout_glyph_classes:
        raise ValueError("the font has no GDEF glyph classes: marks cannot be told apart")
    base, marks = None, None
    for row, t, _c in font.placed(inp["text"]):
        if font.is_mark(row[0]):
            marks = _union(marks, t)
        else:
            base = _union(base, t)
    return {"base_ink": list(base) if base else None, "marks_ink": list(marks) if marks else None}


def script_ink(inp):
    """Ink statistics of a corpus (corpus-ink/v1) and the measured metrics (x-height/v1,
    cap-height/v1, arabic-body/v1). Each text is shaped as one buffer: the corpora are single-script
    texts, where that equals the core's itemised shaping."""
    font = _font(inp)
    top, bottom = None, None
    for text in inp["texts"]:
        for _row, t, _c in font.placed(text):
            if t:
                top = t[3] if top is None else max(top, t[3])
                bottom = t[1] if bottom is None else min(bottom, t[1])
    return {
        "ink_ascent": top,
        "ink_descent": bottom,
        "arabic_body": font.arabic_body(),
        "x_height": font.ink_top_of("x"),
        "cap_height": font.ink_top_of("H"),
    }
