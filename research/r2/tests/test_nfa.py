"""Unit tests for the local-density a contrario detector (tastir_r2.nfa) and the edge helpers."""
import random
import sys
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
import numpy as np  # noqa: E402
from scipy.stats import binom  # noqa: E402

from tastir_r2 import edges, nfa  # noqa: E402
from tastir_r2 import lattice_b as B  # noqa: E402

W = 1280.0


def members(lines):
    return sorted(sorted(l.members) for l in lines)


def page(seed, n=60, line_at=(), dense=None):
    """A synthetic page of start edges (dyadic values so that mirror/translate/zoom are exact)."""
    rng = random.Random(seed)
    xs = [round(rng.uniform(0, W) * 4) / 4 for _ in range(n)]
    for c, k in line_at:
        xs += [c] * k
    if dense:
        lo, hi, k = dense
        xs += [round(rng.uniform(lo, hi) * 4) / 4 for _ in range(k)]
    return xs


class UniformNullIsStudyB(unittest.TestCase):
    def test_same_lines_as_lattice_b(self):
        for seed in range(30):
            xs = page(seed, line_at=((320.0, 4), (900.25, 3)))
            old = sorted(sorted(m) for _, m, _ in B.meaningful_alignments(xs, W, 0.5))
            self.assertEqual(old, members(nfa.lines_nfa(xs, (0, W), null='uniform')))


class LocalNull(unittest.TestCase):
    def test_conditional_binomial_by_hand(self):
        # seed at 100 with 2 others inside +-0.5, 6 others in [84, 116] at scale 16 (none elsewhere)
        xs = [100.0, 100.25, 99.75, 90.0, 92.0, 95.0, 105.0, 108.0, 110.0, 600.0]
        t = [t for t in nfa.tests(xs, (0, W), 0.5, 'local', scales=(16.0,)) if t.seed == 0][0]
        self.assertEqual(t.k, 3)
        self.assertAlmostEqual(t.p, binom.sf(1, 8, 1.0 / 32), places=12)          # P(Bin(8, 1/32) >= 2)

    def test_edge_clipping(self):
        # seed at 4 px: outer window [0, 20] (width 20), inner [3.5, 4.5]
        xs = [4.0, 4.0, 4.0, 10.0, 15.0, 700.0]
        t = [t for t in nfa.tests(xs, (0, W), 0.5, 'local', scales=(16.0,)) if t.seed == 0][0]
        self.assertAlmostEqual(t.p, binom.sf(1, 4, 1.0 / 20), places=12)

    def test_intersection_union_takes_the_largest_p(self):
        xs = page(3, line_at=((500.0, 3),), dense=(492, 508, 25))
        for t in nfa.tests(xs, (0, W), 0.5, 'local', scales=(16.0, 64.0)):
            p16 = [u for u in nfa.tests(xs, (0, W), 0.5, 'local', scales=(16.0,)) if u.seed == t.seed][0].p
            p64 = [u for u in nfa.tests(xs, (0, W), 0.5, 'local', scales=(64.0,)) if u.seed == t.seed][0].p
            self.assertAlmostEqual(t.p, max(p16, p64), places=14)

    def test_dense_region_is_mostly_not_an_alignment(self):
        # 12 edges spread over 16 px (a column of 12 elements jittered by +-8) on a page of 40:
        # measured over 20 seeds, uniform 15 false lines, local 4.
        false_u = false_l = 0
        for seed in range(20):
            xs = page(seed, n=40, dense=(300, 316, 12))
            false_u += len(nfa.lines_nfa(xs, (0, W), null='uniform'))
            false_l += len(nfa.lines_nfa(xs, (0, W), null='local'))
        self.assertGreaterEqual(false_u, 10)
        self.assertLessEqual(false_l * 3, false_u)

    def test_known_limit_cluster_as_wide_as_the_smallest_scale(self):
        # A documented limit, not a goal: 40 edges crammed into 16 px are twice as dense as the
        # 32 px window around them, so the smallest scale (16) still sees an excess (measured: 34
        # false lines over 20 seeds, uniform 135). The development analysis shows the same with
        # +-4 px jitter. Kept as a regression record of the limit.
        false_l = sum(len(nfa.lines_nfa(page(seed, n=40, dense=(300, 316, 40)), (0, W), null='local'))
                      for seed in range(20))
        self.assertGreater(false_l, 10)

    def test_a_real_line_in_a_sparse_region_is_found(self):
        for seed in range(10):
            xs = page(seed, line_at=((640.5, 6),))
            found = nfa.lines_nfa(xs, (0, W), null='local')
            self.assertTrue(any(abs(l.centre - 640.5) <= 0.5 and l.k >= 6 for l in found))

    def test_scales_must_exceed_tol(self):
        with self.assertRaises(ValueError):
            nfa.tests([1.0, 1.0, 1.0], (0, W), 0.5, 'local', scales=(0.5,))
        with self.assertRaises(ValueError):
            nfa.tests([1.0, 1.0, 1300.0], (0, W))


