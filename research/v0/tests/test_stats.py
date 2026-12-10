"""Statistics against hand-checked values (research/v0/tastir_v0/stats.py)."""

import os
import sys
import unittest

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))

from tastir_v0 import stats  # noqa: E402


class Wilson(unittest.TestCase):
    def test_adr_0008_numbers(self):
        # ADR-0008: 18/20 true alarms give a Wilson lower bound of 69.9 %, and reaching 0.90 needs
        # about 35 true alarms without an error.
        self.assertAlmostEqual(stats.wilson(18, 20)[0], 0.6990, places=4)
        self.assertEqual(stats.min_n_zero_errors(0.90), 35)
        self.assertGreaterEqual(stats.wilson(35, 35)[0], 0.90)
        self.assertLess(stats.wilson(34, 34)[0], 0.90)

    def test_textbook_value(self):
        # Newcombe (1998), method 3, example 81/263: 0.2553 to 0.3662.
        lo, hi = stats.wilson(81, 263)
        self.assertAlmostEqual(lo, 0.2553, places=4)
        self.assertAlmostEqual(hi, 0.3662, places=4)

    def test_edges(self):
        self.assertEqual(stats.wilson(0, 0), (0.0, 1.0))
        self.assertEqual(stats.wilson(0, 10)[0], 0.0)
        self.assertAlmostEqual(stats.wilson(10, 10)[1], 1.0)
        with self.assertRaises(ValueError):
            stats.wilson(11, 10)

    def test_max_errors(self):
        self.assertEqual(stats.max_errors_for_lb(35, 0.90), 0)
        self.assertEqual(stats.max_errors_for_lb(100, 0.90), 4)
        self.assertIsNone(stats.max_errors_for_lb(20, 0.90))


class Clustering(unittest.TestCase):
    def test_icc_undefined_without_variance(self):
        self.assertIsNone(stats.icc_anova([[1, 1], [1, 1, 1]]))

    def test_perfect_clustering(self):
        groups = [[1, 1, 1, 1], [0, 0, 0, 0], [1, 1, 1, 1], [0, 0, 0, 0]]
        self.assertAlmostEqual(stats.icc_anova(groups), 1.0)
        # linearised: every cluster deviates by 2 from p*n = 2 -> v = 4/3*16/256, srs 0.25/16
        self.assertAlmostEqual(stats.linearization_deff(groups), 4.0 / 3.0 * 16 / 256 / (0.25 / 16))
        self.assertGreaterEqual(stats.design_effect(groups)["deff"], 4.0)

    def test_floor_when_everything_is_true(self):
        # 35/35 from one template: no variance, so only the floor speaks: 1 + 34*0.05 = 2.7.
        de = stats.design_effect([[1] * 35])
        self.assertAlmostEqual(de["deff"], 2.7)
        p = stats.clustered_proportion([[1] * 35])
        self.assertLess(p["wilson_eff"][0], 0.90)
        # 35/35 spread over 35 templates: no clustering, no penalty.
        q = stats.clustered_proportion([[1]] * 35)
        self.assertAlmostEqual(q["deff"], 1.0)
        self.assertGreaterEqual(q["wilson_eff"][0], 0.90)

    def test_one_error_does_not_swing_the_verdict(self):
        """Review finding: with the ANOVA ICC, 99/100 passed or failed depending on which template
        held the single error. The gate's design effect must not swing like that."""
        big_has_error = [[1] * 79 + [0]] + [[1] * 4 for _ in range(5)]
        small_has_error = [[1] * 80] + [[1] * 3 + [0]] + [[1] * 4 for _ in range(4)]
        a = stats.clustered_proportion(big_has_error)
        b = stats.clustered_proportion(small_has_error)
        self.assertAlmostEqual(a["p"], b["p"])
        self.assertLess(abs(a["deff"] - b["deff"]) / a["deff"], 0.25)
        self.assertEqual(a["wilson_eff"][0] >= 0.90, b["wilson_eff"][0] >= 0.90)

    def test_effective_interval_is_wider(self):
        groups = [[1] * 9 + [0], [1] * 10, [1] * 6 + [0] * 4, [1] * 10]
        p = stats.clustered_proportion(groups)
        self.assertEqual((p["k"], p["n"]), (35, 40))
        self.assertGreaterEqual(p["deff"], 1.0)
        self.assertLessEqual(p["wilson_eff"][0], p["wilson"][0] + 1e-12)

    def test_weights(self):
        # two strata, the first subsampled 1 in 4: the weighted p moves toward it
        groups = [[1, 1, 0, 0], [1, 1, 1, 1]]
        weights = [[4.0] * 4, [1.0] * 4]
        p = stats.clustered_proportion(groups, weights=weights)
        self.assertAlmostEqual(p["p"], (2 * 4 + 4) / (16 + 4))
        self.assertGreater(p["deff_weights"], 1.0)


class Kappa(unittest.TestCase):
    def test_textbook(self):
        # 50 items: 20 yes/yes, 5 yes/no, 10 no/yes, 15 no/no -> p_o 0.70, p_e 0.50, kappa 0.40.
        a = [True] * 20 + [True] * 5 + [False] * 10 + [False] * 15
        b = [True] * 20 + [False] * 5 + [True] * 10 + [False] * 15
        k = stats.cohen_kappa(a, b)
        self.assertAlmostEqual(k["p_o"], 0.70)
        self.assertAlmostEqual(k["p_e"], 0.50)
        self.assertAlmostEqual(k["kappa"], 0.40)
        self.assertAlmostEqual(k["pabak"], 0.40)

    def test_constant_labels(self):
        self.assertIsNone(stats.cohen_kappa([True] * 5, [True] * 5)["kappa"])

    def test_length_mismatch(self):
        with self.assertRaises(ValueError):
            stats.cohen_kappa([True], [True, False])


class Power(unittest.TestCase):
    def test_power_is_a_probability_and_monotone(self):
        crit = stats.lb_at_least(0.90)
        p1 = stats.power(100, 0.95, crit)
        p2 = stats.power(100, 0.97, crit)
        self.assertTrue(0.0 <= p1 <= p2 <= 1.0)
        self.assertAlmostEqual(sum(stats.binom_pmf(k, 50, 0.3) for k in range(51)), 1.0, places=12)


class Bootstrap(unittest.TestCase):
    def test_deterministic(self):
        clusters = {"a": [1, 0, 1], "b": [1, 1], "c": [0, 0, 1, 1]}
        f = lambda xs: sum(xs) / len(xs)  # noqa: E731
        r1 = stats.cluster_bootstrap(clusters, f, resamples=300, seed=7)
        r2 = stats.cluster_bootstrap(clusters, f, resamples=300, seed=7)
        self.assertEqual(r1, r2)
        lo, hi = r1["interval"]
        self.assertTrue(0.0 <= lo <= hi <= 1.0)


if __name__ == "__main__":
    unittest.main()
