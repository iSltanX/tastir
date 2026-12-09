"""Generate the conformance suite (cases, documents, fonts) from the read-only research archive.

Deterministic and re-runnable: the same archive gives byte-identical output, with no absolute
paths and no timestamps. It needs the oracle's dependencies plus numpy and pillow (the D2 raster
measurement), so run it with the research environment:

    research/.venv/bin/python conformance/generate.py           # rewrite cases/, documents/, fonts/
    research/.venv/bin/python conformance/generate.py --check   # generate to a temp dir and diff

The expected values of `measure-text` come from the oracle and are cross-checked against D1's Rust
output (the generator fails on any difference). The expected values of `ink-prediction` are measured
on the Chromium raster. The expected statuses of `check` come from the research labels, never from
the oracle.
The expected values of `outline-moments` come from the oracle and are checked against exact rational
arithmetic (and, for the hand-made paths, against closed forms worked out on paper); that kind reads only
the fonts under conformance/fonts, not the research archive.
"""
import argparse
import hashlib
import json
import shutil
import sys
import tempfile
from fractions import Fraction
from math import hypot, pi
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "oracle"))

import numpy as np  # noqa: E402
from PIL import Image  # noqa: E402

from fontTools.pens.basePen import BasePen  # noqa: E402
from fontTools.pens.recordingPen import DecomposingRecordingPen  # noqa: E402
from fontTools.pens.transformPen import TransformPen  # noqa: E402

from lutea_oracle.moments import DEGENERATE_AREA, outline_moments  # noqa: E402
from lutea_oracle.text import load_font, measure_text  # noqa: E402

VG = ROOT / "research/archive/visual-geometry"
D1 = ROOT / "research/decisive/d1-kernel-parity"
D2 = ROOT / "research/decisive/d2-arabic-ink-in-browser"
FONT_SRC = VG / "type/fonts"
FONT_FILES = ["IBMPlexSansArabic-Regular.otf", "NotoSansArabic.ttf", "IBMPlexSans-Regular.otf"]
FONT_LICENSES = {
    "IBMPlexSansArabic-Regular.otf": "Plex-OFL.txt",
    "IBMPlexSans-Regular.otf": "Plex-OFL.txt",
    "NotoSansArabic.ttf": "Noto-OFL.txt",
}
GENERATED = ("cases", "documents", "fonts")


def rel(path):
    return path.relative_to(ROOT).as_posix()


def dump(obj):
    return json.dumps(obj, indent=2, ensure_ascii=False) + "\n"


def dump_compact(obj, indent=0):
    """JSON with indent=2, except that arrays of scalars (and arrays of such arrays) take one line each."""
    pad = "  " * indent
    scalar = lambda v: not isinstance(v, (dict, list))  # noqa: E731
    if isinstance(obj, dict):
        if not obj:
            return "{}"
        rows = [f"{pad}  {json.dumps(k, ensure_ascii=False)}: {dump_compact(v, indent + 1)}" for k, v in obj.items()]
        return "{\n" + ",\n".join(rows) + f"\n{pad}}}"
    if isinstance(obj, list):
        if all(scalar(v) for v in obj):
            return json.dumps(obj, ensure_ascii=False)
        rows = [f"{pad}  " + (json.dumps(v, ensure_ascii=False) if isinstance(v, list) and all(scalar(x) for x in v)
                              else dump_compact(v, indent + 1)) for v in obj]
        return "[\n" + ",\n".join(rows) + f"\n{pad}]"
    return json.dumps(obj, ensure_ascii=False)


class Writer:
    def __init__(self, out):
        self.out = out
        for d in GENERATED:
            shutil.rmtree(out / d, ignore_errors=True)

    def json(self, relpath, obj):
        self.bytes(relpath, dump(obj).encode("utf-8"))

    def compact(self, relpath, obj):
        """Like `json`, but every array of numbers (a path segment, a point) stays on one line."""
        self.bytes(relpath, (dump_compact(obj) + "\n").encode("utf-8"))

    def bytes(self, relpath, data):
        path = self.out / relpath
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_bytes(data)


# ---------------------------------------------------------------- scripts

def scripts_of(text):
    """ISO 15924 scripts of a text by Unicode block: Arabic blocks -> Arab, Latin letters and ASCII
    digits -> Latn. Punctuation and spaces count for neither; Arabic-Indic digits are Arab."""
    found = set()
    for ch in text:
        cp = ord(ch)
        if 0x0600 <= cp <= 0x06FF or 0x0750 <= cp <= 0x077F or 0x08A0 <= cp <= 0x08FF \
                or 0xFB50 <= cp <= 0xFDFF or 0xFE70 <= cp <= 0xFEFF:
            found.add("Arab")
        elif ch.isascii() and ch.isalnum() or 0x00C0 <= cp <= 0x024F:
            found.add("Latn")
    return sorted(found)


# ---------------------------------------------------------------- fonts