class Multiplicity(unittest.TestCase):
    def test_bh_by_hand(self):
        p = [0.001, 0.008, 0.039, 0.041, 0.042, 0.06, 0.074, 0.205, 0.212, 0.216]
        # m = 10, q = 0.05: thresholds 0.005, 0.01, 0.015, 0.02, 0.025, ...; largest i with p(i) <= i q / m is 2
        self.assertEqual(list(np.nonzero(nfa.bh_mask(p, 0.05))[0]), [0, 1])
        self.assertLessEqual(nfa.bh_mask(p, 0.05, 'by').sum(), nfa.bh_mask(p, 0.05).sum())

    def test_untested_seeds_count_as_hypotheses(self):
        xs = page(1, line_at=((200.0, 3),))
        ts = nfa.tests(xs, (0, W))
        few = nfa.lines_fdr([ts], [len(ts)], 0.05)[0]
        full = nfa.lines_fdr([ts], [len(xs)], 0.05)[0]
        self.assertGreaterEqual(len(few), len(full))
        with self.assertRaises(ValueError):
            nfa.lines_fdr([ts], [0], 0.05)


def rows_from(spec):
    """Rows (x, r, dir) from (start_edge, width, dir)."""
    out = []
    for e, w, d in spec:
        out.append(dict(x=e - w if d == 'rtl' else e, r=e if d == 'rtl' else e + w, y=0, b=10, dir=d))
    return out


class ArabicLatinAndMirror(unittest.TestCase):
    """Synthetic page layouts: one Latin LTR, two Arabic RTL, two bidi (each LTR has its RTL mirror)."""

    def layouts(self):
        rng = random.Random(11)

        def col(e, k, d, w=200.0):
            return [(e, w, d)] * k

        latin = col(80.0, 6, 'ltr') + col(400.0, 4, 'ltr') + [(round(rng.uniform(100, 1100) * 4) / 4, 120.0, 'ltr') for _ in range(30)]
        arabic1 = col(1200.0, 6, 'rtl') + col(880.0, 4, 'rtl') + [(round(rng.uniform(200, 1200) * 4) / 4, 120.0, 'rtl') for _ in range(30)]
        arabic2 = col(1180.25, 5, 'rtl') + col(1180.75, 2, 'rtl') + [(round(rng.uniform(300, 1200) * 4) / 4, 90.0, 'rtl') for _ in range(40)]
        bidi1 = col(1200.0, 5, 'rtl') + col(80.0, 4, 'ltr') + [(round(rng.uniform(200, 1100) * 4) / 4, 100.0, rng.choice(('ltr', 'rtl'))) for _ in range(30)]
        bidi2 = col(640.0, 3, 'rtl') + col(640.0, 3, 'ltr') + [(round(rng.uniform(200, 1100) * 4) / 4, 100.0, rng.choice(('ltr', 'rtl'))) for _ in range(30)]
        return dict(latin=rows_from(latin), arabic1=rows_from(arabic1), arabic2=rows_from(arabic2),
                    bidi1=rows_from(bidi1), bidi2=rows_from(bidi2))

    def test_counts(self):
        L = self.layouts()
        self.assertGreaterEqual(sum(k.startswith(('arabic', 'bidi')) for k in L), sum(k.startswith('latin') for k in L))

    def test_mirror_start_edges(self):
        for rows in self.layouts().values():
            a = edges.start_edges(rows, W); b = edges.start_edges(edges.mirror_rows(rows, W), W)
            self.assertEqual([i for i, _ in a], [i for i, _ in b])
            for (_, ea), (_, eb) in zip(a, b):
                self.assertEqual(eb, W - ea)

    def test_invariance_mirror_translate_zoom(self):
        for name, rows in self.layouts().items():
            se = edges.start_edges(rows, W)
            ids = [i for i, _ in se]; xs = [e for _, e in se]
            mx = [e for _, e in edges.start_edges(edges.mirror_rows(rows, W), W)]
            for null in ('uniform', 'local'):
                base = members(nfa.lines_nfa(xs, (0, W), null=null, ids=ids))
                self.assertTrue(base or null == 'local', name)
                self.assertEqual(base, members(nfa.lines_nfa(mx, (0, W), null=null, ids=ids)), (name, null, 'mirror'))
                self.assertEqual(base, members(nfa.lines_nfa([x + 333 for x in xs], (333, W + 333), null=null, ids=ids)),
                                 (name, null, 'translate'))
                self.assertEqual(base, members(nfa.lines_nfa([2 * x for x in xs], (0, 2 * W), tol=1.0, null=null,
                                                             scales=tuple(2 * h for h in nfa.DEFAULT_SCALES), ids=ids)),
                                 (name, null, 'zoom'))
                ts = nfa.tests(xs, (0, W), null=null, ids=ids)
                tm = nfa.tests(mx, (0, W), null=null, ids=ids)
                self.assertEqual(sorted((sorted(t.members), round(t.p, 15)) for t in ts),
                                 sorted((sorted(t.members), round(t.p, 15)) for t in tm))

    def test_arabic_columns_found(self):
        L = self.layouts()
        for name in ('arabic1', 'bidi1'):
            se = edges.start_edges(L[name], W)
            found = nfa.lines_nfa([e for _, e in se], (0, W), null='local', ids=[i for i, _ in se])
            self.assertTrue(any(abs(l.centre - 1200.0) < 0.5 and l.k >= 5 for l in found), name)


if __name__ == '__main__':
    unittest.main()
