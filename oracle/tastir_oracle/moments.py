"""outline-moments: area, centroid and second central moments of a path, by fontTools' MomentsPen.

An independent implementation for the conformance suite: the Rust core derives the same integrals
from Green's theorem with Bernstein-form polynomial products; fontTools' `MomentsPen` uses closed
forms generated with sympy. They share no code and no derivation.

Input  {"path": [["M",x,y], ["L",x,y], ["Q",x1,y1,x,y], ["C",x1,y1,x2,y2,x,y], ["Z"]], "units_per_em": n}
Output {"area": A, "centroid": [x, y] | null, "covariance": [xx, yy, xy] | null}

Everything is measured in em (lengths divided by `units_per_em`, areas and covariances by its
square). `area` is signed: positive for a counter-clockwise contour in a y-up frame (fontTools'
own sign, `-∮ y dx`). `covariance` is the second central moments divided by the area (so it does
not depend on the winding), `xy` included. A contour without a closing `Z` is closed by a line to
its start. A path of zero area (|A| <= 1e-12 * d², with d the diagonal of the control-point box)
has neither centroid nor covariance: both are null. The coordinates are translated to the centre of
the control-point box before the pen sees them, so a text line far from the origin loses no
precision to cancellation.
"""
from math import hypot

from fontTools.pens.momentsPen import MomentsPen

DEGENERATE_AREA = 1e-12


def _control_points(path):
    for seg in path:
        tag = seg[0]
        if tag in ("M", "L"):
            yield seg[1], seg[2]
        elif tag == "Q":
            yield seg[1], seg[2]
            yield seg[3], seg[4]
        elif tag == "C":
            yield seg[1], seg[2]
            yield seg[3], seg[4]
            yield seg[5], seg[6]
        elif tag != "Z":
            raise ValueError(f"unknown segment {tag!r}")


def outline_moments(inp):
    path, upem = inp["path"], inp["units_per_em"]
    if not upem > 0:
        raise ValueError("units_per_em must be positive")
    pts = list(_control_points(path))
    if pts:
        xs, ys = [p[0] for p in pts], [p[1] for p in pts]
        ox, oy = (min(xs) + max(xs)) / 2, (min(ys) + max(ys)) / 2
        diagonal = hypot(max(xs) - min(xs), max(ys) - min(ys))
    else:
        ox = oy = diagonal = 0.0

    def p(x, y):
        return (x - ox, y - oy)

    pen, is_open = MomentsPen(), False
    for seg in path:
        tag = seg[0]
        if tag == "M":
            if is_open:
                pen.closePath()
            pen.moveTo(p(seg[1], seg[2]))
            is_open = True
        elif tag == "Z":
            if not is_open:
                raise ValueError("Z without an open contour")
            pen.closePath()
            is_open = False
        elif not is_open:
            raise ValueError(f"segment {tag!r} before any M")
        elif tag == "L":
            pen.lineTo(p(seg[1], seg[2]))
        elif tag == "Q":
            pen.qCurveTo(p(seg[1], seg[2]), p(seg[3], seg[4]))
        elif tag == "C":
            pen.curveTo(p(seg[1], seg[2]), p(seg[3], seg[4]), p(seg[5], seg[6]))
        else:
            raise ValueError(f"unknown segment {tag!r}")
    if is_open:
        pen.closePath()

    area = pen.area
    em2 = upem * upem
    if not abs(area) > DEGENERATE_AREA * diagonal * diagonal:
        return {"area": area / em2, "centroid": None, "covariance": None}
    mx, my = pen.momentX / area, pen.momentY / area
    return {
        "area": area / em2,
        "centroid": [(ox + mx) / upem, (oy + my) / upem],
        "covariance": [
            (pen.momentXX / area - mx * mx) / em2,
            (pen.momentYY / area - my * my) / em2,
            (pen.momentXY / area - mx * my) / em2,
        ],
    }