def gen_fonts(w):
    rows = []
    for name in FONT_FILES:
        data = (FONT_SRC / name).read_bytes()
        w.bytes(f"fonts/{name}", data)
        rows.append((name, hashlib.sha256(data).hexdigest(), FONT_LICENSES[name]))
    for lic in sorted(set(FONT_LICENSES.values())):
        w.bytes(f"fonts/{lic}", (FONT_SRC / lic).read_bytes())
    lines = [
        "# خطوط حزمة المطابقة",
        "",
        "نسخ حرفية من `research/archive/visual-geometry/type/fonts/` (المصدر للقراءة فقط). كل الخطوط مرخَّصة "
        "بترخيص SIL Open Font License 1.1، ونصوص الترخيص بجوارها. تحقق منها بـ`shasum -a 256 *.otf *.ttf`.",
        "",
        "| الملف | SHA-256 | الترخيص | نص الترخيص |",
        "|---|---|---|---|",
    ]
    for name, digest, lic in rows:
        lines.append(f"| `{name}` | `{digest}` | SIL OFL 1.1 | `{lic}` |")
    lines.append("")
    w.bytes("fonts/README.md", "\n".join(lines).encode("utf-8"))


# ---------------------------------------------------------------- measure-text (D1)

TOL_MEASURE = {
    "value": 1e-6, "unit": "font-unit",
    "reason": "D1 measured a maximum difference of 4.5e-13 font units between Rust and HarfBuzz+fontTools; "
    "1e-6 leaves room for float noise and none for a real geometry difference",
}


def utf8_to_codepoint(text):
    """harfrust reports clusters as UTF-8 byte offsets; the scene and the oracle count code points."""
    m, off = {}, 0
    for i, ch in enumerate(text):
        m[off] = i
        off += len(ch.encode("utf-8"))
    return m


def maxdiff(a, b):
    if a is None or b is None:
        return 0.0 if a is None and b is None else float("inf")
    return max(abs(x - y) for x, y in zip(a, b))


def gen_measure_text(w):
    corpus = json.loads((D1 / "corpus.json").read_text(encoding="utf-8"))
    native = {c["id"]: c for c in json.loads((D1 / "results/native.json").read_text(encoding="utf-8"))["cases"]}
    problems, worst, n = [], 0.0, 0
    for c in corpus["cases"]:
        out = measure_text({"font": str(FONT_SRC / c["font"]), "text": c["text"]})
        rust = native[c["id"]]
        m = utf8_to_codepoint(c["text"])
        rust_glyphs = [[g[0], m[g[1]], *g[2:]] for g in rust["glyphs"]]
        d_ink, d_ctl = maxdiff(out["ink"], rust["tight"]), maxdiff(out["control"], rust["control"])
        worst = max(worst, d_ink, d_ctl)
        if rust_glyphs != out["glyphs"] or rust["advance"] != out["advance"] or max(d_ink, d_ctl) > 1e-6:
            problems.append((c["id"], c["text"], c["font"]))
        case_id = f"mt-{c['id']}"
        w.json(f"cases/measure-text/{case_id}.json", {
            "id": case_id,
            "kind": "measure-text",
            "scripts": scripts_of(c["text"]),
            "source": f"research/decisive/d1-kernel-parity/corpus.json#{c['id']}",
            "input": {"font": f"conformance/fonts/{c['font']}", "text": c["text"]},
            "expected": out,
            "tolerance": {"ink": TOL_MEASURE, "control": TOL_MEASURE},
            "annotations": {"cross_checked_against": "research/decisive/d1-kernel-parity/results/native.json (harfrust 0.16.2 + skrifa)"},
        })
        n += 1
    if problems:
        sys.exit(f"D1 cross-check FAILED for {len(problems)} cases, first: {problems[:5]}")
    print(f"measure-text: {n} cases; oracle vs D1 Rust: glyphs and advance identical, worst ink/control difference {worst:.3g} font units")


# ---------------------------------------------------------------- ink-prediction (D2)

TOL_INK = {
    "value": 0.75, "unit": "css-px",
    "reason": "D2 observed a maximum edge error of 0.62 px and a 95th percentile of 0.55 px between the analytic "
    "prediction and the Chromium raster (macOS, Chromium 159, device pixel ratio 4, threshold luminance 128)",
}
THRESH = 128  # luminance < 128, as in D2 analyze.py


def measured_ink(img, box, dpr):
    """Ink edges in CSS px measured on the raster (D2 analyze.py): pixel i covers [i, i+1)."""
    l, t, r, b = box
    pad = 4
    x0, y0 = int(np.floor((l - pad) * dpr)), int(np.floor((t - pad) * dpr))
    x1, y1 = int(np.ceil((r + pad) * dpr)), int(np.ceil((b + pad) * dpr))
    ys, xs = np.nonzero(img[y0:y1, x0:x1] < THRESH)
    return [(x0 + xs.min()) / dpr, (y0 + ys.min()) / dpr, (x0 + xs.max() + 1) / dpr, (y0 + ys.max() + 1) / dpr]


