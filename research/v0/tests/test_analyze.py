"""The analysis on SYNTHETIC data with known parameters: every verdict path is reached as designed.
These numbers test the code; they are not results (PREREGISTRATION §12)."""

import json
import os
import sys
import tempfile
import unittest
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parent))

from lutea_v0 import analyze, synthetic  # noqa: E402
from lutea_v0.common import read_json, write_json  # noqa: E402


class Synthetic(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.tmp = tempfile.TemporaryDirectory()
        cls.d = Path(cls.tmp.name)
        synthetic.generate(str(cls.d), "test-seed")
        cls.res = analyze.analyze(str(cls.d), str(cls.d / "sealed" / "key.json"),
                                  [str(cls.d / "labels-A.json"), str(cls.d / "labels-B.json")],
                                  consensus=str(cls.d / "consensus.json"))

    @classmethod
    def tearDownClass(cls):
        cls.tmp.cleanup()

    def test_marked_synthetic_everywhere(self):
        self.assertTrue(self.res["synthetic"])
        self.assertIn("SYNTHETIC", self.res["notice"])
        self.assertTrue(all(v["synthetic"] for v in self.res["rules"].values()))
        self.assertTrue(analyze.markdown(self.res).startswith("> **SYNTHETIC"))
        for name in ("run.json", "plants.json", "natural.json", "labels-A.json", "labels-B.json", "truth.json"):
            self.assertTrue(read_json(self.d / name)["synthetic"], name)

    def test_designed_verdicts(self):
        for rule, design in synthetic.DESIGN.items():
            self.assertEqual(self.res["rules"][rule]["verdict"], design["expected"], rule)

    def test_latin_only_is_flagged_and_does_not_pass(self):
        v = self.res["rules"]["size-in-tokens"]
        self.assertTrue(v["latin_only"])
        self.assertNotEqual(v["verdict"], "pass")
        self.assertFalse(self.res["rules"]["align-edge"]["latin_only"])

    def test_estimates_cover_the_truth(self):
        for rule, design in synthetic.DESIGN.items():
            for sc in ("arabic", "latin"):
                p = self.res["precision"][rule][sc]["primary"]
                if p["n"] >= 80:
                    lo, hi = p["wilson_eff"]
                    self.assertLessEqual(lo - 0.03, design["precision"][sc], (rule, sc))
                    self.assertGreaterEqual(hi + 0.03, design["precision"][sc], (rule, sc))

    def test_kappa_in_the_expected_range(self):
        # sensitivity 0.92, specificity 0.95 on roughly balanced items: kappa about 0.7-0.8.
        for rule in synthetic.DESIGN:
            k = self.res["agreement"][rule]["all"]["natural"]["kappa"]
            self.assertTrue(0.6 < k < 0.9, (rule, k))

    def test_harm_and_sweep_present(self):
        self.assertIn("all", self.res["harm"]["center"])
        self.assertGreater(self.res["harm"]["center"]["all"]["k"], 0)
        rows = self.res["tolerance_sweep"]["align-edge"]["rows"]
        self.assertEqual([r["tolerance_px"] for r in rows], list(analyze.SWEEP))
        self.assertGreaterEqual(rows[0]["alarms"], rows[-1]["alarms"])

    def test_mixed_inputs_are_refused(self):
        with tempfile.TemporaryDirectory() as t:
            lab = read_json(self.d / "labels-B.json")
            lab["synthetic"] = False
            lab["created_by"] = "human-rater"
            write_json(Path(t) / "b.json", lab)
            with self.assertRaises(SystemExit):
                analyze.analyze(str(self.d), str(self.d / "sealed" / "key.json"),
                                [str(self.d / "labels-A.json"), str(Path(t) / "b.json")])

    def test_same_rater_twice_is_refused(self):
        with self.assertRaises(SystemExit):
            analyze.analyze(str(self.d), str(self.d / "sealed" / "key.json"),
                            [str(self.d / "labels-A.json"), str(self.d / "labels-A.json")])

    def test_labels_for_another_key_are_refused(self):
        with tempfile.TemporaryDirectory() as t:
            key = read_json(self.d / "sealed" / "key.json")
            key["seed"] = "another"
            write_json(Path(t) / "key.json", key)
            with self.assertRaises(SystemExit):
                analyze.analyze(str(self.d), str(Path(t) / "key.json"),
                                [str(self.d / "labels-A.json"), str(self.d / "labels-B.json")])

    def test_deterministic(self):
        again = analyze.analyze(str(self.d), str(self.d / "sealed" / "key.json"),
                                [str(self.d / "labels-A.json"), str(self.d / "labels-B.json")],
                                consensus=str(self.d / "consensus.json"))
        strip = lambda r: json.dumps({k: v for k, v in r.items() if k not in ("provenance", "inputs")},  # noqa: E731
                                     sort_keys=True, default=str)
        self.assertEqual(strip(again), strip(self.res))


if __name__ == "__main__":
    unittest.main()
