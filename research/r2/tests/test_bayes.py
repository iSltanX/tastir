"""Unit tests for the rounding-aware Bayes factor (tastir_r2.bayes)."""
import math
import sys
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
import numpy as np  # noqa: E402
from scipy.special import ndtr  # noqa: E402

from tastir_r2 import bayes  # noqa: E402
from tastir_r2 import lattice_b as B  # noqa: E402

GEOMETRIC_INT = [round(16 * 1.25 ** k) for k in range(-2, 6)]        # 10 13 16 20 25 31 39 49
GEOMETRIC_EXACT = [16 * 1.25 ** k for k in range(-2, 6)]


class PointModelIsStudyB(unittest.TestCase):
    """With no rounding cells the new factor is Study B's factor, number for number."""

    def test_type_scale(self):
        for v in (GEOMETRIC_EXACT, [12, 14, 16, 20, 24], [11, 12, 14, 16, 22, 24, 28, 32, 36, 45, 57],
                  [13.5, 17.2, 21.9, 27.4]):
            old = B.type_scale(v); new = bayes.type_scale(v, rounding=None)
            self.assertAlmostEqual(old['log10_bf'], new['log10_bf'], places=9)
            self.assertAlmostEqual(old['ratio_map'], new['ratio_map'], places=9)
            np.testing.assert_allclose(old['outlier_prob'], new['outlier_prob'], rtol=1e-7, atol=1e-12)

    def test_spacing_and_grid(self):
        gaps = [8.3, 16.1, 24.0, 8.0, 32.2, 15.9]
        self.assertAlmostEqual(B.spacing_unit(gaps)['log10_bf'], bayes.spacing_unit(gaps, rounding=None)['log10_bf'], places=6)
        edges = [24.0, 104.3, 184.1, 264.0, 344.2, 504.0]
        self.assertAlmostEqual(B.grid_pitch(edges)['log10_bf'], bayes.grid_pitch(edges, rounding=None)['log10_bf'], places=6)


class Likelihood(unittest.TestCase):
    def brute(self, l, u, s, pi, p, a):
        """(1 - pi) / |I| * integral over I of p * sum_k N(y; a + k p, s^2) dy + pi, by quadrature."""
        y = np.linspace(l, u, 200001)
        k = np.arange(math.floor((l - a) / p) - 20, math.ceil((u - a) / p) + 21)
        c = p * np.exp(-0.5 * ((y[:, None] - a - k[None, :] * p) / s) ** 2).sum(axis=1) / (s * math.sqrt(2 * math.pi))
        return (1 - pi) * np.trapezoid(c, y) / (u - l) + pi

    def test_cell_formula_matches_quadrature(self):
        rng = np.random.default_rng(7)
        for _ in range(40):
            p = rng.uniform(0.05, 3.0); a = rng.uniform(0, p); s = rng.uniform(0.01, 0.6) * p
            l = rng.uniform(-5, 5); u = l + rng.uniform(0.01, 4.0) * p
            K = bayes._n_shifts(np.array([s]), p)
            got = bayes._lr(np.array([l]), np.array([u]), np.array([s]), 0.1, np.array([p]), np.array([a]), K)[0, 0]
            self.assertAlmostEqual(got, self.brute(l, u, s, 0.1, p, a), places=6)

    def test_tooth_count_is_exact_without_noise(self):
        # sigma -> 0: the mass is the number of teeth inside the cell
        p, a, s = 2.0, 0.0, 1e-6
        for l, u, teeth in ((0.5, 1.5, 0), (1.5, 2.5, 1), (-0.5, 4.5, 3), (3.1, 9.9, 3)):
            lr = bayes._lr(np.array([l]), np.array([u]), np.array([s]), 0.0, np.array([p]), np.array([a]), 2)[0, 0]
            self.assertAlmostEqual(lr, p * teeth / (u - l), places=6)

    def test_cell_wider_than_period_is_uninformative(self):
        # every lattice finer than the rounding cell fits it equally: LR -> 1, no evidence either way
        for p in (0.05, 0.1, 0.2):
            lr = bayes._lr(np.array([10.0]), np.array([11.0]), np.array([0.01]), 0.1, np.array([p]), np.array([0.013]), 64)[0, 0]
            self.assertAlmostEqual(lr, 1.0, delta=0.02)

    def test_narrow_cell_tends_to_point(self):
        v = GEOMETRIC_EXACT
        lo = np.log(np.array(v)) - 1e-7; hi = np.log(np.array(v)) + 1e-7
        cell = bayes.evidence(lo, hi, 0.12 / np.array(v), (math.log(1.05), math.log(1.7)))['log10_bf']
        point = bayes.type_scale(v, rounding=None)['log10_bf']
        self.assertAlmostEqual(cell, point, places=3)