def gen_ink_prediction(w):
    probe = json.loads((D2 / "results/probe.json").read_text(encoding="utf-8"))
    dpr = probe["dpr"]
    img = np.asarray(Image.open(D2 / "results/page@4x.png").convert("L"))
    files = {"plex_ar": FONT_FILES[0], "noto_ar": FONT_FILES[1], "plex_la": FONT_FILES[2]}
    for btn in probe["buttons"]:
        key, size, _ = btn["id"].rsplit("-", 2)
        font_path = f"conformance/fonts/{files[key]}"
        case_id = f"ip-{btn['id']}"
        w.json(f"cases/ink-prediction/{case_id}.json", {
            "id": case_id,
            "kind": "ink-prediction",
            "scripts": scripts_of(btn["text"]),
            "source": f"research/decisive/d2-arabic-ink-in-browser/results/probe.json#{btn['id']} + page@4x.png",
            "input": {
                "font": font_path,
                "text": btn["text"],
                "font_size": int(size),
                "units_per_em": load_font(str(FONT_SRC / files[key])).units_per_em,
                "origin": {"x": btn["run"][0], "y": btn["baseline"]},
            },
            "expected": {"ink": measured_ink(img, btn["box"], dpr)},
            "tolerance": {"ink": TOL_INK},
            "annotations": {
                "button_box": btn["box"],
                "chromium": probe["chromium"],
                "device_pixel_ratio": dpr,
                "ink_threshold_luminance": THRESH,
            },
        })
    print(f"ink-prediction: {len(probe['buttons'])} cases")


# ---------------------------------------------------------------- outline-moments (P1.3)

MOMENTS_FIELDS = {
    "area": ("em2", "the signed area"),
    "centroid": ("em", "the centre of mass"),
    "covariance": ("em2", "the second central moments divided by the area"),
}
EXACT_TOLERANCE = 1e-12  # the generator's own check of the oracle against exact rational arithmetic


def tol_moments(field):
    unit, what = MOMENTS_FIELDS[field]
    return {
        "value": 1e-9, "unit": unit,
        "reason": f"{what}, in em. The generator checks the oracle (fontTools MomentsPen, sympy closed forms) against "
        f"exact rational arithmetic on every case and requires a difference below {EXACT_TOLERANCE:g}; the Rust core "
        "integrates the same Green's-theorem integrals by a different derivation. Both are exact up to double "
        "rounding, so 1e-9 leaves three orders of magnitude of margin and still means 3e-8 px at 32 px.",
    }


class SegmentPen(BasePen):
    """Explicit segments: BasePen decomposes TrueType's implied on-curve points into plain quadratics."""

    def __init__(self):
        super().__init__(None)
        self.path = []

    @staticmethod
    def _n(v):
        v = float(v)
        return int(v) if v.is_integer() else v

    def _moveTo(self, p):
        self.path.append(["M", self._n(p[0]), self._n(p[1])])

    def _lineTo(self, p):
        self.path.append(["L", self._n(p[0]), self._n(p[1])])

    def _qCurveToOne(self, p1, p2):
        self.path.append(["Q", *(self._n(v) for v in (*p1, *p2))])

    def _curveToOne(self, p1, p2, p3):
        self.path.append(["C", *(self._n(v) for v in (*p1, *p2, *p3))])

    def _closePath(self):
        self.path.append(["Z"])

    def _endPath(self):
        pass  # an open contour: closed implicitly by the consumer, as a fill does


def shaped_path(font, text):
    """The outlines of `text` shaped by HarfBuzz, each glyph moved to its pen position (advance plus
    offset), as explicit segments in font units, y up. Also returns the glyph ids."""
    rec, x, gids = DecomposingRecordingPen(font.glyph_set), 0, []  # composite glyphs are flattened to outlines
    for gid, _cluster, x_advance, _y_advance, x_offset, y_offset in font.shape(text):
        assert gid != 0, f".notdef for {text!r}: the font does not cover it"
        font.glyph_set[font.order[gid]].draw(TransformPen(rec, (1, 0, 0, 1, x + x_offset, y_offset)))
        x += x_advance
        gids.append(gid)
    pen = SegmentPen()
    rec.replay(pen)
    return pen.path, gids


