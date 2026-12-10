"""A contrario alignment detection with a local-density null (R2, hypothesis F-4).

Study B (lattice_b.meaningful_alignments) tests each candidate line x = c, made of the coordinates
within +-tol of a seed coordinate, against a null in which the page's n start edges are i.i.d.
*uniform* over the page width W:  NFA = n * P(Bin(n - 1, 2 tol / W) >= k - 1).

Real pages are not uniform: edges crowd into columns, cards and indents. X2 jittered each edge of
50 production pages by U(-8, 8) px, which keeps that coarse density and destroys exact alignment,
and the uniform null still found 1.61 lines per page (median 0.675): a dense region looks like an
alignment when compared with the page average.

Local-density null (this module). Around the seed c, take an outer window [c - h, c + h] clipped to
the page, and condition on the number m of other edges inside it. If edges are locally uniform at
scale h, the number of them within the inner window [c - tol, c + tol] is Bin(m, w_in / w_out),
an exact conditional test. The line must stand out against every scale in `scales`
(intersection-union: the p-value is the largest of the per-scale p-values, which keeps the level
without a multiplicity correction over scales):

    P_i = max_h P(Bin(m_h, w_in / w_out,h) >= k - 1),          NFA_i = n * P_i

Multiplicity across pages (or within one page) is controlled by Benjamini-Hochberg on the P_i
(Benjamini-Yekutieli is offered for arbitrary dependence). Lines are reported greedily, most
significant first, with disjoint members; ties are broken by member identity, not by coordinate,
so the result is invariant under the RTL mirror x -> lo + hi - x, under translation of coordinates
and extent together, and under uniform scaling of coordinates, extent, tol and scales together.
"""
from __future__ import annotations

from dataclasses import dataclass, field

import numpy as np
from scipy.special import bdtrc

DEFAULT_TOL = 0.5                    # px, as in X2
DEFAULT_SCALES = (16.0, 32.0, 64.0)  # px half-widths of the local window (fixed before any run)
MIN_MEMBERS = 3                      # as in Study B and X2


def binom_sf(k, n, p):
    """P(Bin(n, p) >= k), vectorised; 1 when k <= 0."""
    k = np.asarray(k, np.int64); n = np.asarray(n, np.int64); p = np.asarray(p, float)
    out = np.where(k <= 0, 1.0, bdtrc(np.maximum(k - 1, 0), np.maximum(n, 0), np.clip(p, 0.0, 1.0)))
    return np.where(k > n, 0.0, out)


@dataclass(frozen=True)
class Test:
    """One candidate line: the seed's tolerance window."""
    seed: int                  # index into the page's coordinates
    members: frozenset         # ids of every coordinate within +-tol of the seed (seed included)
    k: int                     # len(members)
    p: float                   # p-value under the chosen null
    centre: float              # median of the members' coordinates


@dataclass
class Page:
    coords: np.ndarray
    ids: list
    extent: tuple
    tests: list = field(default_factory=list)


def _clip_width(c, half, lo, hi):
    return np.minimum(c + half, hi) - np.maximum(c - half, lo)


def tests(coords, extent, tol=DEFAULT_TOL, null='local', scales=DEFAULT_SCALES, ids=None,
          min_members=MIN_MEMBERS):
    """Every candidate line on one page (one per seed with >= min_members within +-tol).

    extent: (lo, hi) of the axis the coordinates live on (a page width W is (0, W)).
    null: 'uniform' (Study B) or 'local' (this module).
    """
    x = np.asarray(coords, float)
    n = len(x)
    lo, hi = float(extent[0]), float(extent[1])
    if hi <= lo:
        raise ValueError('extent must have hi > lo')
    if np.any((x < lo) | (x > hi)):
        raise ValueError('coordinates must lie inside the extent')
    ids = list(range(n)) if ids is None else list(ids)
    if len(ids) != n or len(set(ids)) != n:
        raise ValueError('ids must be unique, one per coordinate')
    if n == 0:
        return []
    d = np.abs(x[:, None] - x[None, :])
    inner = d <= tol
    k = inner.sum(axis=1)                         # members, seed included
    keep = np.nonzero(k >= min_members)[0]
    if len(keep) == 0:
        return []
    if null == 'uniform':
        p = binom_sf(k[keep] - 1, n - 1, min(1.0, 2 * tol / (hi - lo)))
    elif null == 'local':
        c = x[keep]
        w_in = _clip_width(c, tol, lo, hi)
        p = np.zeros(len(keep))
        for h in scales:
            if h <= tol:
                raise ValueError('every scale must exceed tol')
            w_out = _clip_width(c, h, lo, hi)
            m = (d[keep] <= h).sum(axis=1) - 1     # others in the outer window
            p = np.maximum(p, binom_sf(k[keep] - 1, m, w_in / w_out))
    else:
        raise ValueError("null is 'uniform' or 'local'")
    out = []
    for j, i in enumerate(keep):
        mem = np.nonzero(inner[i])[0]
        out.append(Test(seed=int(i), members=frozenset(ids[t] for t in mem), k=int(k[i]),
                        p=float(p[j]), centre=float(np.median(x[mem]))))
    return out


def _order_key(t):
    return (t.p, -t.k, tuple(sorted(map(str, t.members))))


def select_lines(candidates):
    """Greedy disjoint selection, most significant first; ties broken by member identity."""
    kept = []
    for t in sorted(candidates, key=_order_key):
        if all(not (t.members & s.members) for s in kept):
            kept.append(t)
    return kept


def lines_nfa(coords, extent, tol=DEFAULT_TOL, null='local', scales=DEFAULT_SCALES, eps=1.0, ids=None,
              min_members=MIN_MEMBERS):
    """One page, NFA control: keep tests with n * p < eps, then select disjoint lines."""
    ts = tests(coords, extent, tol, null, scales, ids, min_members)
    n = len(coords)
    return select_lines([t for t in ts if n * t.p < eps])


def bh_mask(p, q, dependence='bh'):
    """Benjamini-Hochberg (or Benjamini-Yekutieli with dependence='by') rejections at level q."""
    p = np.asarray(p, float)
    m = len(p)
    if m == 0:
        return np.zeros(0, bool)
    if dependence == 'by':
        q = q / np.sum(1.0 / np.arange(1, m + 1))
    elif dependence != 'bh':
        raise ValueError("dependence is 'bh' or 'by'")
    order = np.argsort(p, kind='stable')
    thresh = q * np.arange(1, m + 1) / m
    ok = np.nonzero(p[order] <= thresh)[0]
    mask = np.zeros(m, bool)
    if len(ok):
        mask[order[:ok[-1] + 1]] = True
    return mask


def lines_fdr(pages_tests, n_tests, q=0.05, dependence='bh'):
    """Several pages, FDR control across all of them.

    pages_tests: list (one per page) of the candidate Tests from `tests`.
    n_tests: list of the number of hypotheses on each page (its coordinate count n: one test per
    seed, including seeds with fewer than min_members, whose p-value is 1).
    Returns the selected lines per page.
    """
    flat = [(pi, t) for pi, ts in enumerate(pages_tests) for t in ts]
    pad = sum(n_tests) - len(flat)          # seeds that were never candidates: p = 1
    if pad < 0:
        raise ValueError('n_tests smaller than the number of candidate tests')
    p = np.array([t.p for _, t in flat] + [1.0] * pad)
    mask = bh_mask(p, q, dependence)[:len(flat)]
    per_page = [[] for _ in pages_tests]
    for (pi, t), ok in zip(flat, mask):
        if ok:
            per_page[pi].append(t)
    return [select_lines(ts) for ts in per_page]