class Mixture(unittest.TestCase):
    """rounding_mix = rho: a value on a grid is its rounding cell with probability rho, exact otherwise."""

    def test_rho_one_is_the_cell_model(self):
        v = GEOMETRIC_INT
        self.assertAlmostEqual(bayes.type_scale(v, rounding_mix=1.0)['log10_bf'], bayes.type_scale(v)['log10_bf'], places=9)

    def test_rho_zero_is_study_b(self):
        v = [12, 14, 16, 20, 24, 30]
        self.assertAlmostEqual(bayes.type_scale(v, rounding_mix=0.0)['log10_bf'], B.type_scale(v)['log10_bf'], places=9)

    def test_mixture_lr_is_the_mixture(self):
        p, a = np.array([0.2]), np.array([0.05]); s = np.array([0.01])
        lo, hi, x = np.array([2.0]), np.array([2.1]), np.array([2.05])
        cell = bayes._lr(lo, hi, s, 0.1, p, a, 3)[0, 0]
        point = bayes._lr(x, x, s, 0.1, p, a, 3)[0, 0]
        for rho in (0.0, 0.3, 0.5, 1.0):
            mix = bayes._lr(lo, hi, s, 0.1, p, a, 3, x, np.array([rho]))[0, 0]
            self.assertAlmostEqual(mix, rho * cell + (1 - rho) * point, places=12)

    def test_off_grid_values_stay_points(self):
        v = [13.1, 16.4, 20.3, 25.9, 31.7]
        self.assertAlmostEqual(bayes.type_scale(v, rounding_mix=0.5)['log10_bf'], B.type_scale(v)['log10_bf'], places=9)


class Cells(unittest.TestCase):
    def test_rounding_cells(self):
        lo, hi, q = bayes.rounding_cells([16, 16.5, 16.25, 13.3333])
        np.testing.assert_allclose(lo, [15.5, 16.25, 16.25, 13.3333])
        np.testing.assert_allclose(hi, [16.5, 16.75, 16.25, 13.3333])
        np.testing.assert_allclose(q, [1.0, 0.5, 0.0, 0.0])
        lo, hi, q = bayes.rounding_cells([16, 20], None)
        np.testing.assert_allclose(lo, hi)

    def test_errors(self):
        with self.assertRaises(ValueError):
            bayes.evidence([1.0], [0.5], 0.1, (1, 2))
        with self.assertRaises(ValueError):
            bayes.type_scale([])