def exact_moments(path, upem):
    """The same output as the oracle, in exact rational arithmetic (Python Fractions): a third
    implementation, used only to check the oracle while generating."""
    F = Fraction

    def mul(a, b):
        out = [F(0)] * (len(a) + len(b) - 1)
        for i, x in enumerate(a):
            for j, y in enumerate(b):
                out[i + j] += x * y
        return out

    def power(ctrl):  # Bernstein control values -> power basis, degree <= 3
        p = [F(c) for c in ctrl]
        if len(p) == 2:
            return [p[0], p[1] - p[0]]
        if len(p) == 3:
            return [p[0], 2 * (p[1] - p[0]), p[0] - 2 * p[1] + p[2]]
        return [p[0], 3 * (p[1] - p[0]), 3 * (p[0] - 2 * p[1] + p[2]), -p[0] + 3 * p[1] - 3 * p[2] + p[3]]

    def deriv(a):
        return [k * c for k, c in enumerate(a)][1:] or [F(0)]

    def integral(a):
        return sum(c / (k + 1) for k, c in enumerate(a))

    acc = dict(a=F(0), mx=F(0), my=F(0), sxx=F(0), syy=F(0), sxy=F(0))

    def add(xs, ys):
        x, y = power(xs), power(ys)
        dx, dy = deriv(x), deriv(y)
        x2, y2 = mul(x, x), mul(y, y)
        acc["a"] += integral(mul(x, dy))
        acc["mx"] += integral(mul(x2, dy)) / 2
        acc["my"] -= integral(mul(y2, dx)) / 2
        acc["sxx"] += integral(mul(mul(x2, x), dy)) / 3
        acc["syy"] -= integral(mul(mul(y2, y), dx)) / 3
        acc["sxy"] += integral(mul(mul(x2, y), dy)) / 2

    start = cur = None

    def close():
        if cur is not None and cur != start:
            add([cur[0], start[0]], [cur[1], start[1]])

    for seg in path:
        tag, n = seg[0], seg[1:]
        if tag == "M":
            close()
            start = cur = (F(n[0]), F(n[1]))
        elif tag == "Z":
            close()
            cur = None
        else:
            pts = [cur] + [(F(n[i]), F(n[i + 1])) for i in range(0, len(n), 2)]
            add([p[0] for p in pts], [p[1] for p in pts])
            cur = pts[-1]
    close()
    pts = [(seg[i], seg[i + 1]) for seg in path if seg[0] != "Z" for i in range(1, len(seg), 2)]
    diagonal = hypot(max(p[0] for p in pts) - min(p[0] for p in pts), max(p[1] for p in pts) - min(p[1] for p in pts))
    a = acc["a"]
    em2 = F(upem) ** 2
    if not abs(float(a)) > DEGENERATE_AREA * diagonal * diagonal:
        return {"area": float(a / em2), "centroid": None, "covariance": None}
    mx, my = acc["mx"] / a, acc["my"] / a
    return {
        "area": float(a / em2),
        "centroid": [float(mx / upem), float(my / upem)],
        "covariance": [float((acc["sxx"] / a - mx * mx) / em2), float((acc["syy"] / a - my * my) / em2),
                       float((acc["sxy"] / a - mx * my) / em2)],
    }


def moments_difference(a, b):
    """Largest absolute difference between two outline-moments outputs (inf when one is null and not the other)."""
    worst = abs(a["area"] - b["area"])
    for k in ("centroid", "covariance"):
        if (a[k] is None) != (b[k] is None):
            return float("inf")
        if a[k] is not None:
            worst = max(worst, *(abs(x - y) for x, y in zip(a[k], b[k])))
    return worst


# Hand-made paths with values known on paper (font units, a 1000-unit em). `closed` gives the value
# the oracle must reproduce: (area, centroid, [xx, yy, xy]) in font units, None for a path of zero area.
def _poly(*pts):
    return [["M", *pts[0]], *[["L", *p] for p in pts[1:]], ["Z"]]


def _circle(cx, cy, r):
    k = 0.5522847498307936 * r  # the standard four-cubic circle
    return [["M", cx + r, cy], ["C", cx + r, cy + k, cx + k, cy + r, cx, cy + r],
            ["C", cx - k, cy + r, cx - r, cy + k, cx - r, cy], ["C", cx - r, cy - k, cx - k, cy - r, cx, cy - r],
            ["C", cx + k, cy - r, cx + r, cy - k, cx + r, cy], ["Z"]]


