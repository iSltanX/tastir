"""coverage: the area a nonzero fill paints of placed glyphs, overlaps counted once (ink-area/v2,
ADR-0024), written again from its definition.

The painted area is the exact signed area of the outlines (fontTools AreaPen), oriented so that
it is not negative, less the excess: the integral of e(v) = v - [v != 0] over the oriented winding
number v, which is zero where v is 0 or 1. The excess is measured on the outlines flattened into
chords of equal parameter, n = ceil(sqrt(k * M / (4 * tol))) per segment (M the length of its
largest second difference, k = 1 for a quadratic and 3 for a cubic), and integrated band by band
between vertex heights, each band cut where two edges cross, at its middle.

Glyphs are grouped into ink clusters (control boxes that overlap with a positive area, joined
transitively): outlines can overlap only within one. A cluster is flattened at its first glyph's
origin, and its excess is reused for the same glyphs at the same relative positions.
"""
import math

from fontTools.pens.areaPen import AreaPen
from fontTools.pens.basePen import BasePen
from fontTools.pens.boundsPen import ControlBoundsPen

MAX_CHORDS = 65536  # crates/tastir-core/src/geom/coverage.rs, MAX_CHORDS


def _chords(k, m, tol):
    n = math.ceil(math.sqrt(k * m / (4 * tol))) if m == m else 1
    return min(max(n, 1), MAX_CHORDS)


def _length(x, y):
    return math.sqrt(x * x + y * y)


class FlattenPen(BasePen):
    """Edges (x0, y0, x1, y1) of a glyph flattened within `tol`, moved by (dx, dy), horizontal ones left out."""

    def __init__(self, glyph_set, tol, dx, dy, out):
        super().__init__(glyph_set)
        self.tol, self.dx, self.dy, self.out = tol, dx, dy, out
        self.start = self.cur = None

    def _edge(self, a, b):
        y0, y1 = a[1] + self.dy, b[1] + self.dy
        if y0 != y1:
            self.out.append((a[0] + self.dx, y0, b[0] + self.dx, y1))

    def _close(self):
        if self.start is not None and self.cur is not None and self.cur != self.start:
            self._edge(self.cur, self.start)

    def _moveTo(self, p):
        self._close()
        self.start = self.cur = p

    def _lineTo(self, p):
        if self.cur is not None:
            self._edge(self.cur, p)
            self.cur = p

    def _qCurveToOne(self, p1, p2):
        p0 = self.cur
        n = _chords(1, _length(p0[0] - 2 * p1[0] + p2[0], p0[1] - 2 * p1[1] + p2[1]), self.tol)
        prev = p0
        for k in range(1, n + 1):
            if k == n:
                q = p2
            else:
                t = k / n
                mt = 1 - t
                q = (mt * mt * p0[0] + 2 * mt * t * p1[0] + t * t * p2[0],
                     mt * mt * p0[1] + 2 * mt * t * p1[1] + t * t * p2[1])
            self._edge(prev, q)
            prev = q
        self.cur = p2

    def _curveToOne(self, p1, p2, p3):
        p0 = self.cur
        m = max(_length(p0[0] - 2 * p1[0] + p2[0], p0[1] - 2 * p1[1] + p2[1]),
                _length(p1[0] - 2 * p2[0] + p3[0], p1[1] - 2 * p2[1] + p3[1]))
        n = _chords(3, m, self.tol)
        prev = p0
        for k in range(1, n + 1):
            if k == n:
                q = p3
            else:
                t = k / n
                mt = 1 - t
                a, b, c, d = mt * mt * mt, 3 * mt * mt * t, 3 * mt * t * t, t * t * t
                q = (a * p0[0] + b * p1[0] + c * p2[0] + d * p3[0],
                     a * p0[1] + b * p1[1] + c * p2[1] + d * p3[1])
            self._edge(prev, q)
            prev = q
        self.cur = p3

    def _closePath(self):
        self._close()
        self.cur = self.start

    def _endPath(self):
        self._close()
        self.cur = self.start

    def finish(self):
        self._close()
        self.start = self.cur = None


def _x_at(span, y):
    ylo, xlo, yhi, xhi, _ = span
    if y == ylo:
        return xlo
    if y == yhi:
        return xhi
    return xlo + (xhi - xlo) * (y - ylo) / (yhi - ylo)