class Behaviour(unittest.TestCase):
    """Smoke tests of direction, not calibration (calibration is the development analysis' job)."""

    def test_rounded_geometric_ramp_found_with_its_ratio(self):
        r = bayes.type_scale(GEOMETRIC_INT)
        self.assertGreaterEqual(r['log10_bf'], bayes.ACCEPT_LOG10_BF)
        self.assertAlmostEqual(r['ratio_map'], 1.25, delta=0.02)

    def test_rounding_error_is_not_a_miss(self):
        # A size shipped as 31 px whose lattice tooth is at 31.45 px: the point model (sigma 0.12 px)
        # reads 0.45 px as a 3.75-sigma miss; the cell model sees the tooth inside the cell [30.5, 31.5].
        # (Whether this raises recall at a fixed false-positive rate is the development analysis'
        # question, not a unit test's: a cell also carries less evidence than a sharp point.)
        p = math.log(1.25); s = np.array([0.12 / 31])
        a = np.array([math.log(31.45) % p])
        point = bayes._lr(np.array([math.log(31)]), np.array([math.log(31)]), s, 0.1, np.array([p]), a, 3)[0, 0]
        cell = bayes._lr(np.array([math.log(30.5)]), np.array([math.log(31.5)]), s, 0.1, np.array([p]), a, 3)[0, 0]
        centred = bayes._lr(np.array([math.log(30.5)]), np.array([math.log(31.5)]), s, 0.1, np.array([p]),
                            np.array([math.log(31.0) % p]), 3)[0, 0]
        self.assertLess(point, 0.2)                     # about pi: an outlier
        # inside the cell, 0.05 px from its edge (0.4 sigma): about two thirds of the tooth's noise
        # mass falls in the cell, so about 2/3 of the credit of a centred tooth (6.3); not an outlier
        self.assertGreater(cell, 3.0)
        self.assertGreater(cell, 0.5 * centred)


def dense_log10_bf(lo, hi, sigma, p_range, n_p=1200, n_a=600, pi=0.1):
    """Reference integral on a dense uniform (ln p, phase) grid, no refinement windows."""
    from scipy.special import logsumexp
    a, b = math.log(p_range[0]), math.log(p_range[1])
    lnp = a + (np.arange(n_p) + 0.5) * (b - a) / n_p
    frac = (np.arange(n_a) + 0.5) / n_a
    lo = np.asarray(lo, float); hi = np.asarray(hi, float); s = np.asarray(sigma, float)
    ll = bayes._loglik(lo, hi, s, np.ones_like(lo), pi, lnp, frac, bayes._n_shifts(s, p_range[0]))
    return (logsumexp(ll) - math.log(ll.size)) / math.log(10)


class Invariance(unittest.TestCase):
    """Scale (zoom), translation (phase) and RTL mirror.

    The *model* is exactly invariant: a zoom by s shifts every log size by ln s, and the phase prior
    is uniform. Study B's integrator (kept, so that old and new differ only in the likelihood) is
    not: its phase is anchored at 0, so a shift changes how much of a sharp, tilted posterior ridge
    its refinement windows catch. Measured on the exact 1.25 ramp (n = 8, log10 BF about 5.26 by a
    6000 x 3000 grid at every zoom): the default integrator returns 5.37 / 5.37 / 5.37 / 5.46 at
    zoom 1 / 1.5 / 2 / 0.75. So the default-integrator tests allow 0.15, and the model itself is
    tested on a dense grid to 1e-3.
    """
    TOL = 0.05
    TOL_INTEGRATOR = 0.15

    def test_type_scale_zoom_default_integrator(self):
        for v in (GEOMETRIC_EXACT, [13.1, 16.4, 20.3, 25.9, 31.7]):
            base = bayes.type_scale(v, rounding=None)
            for s in (1.5, 2.0, 0.75):
                z = bayes.type_scale([x * s for x in v], abs_sigma_px=0.12 * s, rounding=None)
                self.assertAlmostEqual(base['log10_bf'], z['log10_bf'], delta=self.TOL_INTEGRATOR)
                self.assertAlmostEqual(base['ratio_map'], z['ratio_map'], delta=0.005)

    def test_type_scale_zoom_dense_reference(self):
        rng = (1.05, 1.7)
        for v in ([13.1, 16.4, 20.3, 25.9, 31.7], [float(x) for x in GEOMETRIC_INT]):
            v = np.array(v)
            lo, hi, _ = bayes.rounding_cells(v)
            base = dense_log10_bf(np.log(lo), np.log(hi), 0.12 / v, rng)
            for s in (1.5, 0.75):
                z = dense_log10_bf(np.log(lo * s), np.log(hi * s), 0.12 / v, rng)
                self.assertAlmostEqual(base, z, delta=1e-3)

    def test_type_scale_zoom_with_cells(self):
        # zoom by s moves the rounding grid to s: give the cells explicitly
        v = np.array(GEOMETRIC_INT, float)
        base = bayes.evidence(np.log(v - 0.5), np.log(v + 0.5), 0.12 / v, (math.log(1.05), math.log(1.7)))['log10_bf']
        for s in (2.0, 1.5):
            w = v * s
            z = bayes.evidence(np.log(w - 0.5 * s), np.log(w + 0.5 * s), 0.12 * s / w, (math.log(1.05), math.log(1.7)))['log10_bf']
            self.assertAlmostEqual(base, z, delta=self.TOL_INTEGRATOR)

    def test_grid_translation_mirror_zoom(self):
        W = 1280.0
        for edges in ([24.0, 104.0, 184.0, 264.0, 424.0, 504.0, 664.0],          # whole px: cells
                      [31.5, 111.5, 191.5, 351.5, 431.5],                         # half px: cells
                      [40.3, 120.1, 200.4, 280.2, 440.3]):                         # points
            base = bayes.grid_pitch(edges)
            moved = bayes.grid_pitch([e + 37 for e in edges])
            mirrored = bayes.grid_pitch(sorted(W - e for e in edges))
            zoomed = bayes.grid_pitch([2 * e for e in edges], sigma_px=1.0, pitch_range=(48, 800),
                                      rounding=tuple(2 * q for q in bayes.DEFAULT_ROUNDING))
            for other in (moved, mirrored, zoomed):
                self.assertAlmostEqual(base['log10_bf'], other['log10_bf'], delta=self.TOL)

    def test_spacing_zoom(self):
        gaps = [8.0, 16.0, 24.0, 8.0, 32.0, 16.0, 40.0]
        base = bayes.spacing_unit(gaps)
        z = bayes.spacing_unit([2 * g for g in gaps], sigma_px=1.0, unit_range=(4, 128),
                               rounding=tuple(2 * q for q in bayes.DEFAULT_ROUNDING))
        self.assertAlmostEqual(base['log10_bf'], z['log10_bf'], places=6)
        self.assertAlmostEqual(2 * base['p_map'], z['p_map'], places=6)


