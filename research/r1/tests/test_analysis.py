"""The analysis, tested on simulation only (synthetic observers; no human data exists)."""
import copy
import json
import tempfile
import unittest
from pathlib import Path

import numpy as np

from r1 import analysis as A
from r1 import protocol as P
from r1 import simulate as S

R1 = Path(__file__).resolve().parents[1]
CELLS = A.Cells()
FIXTURE = R1 / "tests" / "fixtures" / "app-simulated-session.json"


def exact(target, bias=0.0, bar=0.0):
    """A noiseless participant whose PSE is a target's prediction (plus a constant)."""
    return A.participant_measures(CELLS.pred[target] + bias, bar, CELLS)


class Measures(unittest.TestCase):
    def test_exact_targets(self):
        for t, slope in (("ink", 1.0), ("band", 0.0), ("box", 0.0)):
            m = exact(t)
            self.assertAlmostEqual(m["rmse"][t], 0.0, places=12, msg=t)
            self.assertAlmostEqual(m["slope"], slope, places=9, msg=t)
            self.assertEqual(min(A.TARGETS, key=lambda x: m["rmse"][x]), t)

    def test_bias_correction_removes_a_shared_offset(self):
        m = exact("band", bias=1.3, bar=1.3)
        self.assertAlmostEqual(m["rmse_corrected"]["band"], 0.0, places=12)
        self.assertGreater(m["rmse"]["band"], 1.2)

    def test_masked_cells_are_left_out(self):
        pse = CELLS.pred["ink"].copy()
        pse[0] = 50.0
        valid = np.ones(len(pse), bool)
        valid[0] = False
        m = A.participant_measures(pse, 0.0, CELLS, valid)
        self.assertEqual(m["cells"], len(pse) - 1)
        self.assertAlmostEqual(m["rmse"]["ink"], 0.0, places=12)


def population(target, n=24, seed=0, **kw):
    rng = np.random.default_rng(seed)
    out = []
    for _ in range(n):
        noise = rng.normal(0, kw.get("noise", 0.4), len(CELLS.arabic))
        bias = rng.normal(kw.get("bias", 0.0), 0.3)
        if isinstance(target, dict):
            base = sum(w * CELLS.pred[t] for t, w in target.items())
        else:
            base = CELLS.pred[target]
        out.append(A.participant_measures(base + noise + bias, bias + kw.get("bar_bias", 0.0), CELLS))
    return out


class Decision(unittest.TestCase):
    def test_each_pure_truth_is_recognised(self):
        for t, outcome in (("ink", "ink-default"), ("band", "band-default"), ("box", "box-best")):
            d = A.decide(population(t))
            self.assertEqual(d["outcome"], outcome, t)
            self.assertEqual(d["best"], t)

    def test_halfway_is_not_a_default(self):
        for mix in ({"ink": .5, "band": .5}, {"ink": .5, "box": .5}):
            d = A.decide(population(mix))
            self.assertNotIn(d["outcome"], ("ink-default", "band-default", "box-best"), mix)

    def test_too_few_participants(self):
        self.assertEqual(A.decide(population("ink", n=12))["outcome"], "insufficient")
        self.assertEqual(A.decide([])["outcome"], "insufficient")

    def test_bar_specific_bias_makes_it_conditional_not_a_flip(self):
        # the bar alone seen 3 px low: bias correction breaks; the rule must not default
        d = A.decide(population("band", bar_bias=3.0))
        self.assertNotIn(d["outcome"], ("ink-default", "box-best"))

    def test_identical_measures_are_equivalent_or_inconclusive(self):
        m = exact("ink")
        same = copy.deepcopy(m)
        same["rmse"] = {t: 1.0 for t in m["rmse"]}
        same["rmse_corrected"] = {t: 1.0 for t in m["rmse"]}
        for f in same["rmse_by_font"]:
            same["rmse_by_font"][f] = {t: 1.0 for t in m["rmse"]}
        rng = np.random.default_rng(3)
        ms = []
        for _ in range(24):
            x = copy.deepcopy(same)
            for t in A.TARGETS:
                x["rmse"][t] += rng.normal(0, 0.05)
            ms.append(x)
        self.assertEqual(A.decide(ms)["outcome"], "equivalent")