SYNTHETIC = [
    # name, description, path, closed form
    ("square", "an axis-aligned square, counter-clockwise: A = s², centre at the middle, xx = yy = s²/12, xy = 0",
     _poly((100, 200), (500, 200), (500, 600), (100, 600)),
     (160000, (300, 400), (160000 / 12, 160000 / 12, 0))),
    ("rectangle-clockwise", "a rectangle drawn clockwise (the TrueType winding): the area is negative, the centroid "
     "and the covariance are those of the same rectangle drawn the other way",
     _poly((100, 100), (100, 300), (700, 300), (700, 100)),
     (-120000, (400, 200), (600 ** 2 / 12, 200 ** 2 / 12, 0))),
    ("right-triangle", "a right triangle with legs b = 600 and h = 300: A = bh/2, centroid (b/3, h/3), xx = b²/18, "
     "yy = h²/18, xy = -bh/36",
     _poly((0, 0), (600, 0), (0, 300)),
     (90000, (200, 100), (600 ** 2 / 18, 300 ** 2 / 18, -600 * 300 / 36))),
    ("parabolic-segment", "one quadratic from (0,0) through the control point (500,1000) to (1000,0), closed by its "
     "chord: Archimedes gives A = 2/3 of the control triangle (clockwise, so negative); centroid (500, 400), "
     "xx = 1/5·500², yy = 12/175·500², xy = 0 (the parabola y = 500·(1 - ((x-500)/500)²))",
     [["M", 0, 0], ["Q", 500, 1000, 1000, 0], ["Z"]],
     (-(2 / 3) * 500000, (500, 200), (0.2 * 500 ** 2, 12 / 175 * 500 ** 2, 0))),
    ("square-with-hole", "a 1000 x 1000 square with a 400 x 400 hole drawn against its winding (A = 840000), as in "
     "the counter of a letter",
     _poly((0, 0), (1000, 0), (1000, 1000), (0, 1000)) + _poly((300, 300), (300, 700), (700, 700), (700, 300)),
     (840000, (500, 500), ((1000 ** 4 - 400 ** 4) / 12 / 840000, (1000 ** 4 - 400 ** 4) / 12 / 840000, 0))),
    ("circle-four-cubics", "a circle of radius 300 as four cubics (the usual 0.5523 constant): within 4e-4 of the true "
     "circle's area π r² and 1e-3 of its xx = r²/4; the centroid is its centre",
     _circle(500, 350, 300), None),
    ("open-contour-triangle", "a triangle with no closing Z: it is closed implicitly by a line back to its start, as "
     "every fill does; the same values as the closed triangle (0,0) (400,0) (400,400)",
     [["M", 0, 0], ["L", 400, 0], ["L", 400, 400]],
     (80000, (800 / 3, 400 / 3), (400 ** 2 / 18, 400 ** 2 / 18, 400 * 400 / 36))),
    ("collinear-zero-area", "three collinear points: a path of zero area has no centroid and no covariance (null), "
     "never a point at the origin",
     _poly((0, 0), (300, 150), (600, 300)), (0, None, None)),
    ("bowtie-cancelling-lobes", "two triangles of equal area and opposite winding (a bowtie): the signed areas cancel "
     "to zero, so there is no centroid (null) even though the shape is not empty",
     _poly((0, 0), (600, 600), (600, 0), (0, 600)), (0, None, None)),
]


def check_closed_form(name, out, closed, upem):
    if closed is None:
        # The circle: close to the true one.
        r = 300
        assert abs(out["area"] * upem ** 2 / (pi * r * r) - 1) < 4e-4, name
        assert abs(out["covariance"][0] * upem ** 2 / (r * r / 4) - 1) < 1e-3, name
        assert max(abs(out["centroid"][0] * upem - 500), abs(out["centroid"][1] * upem - 350)) < 1e-9, name
        return
    area, centroid, cov = closed
    assert abs(out["area"] * upem ** 2 - area) <= 1e-12 * max(1, abs(area)), (name, out["area"] * upem ** 2, area)
    if centroid is None:
        assert out["centroid"] is None and out["covariance"] is None, name
        return
    for got, want in zip(out["centroid"], centroid):
        assert abs(got * upem - want) <= 1e-7, (name, got * upem, want)
    scale = max(1, *(abs(v) for v in cov))  # a zero cross term is zero up to the size of its neighbours
    for got, want in zip(out["covariance"], cov):
        assert abs(got * upem ** 2 - want) <= 1e-12 * scale, (name, got * upem ** 2, want)


# (slug, text) per font. The Arabic list is the longer one (the Arabic Bench rule): words with vowel marks,
# a shadda with a fatha, tanween, a madda, and Persian and Urdu letters; then single isolated letters.
ARABIC_WORDS = [
    ("mizan", "ميزان"),  # the word of Evidence B: its centre of mass is not the centre of its box
    ("bismi", "بِسْمِ"),  # kasra, sukun
    ("allah", "اللَّهِ"),  # shadda with fatha on the second lam, kasra on the heh
    ("hafz", "حفظ"),  # the D1 word
    ("muhammad", "مُحَمَّدٌ"),  # damma, fatha, shadda with fatha, tanween damma
    ("kitab", "كِتَابٌ"),  # kasra, fatha, tanween damma
    ("quran", "الْقُرْآنِ"),  # sukun, damma, sukun, madda alef, kasra
    ("arabiyya", "العربية"),  # unvowelled
    ("pazhuhesh", "پژوهش"),  # Persian letters (peh, jeh)
    ("tik", "ٹھیک"),  # Urdu letters (tteh, heh doachashmee, farsi yeh)
]
ARABIC_GLYPHS = [("ayn", "ع"), ("heh", "ه"), ("yeh", "ي"), ("sad", "ص"), ("qaf", "ق"), ("lam", "ل")]
LATIN_WORDS = [("lutea", "Lutea"), ("hamburgefonts", "Hamburgefonts"), ("gypsy", "gypsy")]
LATIN_GLYPHS = [("a", "a"), ("g", "g"), ("S", "S"), ("ampersand", "&"), ("i", "i")]
MOMENTS_FONTS = [("plex_ar", FONT_FILES[0]), ("noto_ar", FONT_FILES[1]), ("plex_la", FONT_FILES[2])]