def excess(edges, orientation):
    """The integral of e(s * w) over the plane, e(v) = v - [v != 0], for the winding w of the edges."""
    spans = []
    for x0, y0, x1, y1 in edges:
        if y0 == y1 or not all(math.isfinite(v) for v in (x0, y0, x1, y1)):
            continue
        spans.append((y0, x0, y1, x1, 1) if y0 < y1 else (y1, x1, y0, x0, -1))
    if len(spans) < 2:
        return 0.0
    spans.sort(key=lambda s: s[0])
    ys = sorted({s[0] for s in spans} | {s[2] for s in spans})

    def line(xs):
        w, length = 0, 0.0
        for j in range(len(xs) - 1, 0, -1):
            w += xs[j][1]
            v = orientation * w
            ev = v - (1 if v != 0 else 0)
            if ev:
                length += ev * (xs[j][0] - xs[j - 1][0])
        return length

    total, nxt, active = 0.0, 0, []
    for y0, y1 in zip(ys, ys[1:]):
        active = [i for i in active if spans[i][2] > y0]
        while nxt < len(spans) and spans[nxt][0] <= y0:
            active.append(nxt)
            nxt += 1
        if len(active) < 2:
            continue
        cross = sorted(((_x_at(spans[i], y0), _x_at(spans[i], y1), spans[i][4]) for i in active),
                       key=lambda c: (c[0], c[1]))
        if all(cross[p][1] <= cross[p + 1][1] for p in range(len(cross) - 1)):
            total += line([(0.5 * (c[0] + c[1]), c[2]) for c in cross]) * (y1 - y0)
            continue
        cuts = set()
        for p in range(len(cross)):
            for q in range(p + 1, len(cross)):
                if cross[q][1] < cross[p][1]:
                    d0, d1 = cross[q][0] - cross[p][0], cross[q][1] - cross[p][1]
                    yc = y0 + (y1 - y0) * d0 / (d0 - d1)
                    if y0 < yc < y1:
                        cuts.add(yc)
        a = y0
        for b in sorted(cuts) + [y1]:
            ym = 0.5 * (a + b)
            xs = sorted(((c[0] + (c[1] - c[0]) * (ym - y0) / (y1 - y0), c[2]) for c in cross), key=lambda x: x[0])
            total += line(xs) * (b - a)
            a = b
    return total


def clusters(boxes):
    """A cluster id per box: boxes that overlap with a positive area, joined transitively, numbered
    in the order of each cluster's first box."""
    parent = list(range(len(boxes)))

    def root(i):
        while parent[i] != i:
            parent[i] = parent[parent[i]]
            i = parent[i]
        return i

    active = []
    for i in sorted(range(len(boxes)), key=lambda i: (boxes[i][0], i)):
        bx0, by0, bx1, by1 = boxes[i]
        active = [j for j in active if boxes[j][2] > bx0]
        for j in active:
            ax0, ay0, ax1, ay1 = boxes[j]
            if ax0 < bx1 and bx0 < ax1 and ay0 < by1 and by0 < ay1:
                ri, rj = root(i), root(j)
                if ri != rj:
                    parent[max(ri, rj)] = min(ri, rj)
        active.append(i)
    ids, out = {}, []
    for i in range(len(boxes)):
        out.append(ids.setdefault(root(i), len(ids)))
    return out


class Coverage:
    """The painted area of a font's shaped runs, with the caches of one measure."""

    def __init__(self, font, tol):
        self.font, self.tol = font, tol
        self.outlines, self.excesses = {}, {}

    def outline(self, gid):
        """(signed area, control box) of a glyph, or None without an outline."""
        if gid not in self.outlines:
            glyph = self.font.glyph_set[self.font.order[gid]]
            control = ControlBoundsPen(self.font.glyph_set)
            glyph.draw(control)
            if control.bounds is None:
                self.outlines[gid] = None
            else:
                area = AreaPen(self.font.glyph_set)
                glyph.draw(area)
                self.outlines[gid] = (area.value, control.bounds)
        return self.outlines[gid]

    def run(self, glyphs):
        """(sum of the oriented signed areas in glyph order, the clusters' excesses in order) of one run."""
        placed, pen = [], 0
        for info, pos in glyphs:
            # Glyph 0 (.notdef) is left out (ADR-0024); the pen still moves past it.
            if info.codepoint != 0 and self.outline(info.codepoint) is not None:
                placed.append((info.codepoint, pen + pos.x_offset, pos.y_offset))
            pen += pos.x_advance
        boxes = []
        for g, x, y in placed:
            x0, y0, x1, y1 = self.outline(g)[1]
            boxes.append((x0 + x, y0 + y, x1 + x, y1 + y))
        ids = clusters(boxes)
        count = max(ids) + 1 if ids else 0
        signed = [0.0] * count
        for (g, _, _), c in zip(placed, ids):
            signed[c] += self.outline(g)[0]
        orientation = [1 if a >= 0 else -1 for a in signed]
        areas = [orientation[c] * self.outline(g)[0] for (g, _, _), c in zip(placed, ids)]
        members = [[] for _ in range(count)]
        for p, c in zip(placed, ids):
            members[c].append(p)
        excesses = []
        for c, group in enumerate(members):
            _, x0, y0 = group[0]
            key = tuple((g, x - x0, y - y0) for g, x, y in group)
            if key not in self.excesses:
                edges = []
                for g, x, y in key:
                    pen = FlattenPen(self.font.glyph_set, self.tol, float(x), float(y), edges)
                    self.font.glyph_set[self.font.order[g]].draw(pen)
                    pen.finish()
                self.excesses[key] = excess(edges, orientation[c])
            excesses.append(self.excesses[key])
        return areas, excesses
