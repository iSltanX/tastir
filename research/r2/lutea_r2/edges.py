"""Start edges and the transforms the invariance tests use.

X2 rows (research/archive/final-review/experiments/independent/results/x2_pages.json) are page
boxes: x (left), r (right), y (top), b (bottom) in CSS px, with the element's computed direction.
The logical start edge is the left edge for ltr and the right edge for rtl; X2 kept every start
edge inside [0, W]. These helpers keep exactly that selection, so R2 and X2 read the same numbers.
"""
from __future__ import annotations


def start_edge(row):
    return row['r'] if row.get('dir') == 'rtl' else row['x']


def start_edges(rows, width):
    """[(index, edge)] for every row whose start edge lies in [0, width] (X2's filter)."""
    out = []
    for i, r in enumerate(rows):
        e = start_edge(r)
        if 0 <= e <= width:
            out.append((i, e))
    return out


def mirror_rows(rows, width):
    """The RTL mirror of a page: x -> W - x for every box, and ltr <-> rtl.

    The start edge of a mirrored row is W - (its start edge before), which is what the alignment
    detector must be invariant to.
    """
    flip = {'ltr': 'rtl', 'rtl': 'ltr'}
    out = []
    for r in rows:
        m = dict(r)
        m['x'] = width - r['r']; m['r'] = width - r['x']
        m['dir'] = flip.get(r.get('dir'), r.get('dir'))
        out.append(m)
    return out