def gen_outline_moments(w):
    n, worst = 0, 0.0

    def emit(case_id, scripts, source, path, upem, annotations):
        nonlocal n, worst
        inp = {"path": path, "units_per_em": upem}
        expected = outline_moments(inp)
        diff = moments_difference(expected, exact_moments(path, upem))
        assert diff < EXACT_TOLERANCE, f"{case_id}: the oracle differs from exact arithmetic by {diff:g}"
        worst = max(worst, diff)
        w.compact(f"cases/outline-moments/{case_id}.json", {
            "id": case_id,
            "kind": "outline-moments",
            "scripts": scripts,
            "source": source,
            "input": inp,
            "expected": expected,
            "tolerance": {field: tol_moments(field) for field in MOMENTS_FIELDS},
            "annotations": annotations,
        })
        n += 1
        return expected

    # ---- paths with known closed forms (no script: Zyyy)
    for name, description, path, closed in SYNTHETIC:
        out = outline_moments({"path": path, "units_per_em": 1000})
        check_closed_form(name, out, closed, 1000)
        emit(f"om-synthetic-{name}", ["Zyyy"], "conformance/generate.py#SYNTHETIC", path, 1000,
             {"description": description, "closed_form": closed is not None})

    # ---- outlines of real glyphs: text shaped by HarfBuzz, each glyph at its pen position
    def glyph_cases(font_key, font_file, kind, items):
        font = load_font(str(w.out / "fonts" / font_file))
        for slug, text in items:
            path, gids = shaped_path(font, text)
            ink = font.measure(text)["ink"]
            upem = font.units_per_em
            cps = " ".join(f"U+{ord(c):04X}" for c in text)
            centroid = outline_moments({"path": path, "units_per_em": upem})["centroid"]
            out = emit(
                f"om-{font_key}-{kind}-{slug}", scripts_of(text) or ["Zyyy"],
                f"conformance/fonts/{font_file}#{cps}", path, upem,
                {
                    "text": text, "font": f"conformance/fonts/{font_file}", "glyph_ids": gids,
                    "derivation": "shaped with HarfBuzz (uharfbuzz); outlines recorded with fontTools DecomposingRecordingPen "
                    "and moved to each glyph's pen position (advance plus offset); TrueType implied on-curve points "
                    "made explicit by fontTools BasePen",
                    "ink_box_em": [v / upem for v in ink],
                    "centroid_minus_ink_box_center_em": [
                        centroid[0] - (ink[0] + ink[2]) / 2 / upem, centroid[1] - (ink[1] + ink[3]) / 2 / upem],
                },
            )
            assert out["centroid"] is not None, slug

    for key, file in MOMENTS_FONTS[:2]:
        glyph_cases(key, file, "word", ARABIC_WORDS)
        glyph_cases(key, file, "glyph", ARABIC_GLYPHS)
    glyph_cases(*MOMENTS_FONTS[2], "word", LATIN_WORDS)
    glyph_cases(*MOMENTS_FONTS[2], "glyph", LATIN_GLYPHS)
    print(f"outline-moments: {n} cases; oracle vs exact rational arithmetic: worst difference {worst:.2g} em")


# ---------------------------------------------------------------- check

GRID_TOLERANCE = {
    "value": 0.5, "unit": "css-px",
    "reason": "half a CSS pixel absorbs sub-pixel layout rounding; assumption ا-2, measured in gate V0",
}


def mirror_rect(r, ext):
    return {"x0": ext["x0"] + ext["x1"] - r["x1"], "y0": r["y0"], "x1": ext["x0"] + ext["x1"] - r["x0"], "y1": r["y1"]}


def mirror_scene(scene):
    """RTL mirror: every rect is reflected about the root frame's extent; each element keeps its own
    `direction`. Only what the research scenes contain is supported (known origins or shaped text are not)."""
    root = next(f for f in scene["frames"] if f["id"] == scene["root_frame"])
    ext = root["extent"]
    assert len(scene["frames"]) == 1, "mirror_scene supports a single-frame scene"
    doc = json.loads(json.dumps(scene))
    doc["frames"][0]["direction"] = "rtl"
    for el in doc["elements"]:
        assert el["frame"] == root["id"]
        if el.get("clip"):
            el["clip"] = mirror_rect(el["clip"], ext)
        for key, g in el["geometry"].items():
            if isinstance(g, dict) and "rect" in g:
                g["rect"] = mirror_rect(g["rect"], ext)
        for line in (el.get("text") or {}).get("lines", []):
            line["layout"] = mirror_rect(line["layout"], ext)
        for run in (el.get("text") or {}).get("runs", []):
            if "unknown" not in run["origin"] or run.get("shaping") or run.get("ink"):
                raise SystemExit("mirror_scene: a run with a known origin, shaping or ink is not supported")
    src = doc["source"]
    src.pop("sha256", None)
    src["uri"] = f"{src.get('uri', 'scene')} (synthetic RTL mirror)"
    adapter = doc["adapter"]
    adapter["name"] = f"conformance/generate.py mirror of: {adapter['name']}"
    adapter["version"] = "P0.2"
    return doc