class Sessions(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.tmp = tempfile.TemporaryDirectory()
        rng = np.random.default_rng(42)
        sc = next(s for s in S.SCENARIOS if s.name == "ink")
        cls.paths = []
        for i in range(20):
            s = S.synthetic_session(sc, CELLS, rng, f"SIM{i:05d}", trials_per_cell=16)
            p = Path(cls.tmp.name) / f"r1-{s['participant']['code']}.json"
            p.write_text(json.dumps(s), encoding="utf-8")
            cls.paths.append(p)

    @classmethod
    def tearDownClass(cls):
        cls.tmp.cleanup()

    def test_end_to_end_on_synthetic_sessions(self):
        res = A.analyse_sessions(self.paths, CELLS)
        self.assertTrue(res["simulation"])
        self.assertIn("SIMULATION", res["label"])
        self.assertEqual(res["app_estimate_mismatches"], 0)
        self.assertEqual(res["included"], 20)
        self.assertEqual(res["decision"]["best"], "ink")
        self.assertEqual(res["decision"]["outcome"], "ink-default")

    def test_command_line_writes_full_and_summary(self):
        out = Path(self.tmp.name) / "results"
        self.assertEqual(A.main([str(p) for p in self.paths] + ["--out", str(out)]), 0)
        full = json.loads((out / "results.json").read_text(encoding="utf-8"))
        summary = (out / "summary.json").read_text(encoding="utf-8")
        self.assertEqual(len(full["participants"]), len(self.paths))
        self.assertTrue(json.loads(summary)["simulation"])
        for p in full["participants"]:
            self.assertNotIn(p["code"], summary)          # aggregates only: no participant code

    def test_refuses_to_mix_simulation_and_human(self):
        s = json.loads(self.paths[0].read_text(encoding="utf-8"))
        s["simulation"] = False
        s["participant"]["code"] = "HUMANXXX"
        p = Path(self.tmp.name) / "mixed.json"
        p.write_text(json.dumps(s), encoding="utf-8")
        with self.assertRaises(A.SessionError):
            A.analyse_sessions([self.paths[1], p], CELLS)

    def test_refuses_other_stimuli(self):
        s = json.loads(self.paths[0].read_text(encoding="utf-8"))
        s["app"]["stimuli_sha256"] = "0" * 64
        p = Path(self.tmp.name) / "other.json"
        p.write_text(json.dumps(s), encoding="utf-8")
        with self.assertRaises(A.SessionError):
            A.load_session(p, CELLS)

    def test_exclusions(self):
        s = A.load_session(self.paths[0], CELLS)
        post = A.cell_posteriors(s, CELLS)
        self.assertEqual(A.exclusions(s, post, CELLS), [])
        bad = copy.deepcopy(s)
        for t in bad["trials"]:
            if t["kind"] == "catch":
                t["response"] = "down" if t["sign"] < 0 else "up"
        self.assertIn("attention", A.exclusions(bad, post, CELLS))
        bad = copy.deepcopy(s)
        bad["trials"] = bad["trials"][: len(bad["trials"]) // 2]
        self.assertIn("incomplete", A.exclusions(bad, post, CELLS))
        bad = copy.deepcopy(s)
        for t in bad["trials"]:
            t["response"] = "up"
        self.assertIn("one-key", A.exclusions(bad, post, CELLS))
        bad = copy.deepcopy(s)
        bad["participant"]["arabic"] = "other"
        self.assertIn("not-eligible-arabic", A.exclusions(bad, post, CELLS))
        bad = copy.deepcopy(s)
        for t in bad["trials"]:
            t["rt_ms"] = 150
        self.assertIn("too-fast", A.exclusions(bad, post, CELLS))
        human = copy.deepcopy(s)
        human["simulation"] = False
        human["device"]["dpr"] = 1.5
        self.assertIn("device-dpr", A.exclusions(human, post, CELLS))

    def test_a_tampered_stimulus_is_rejected(self):
        s = json.loads(self.paths[0].read_text(encoding="utf-8"))
        t = next(t for t in s["trials"] if t["kind"] == "quest")
        t["e"] += 1.0
        p = Path(self.tmp.name) / "tampered.json"
        p.write_text(json.dumps(s), encoding="utf-8")
        with self.assertRaises(A.SessionError):
            A.cell_posteriors(A.load_session(p, CELLS), CELLS)


@unittest.skipUnless(FIXTURE.exists(), "no app fixture yet (written by the app's e2e test)")
class AppFixture(unittest.TestCase):
    """The app's own export, from a simulated session in headless Chromium: the analysis reads it,
    and recomputes the app's QUEST+ estimates from the raw trials (two implementations)."""

    def test_reads_and_agrees_with_the_app(self):
        s = A.load_session(FIXTURE, CELLS)
        self.assertTrue(s["simulation"])
        post = A.cell_posteriors(s, CELLS)
        for cid, v in post.items():
            self.assertIsNotNone(v["app_mismatch"], cid)
            self.assertLess(v["app_mismatch"], 1e-9, cid)
            self.assertAlmostEqual(s["estimates"][cid]["pse_e"], v["pse_e"], delta=1e-9)

    def test_export_has_no_full_user_agent(self):
        text = FIXTURE.read_text(encoding="utf-8")
        self.assertNotIn("Mozilla/", text)


if __name__ == "__main__":
    unittest.main()
