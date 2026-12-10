"""QUEST+ reference, its batched form, the normal CDF, and the golden vectors for the app's port."""
import json
import unittest
from pathlib import Path

import numpy as np
from scipy.special import ndtr

from r1 import golden
from r1 import questplus as qp
from r1.normal import cdf

R1 = Path(__file__).resolve().parents[1]


class NormalCdf(unittest.TestCase):
    def test_matches_scipy(self):
        xs = np.linspace(-37, 37, 74001)
        ours = np.array([cdf(float(x)) for x in xs])
        ref = ndtr(xs)
        self.assertLess(np.max(np.abs(ours - ref)), 1e-15)
        neg = xs < -1
        # relative accuracy in the tail (what matters here is the absolute error above)
        self.assertLess(np.max(np.abs(ours[neg] - ref[neg]) / ref[neg]), 1e-8)

    def test_symmetry_and_limits(self):
        for x in (0.0, 0.3, 1.7, 6.9, 7.2, 20.0):
            self.assertAlmostEqual(cdf(x) + cdf(-x), 1.0, places=15)
        self.assertEqual(cdf(0.0), 0.5)
        self.assertEqual(cdf(-40.0), 0.0)
        self.assertEqual(cdf(40.0), 1.0)


class Grid(unittest.TestCase):
    def test_shape_and_literals(self):
        self.assertEqual(qp.N_STIM, 65)
        self.assertEqual(qp.N_THETA, 161 * 13 * 3)
        self.assertEqual(qp.STIMULI[0], -8.0)
        self.assertEqual(qp.STIMULI[-1], 8.0)
        self.assertEqual(qp.MUS[80], 0.0)
        self.assertTrue(np.all(np.diff(qp.SIGMAS) > 0))
        # theta order: (i * 13 + k) * 3 + l
        i, k, l = 17, 5, 2
        t = (i * 13 + k) * 3 + l
        self.assertEqual((qp.PARAM_MU[t], qp.PARAM_SIGMA[t], qp.PARAM_LAMBDA[t]),
                         (qp.MUS[i], qp.SIGMAS[k], qp.LAMBDAS[l]))

    def test_likelihood_is_a_probability_and_monotone_in_u(self):
        self.assertTrue(np.all((qp.L_DOWN >= 0) & (qp.L_DOWN <= 1)))
        self.assertTrue(np.all(np.diff(qp.L_DOWN, axis=0) >= 0))

    def test_index_of(self):
        for j in (0, 13, 64):
            self.assertEqual(qp.index_of(float(qp.STIMULI[j])), j)
        with self.assertRaises(ValueError):
            qp.index_of(0.1)


class Staircase(unittest.TestCase):
    def run_observer(self, mu, sigma, lam, n, seed):
        rng = np.random.default_rng(seed)
        q, seq = qp.QuestPlus(), []
        for _ in range(n):
            j = q.next_index()
            d = rng.random() < qp.p_down(qp.STIMULI[j], mu, sigma, lam)
            q.update(j, "down" if d else "up")
            seq.append((j, "down" if d else "up"))
        return q, seq

    def test_batch_chooses_the_same_stimuli(self):
        observers = [(1.3, 0.9, 0.02), (-4.0, 2.0, 0.05), (0.2, 0.3, 0.0), (6.0, 1.0, 0.0)]
        seqs = [self.run_observer(*o, 24, s)[1] for s, o in enumerate(observers)]
        b = qp.Batch(len(seqs))
        for t in range(24):
            idx = b.next_indices()
            self.assertEqual([int(i) for i in idx], [s[t][0] for s in seqs], f"trial {t}")
            b.update(idx, np.array([s[t][1] == "down" for s in seqs]))

    def test_posterior_from_trials_is_the_running_posterior(self):
        q, seq = self.run_observer(-1.1, 1.2, 0.02, 20, 9)
        np.testing.assert_allclose(qp.posterior_from_trials(seq), q.post, rtol=0, atol=1e-15)

    def test_converges_near_the_true_pse(self):
        errs = []
        for s in range(40):
            mu = (s % 9) - 4.0
            q, _ = self.run_observer(mu, 1.0, 0.02, 30, 100 + s)
            errs.append(q.estimate()["mu_mean"] - mu)
        errs = np.array(errs)
        self.assertLess(abs(errs.mean()), 0.15)
        self.assertLess(np.sqrt(np.mean(errs ** 2)), 0.5)

    def test_bad_response(self):
        with self.assertRaises(ValueError):
            qp.QuestPlus().update(0, "left")


class Golden(unittest.TestCase):
    def test_golden_vectors_are_current(self):
        self.assertEqual((R1 / "golden" / "questplus-vectors.json").read_text(encoding="utf-8"), golden.text())

    def test_golden_sequences_replay(self):
        g = json.loads((R1 / "golden" / "questplus-vectors.json").read_text(encoding="utf-8"))
        for s in g["sequences"]:
            q = qp.QuestPlus()
            for step in s["steps"]:
                self.assertEqual(q.next_index(), step["index"], s["name"])
                q.update(step["index"], step["response"])
                self.assertAlmostEqual(q.estimate()["mu_mean"], step["mu_mean"], delta=1e-12)


if __name__ == "__main__":
    unittest.main()