def members(contract):
    """(rule, element) for every rule x role member, in contract order, without repeats."""
    roles = {r["id"]: r["select"]["elements"] for r in contract["roles"]}
    pairs = []
    for rule in contract["rules"]:
        seen = set()
        for role in rule["applies_to"]:
            for el in roles[role]:
                if el not in seen:
                    seen.add(el)
                    pairs.append((rule["id"], el))
    return pairs


def findings(contract, overrides):
    rows = [{"rule": r, "element": e, "status": overrides.get((r, e), "pass")} for r, e in members(contract)]
    return sorted(rows, key=lambda f: (f["rule"], f["element"]))


def check_pair(w, name, scripts, source, scene_ref, contract_ref, scene, contract, expected, annotations):
    """Write the LTR case and its RTL mirror (same contract, mirrored scene, identical expected)."""
    mirror_ref = scene_ref.replace(".scene.json", ".rtl.scene.json")
    w.json(mirror_ref.removeprefix("conformance/"), mirror_scene(scene))
    ltr_id, rtl_id = f"ck-{name}-ltr", f"ck-{name}-rtl"
    for case_id, direction, ref in ((ltr_id, "ltr", scene_ref), (rtl_id, "rtl", mirror_ref)):
        ann = dict(annotations)
        ann["direction"] = direction  # mirror bookkeeping only; the oracle reads the scene's root frame
        if direction == "rtl":
            ann["mirror_of"] = ltr_id
        w.json(f"cases/check/{case_id}.json", {
            "id": case_id,
            "kind": "check",
            "scripts": scripts,
            "source": source,
            "input": {"scene": {"$ref": ref}, "contract": {"$ref": contract_ref}},
            "expected": {"rule_types": sorted({r["kind"]["type"] for r in contract["rules"]}), "findings": expected},
            "tolerance": {},
            "annotations": ann,
        })