class ArabicAndLatinCases(unittest.TestCase):
    """Type sizes carry no direction; grids do. Arabic and bidi page layouts, each LTR with its mirror.

    The cases are synthetic page edges (not measured pages): a Latin LTR page, an Arabic RTL page
    (start edge = right edge), and two bidi pages (an RTL page with an embedded LTR block, and the
    reverse). The factor must give the same answer on each layout and on its RTL mirror.
    """
    W = 1280.0
    # start edges, as the probe reports them: left edge for ltr elements, right edge for rtl ones
    LATIN = [80.0, 80.0, 160.0, 240.0, 400.0, 480.0, 640.0]
    ARABIC = [1200.0, 1200.0, 1120.0, 1040.0, 880.0, 800.0, 640.0]
    BIDI_RTL_WITH_LTR = [1200.0, 1120.0, 1040.0, 160.0, 240.0, 880.0]
    BIDI_LTR_WITH_RTL = [80.0, 160.0, 1120.0, 1040.0, 400.0, 480.0]

    def test_each_layout_and_its_mirror(self):
        for edges in (self.LATIN, self.ARABIC, self.BIDI_RTL_WITH_LTR, self.BIDI_LTR_WITH_RTL):
            a = bayes.grid_pitch(edges); b = bayes.grid_pitch([self.W - e for e in edges])
            self.assertAlmostEqual(a['log10_bf'], b['log10_bf'], delta=0.05)
            self.assertAlmostEqual(a['p_map'], b['p_map'], delta=0.5)

    def test_arabic_is_the_mirror_of_latin(self):
        self.assertEqual(sorted(self.W - e for e in self.LATIN), sorted(self.ARABIC))
        self.assertAlmostEqual(bayes.grid_pitch(self.LATIN)['log10_bf'], bayes.grid_pitch(self.ARABIC)['log10_bf'], delta=0.05)


if __name__ == '__main__':
    unittest.main()