def gen_check(w):
    examples = ROOT / "examples/research"
    contract_ref = "conformance/documents/research-template.contract.json"
    contract_bytes = (examples / "template.contract.json").read_bytes()
    w.bytes("documents/research-template.contract.json", contract_bytes)
    contract = json.loads(contract_bytes)
    # Truth of the research fixtures (fixtures/truth.json): the drift injects exactly these three defects.
    truth = json.loads((VG / "fixtures/truth.json").read_text(encoding="utf-8"))
    assert truth["drift"] == {"panel-1.x": 4, "title.x": 8, "label-2.font-size": 2}
    drift = {("grid.panels", "panel-1"): "violation", ("grid.masthead", "title"): "violation",
             ("type.sizes", "label-2"): "violation"}
    n = 0
    for name, overrides in (("clean", {}), ("drift", drift), ("alternate", {})):
        scene_bytes = (examples / f"{name}.scene.json").read_bytes()
        ref = f"conformance/documents/research-{name}.scene.json"
        w.bytes(f"documents/research-{name}.scene.json", scene_bytes)
        check_pair(
            w, f"research-{name}", ["Arab", "Latn"],
            f"research/archive/visual-geometry/results/browser.json#scenes.{name} + fixtures/truth.json "
            "(via examples/research)",
            ref, contract_ref, json.loads(scene_bytes), contract, findings(contract, overrides),
            {"sample": name, "violations_injected": sorted(f"{r}/{e}" for r, e in overrides)},
        )
        n += 2

    # ---- the 30 challenge cases
    labels = json.loads((VG / "fixtures/challenge.json").read_text(encoding="utf-8"))
    results = json.loads((VG / "results/challenges.json").read_text(encoding="utf-8"))["scenes"]
    browser = json.loads((VG / "results/browser.json").read_text(encoding="utf-8"))
    width, height = browser["viewport"]
    grid = contract["system"]["grids"][0]
    challenge_contract = {
        "format": "lutea.contract/0.1",
        "id": "challenge-template",
        "description": "The research template reduced to what the challenge scenes measure: the four panels and "
        "the grid rule. The challenge scenes carry layout boxes only, no text.",
        "profile": contract["profile"],
        "system": {"grids": contract["system"]["grids"]},
        "roles": [{"id": "panel", "select": {"elements": [f"panel-{k}" for k in range(4)]}}],
        "rules": [{
            "id": "grid.panels", "applies_to": ["panel"],
            "kind": {"type": "align-edge", "edge": "inline-start", "geometry": "layout",
                     "target": {"kind": "grid", "grid": grid["id"], "lines": "column-start"}},
            "tolerance": GRID_TOLERANCE,
        }],
    }
    exception_contract = json.loads(json.dumps(challenge_contract))
    exception_contract["id"] = "challenge-template-with-exception"
    exception_contract["description"] += (" A declared exception covers panel-1: this is how the research's "
                                          "`override` (a designer-annotated, intended offset) is expressed.")
    exception_contract["exceptions"] = [{
        "rule": "grid.panels", "select": {"elements": ["panel-1"]},
        "reason": "the designer declared this panel's offset from the column line as intended (legal exception)",
    }]
    w.json("documents/challenge.contract.json", challenge_contract)
    w.json("documents/challenge-exception.contract.json", exception_contract)
    adapter = {
        "name": "visual-geometry research probe (experiments/challenge-render.cjs)",
        "version": "research archive 2026-12-09",
        "engine": f"Chromium {browser['engine']} via Playwright {browser['playwright']} (engine as recorded in "
                  "browser.json; challenges.json does not record its own)",
        "platform": f"{browser['platform']} {browser['arch']}",
    }
    extent = {"x0": 0, "y0": 0, "x1": width, "y1": height}
    assert len(labels) == 30 and set(results) == {c["case"] for c in labels}
    for c in labels:
        ch = c["change"]
        assert ch["id"] == "panel-1" and ch["property"] == "left"
        boxes = results[c["case"]]
        by_id = {b["id"]: b for b in boxes}
        assert by_id["panel-1"]["x"] == 208 + ch["delta"] and [by_id[f"panel-{k}"]["x"] for k in (0, 2, 3)] == [48, 368, 528]
        scene = {
            "format": "lutea.scene/0.1",
            "source": {"media": "html",
                       "uri": f"research/archive/visual-geometry/fixtures/{c['source']}.html "
                              f"(panel-1 left += {ch['delta']}px in the browser, case {c['case']})"},
            "adapter": adapter,
            "root_frame": "page",
            "frames": [{"id": "page", "unit": "css-px", "y_axis": "down", "direction": "ltr", "transform": [1, 0, 0, 1, 0, 0],
                        "device_pixel_ratio": browser["deviceScaleFactor"], "extent": extent}],
            "elements": [{
                "id": b["id"], "kind": "box", "anchor": {"kind": "css-selector", "selector": f"#{b['id']}"},
                "frame": "page", "paint_order": order, "tag": "div", "direction": "ltr",
                "geometry": {"layout": {"rect": {"x0": b["x"], "y0": b["y"], "x1": b["x"] + b["w"], "y1": b["y"] + b["h"]},
                                        "source": "adapter"},
                             "ink": {"unknown": "not-computed"}},
            } for order, b in enumerate(boxes)],
        }
        has_exception = c["override"] > 0
        # Contract semantics, from the research label alone: the offset is `delta` px against a 0.5 px tolerance.
        if has_exception:
            status = "abstain"
        else:
            status = "violation" if ch["delta"] > GRID_TOLERANCE["value"] else "pass"
        used = exception_contract if has_exception else challenge_contract
        used_ref = "conformance/documents/" + ("challenge-exception.contract.json" if has_exception else "challenge.contract.json")
        scene_ref = f"conformance/documents/challenge-{c['case']}.scene.json"
        w.json(f"documents/challenge-{c['case']}.scene.json", scene)
        check_pair(
            w, f"challenge-{c['case']}", ["Arab"] if c["lang"] == "ar" else ["Latn"],
            f"research/archive/visual-geometry/fixtures/challenge.json#{c['case']} + results/challenges.json#scenes.{c['case']}",
            scene_ref, used_ref, scene, used, findings(used, {("grid.panels", "panel-1"): status}),
            {"case": c["case"], "truth_issue": c["truth_issue"], "override": c["override"], "lang": c["lang"],
             "family": c["family"], "change": ch},
        )
        n += 2
    print(f"check: {n} cases ({n // 2} LTR + {n // 2} RTL mirrors)")


# ---------------------------------------------------------------- main

def generate(out):
    w = Writer(out)
    gen_fonts(w)
    gen_measure_text(w)
    gen_ink_prediction(w)
    gen_outline_moments(w)
    gen_check(w)


def tree(path):
    return {p.relative_to(path).as_posix(): p.read_bytes() for d in GENERATED if (path / d).exists()
            for p in sorted((path / d).rglob("*")) if p.is_file()}


def main():
    ap = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    ap.add_argument("--check", action="store_true", help="generate to a temp dir and compare, without rewriting")
    args = ap.parse_args()
    if not args.check:
        generate(ROOT / "conformance")
        return
    with tempfile.TemporaryDirectory() as tmp:
        generate(Path(tmp))
        fresh, current = tree(Path(tmp)), tree(ROOT / "conformance")
    diff = sorted(k for k in set(fresh) | set(current) if fresh.get(k) != current.get(k))
    if diff:
        sys.exit(f"conformance/ differs from a fresh generation in {len(diff)} files, first: {diff[:5]}")
    print(f"consistent: {len(fresh)} generated files identical to a fresh generation")


if __name__ == "__main__":
    main()
