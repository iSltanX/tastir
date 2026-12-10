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

from tastir_v0 import analyze, synthetic  # noqa: E402
from tastir_v0.common import read_json, write_json  # noqa: E402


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
        for sc in ("arabic", "latin", "all"):
            rows = self.res["tolerance_sweep"]["align-edge"]["rows"][sc]
            self.assertEqual([r["tolerance_px"] for r in rows], list(analyze.SWEEP))
            self.assertGreaterEqual(rows[0]["alarms"], rows[-1]["alarms"])
        self.assertIn(self.res["tolerance_sweep"]["align-edge"]["a2"], ("supported", "contradicted", "undetermined"))
        self.assertIn("share", self.res["zoom_only_true_alarms"]["align-edge"]["arabic"])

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

    def test_incomplete_labels_are_refused(self):
        with tempfile.TemporaryDirectory() as t:
            lab = read_json(self.d / "labels-B.json")
            lab["labels"] = lab["labels"][: len(lab["labels"]) // 2]
            write_json(Path(t) / "b.json", lab)
            with self.assertRaises(SystemExit):
                analyze.analyze(str(self.d), str(self.d / "sealed" / "key.json"),
                                [str(self.d / "labels-A.json"), str(Path(t) / "b.json")])

    def test_consensus_on_another_key_or_undisputed_items_is_refused(self):
        with tempfile.TemporaryDirectory() as t:
            c = read_json(self.d / "consensus.json")
            c["packet"]["key_sha256"] = "0" * 64
            write_json(Path(t) / "c.json", c)
            with self.assertRaises(SystemExit):
                analyze.analyze(str(self.d), str(self.d / "sealed" / "key.json"),
                                [str(self.d / "labels-A.json"), str(self.d / "labels-B.json")],
                                consensus=str(Path(t) / "c.json"))
            c = read_json(self.d / "consensus.json")
            a = read_json(self.d / "labels-A.json")
            b = {x["item"]: x["answer"] for x in read_json(self.d / "labels-B.json")["labels"]}
            agreed = next(x for x in a["labels"] if x["answer"] == b[x["item"]] and x["answer"] != "cannot-judge")
            c["labels"].append(dict(agreed))
            write_json(Path(t) / "c2.json", c)
            with self.assertRaises(SystemExit):
                analyze.analyze(str(self.d), str(self.d / "sealed" / "key.json"),
                                [str(self.d / "labels-A.json"), str(self.d / "labels-B.json")],
                                consensus=str(Path(t) / "c2.json"))

    def test_only_the_evaluation_split_gives_a_verdict(self):
        with tempfile.TemporaryDirectory() as t:
            import shutil
            shutil.copytree(self.d, Path(t) / "run")
            run = read_json(Path(t) / "run" / "run.json")
            run["split"] = "dev"
            write_json(Path(t) / "run" / "run.json", run)
            args = (str(Path(t) / "run"), str(Path(t) / "run" / "sealed" / "key.json"),
                    [str(Path(t) / "run" / "labels-A.json"), str(Path(t) / "run" / "labels-B.json")])
            with self.assertRaises(SystemExit):
                analyze.analyze(*args)
            res = analyze.analyze(*args, exploratory=True)
            self.assertTrue(res["exploratory"])
            self.assertIn("استكشافي", analyze.markdown(res))

    def test_pass_needs_enough_plants_and_spread(self):
        """Review finding: perfect precision and kappa with 5/5 Arabic plants must not pass."""
        good = {"k": 300, "n": 300, "p": 1.0, "wilson": [0.98, 1.0], "deff": 1.0, "n_eff": 300.0,
                "wilson_eff": [0.987, 1.0], "clusters": 30, "templates": 30, "families": 10}
        prec = {sc: {"primary": dict(good)} for sc in ("all", "arabic", "latin")}
        few = {"k": 5, "n": 5, "p": 1.0, "wilson": [0.5, 1.0], "deff": 1.0, "n_eff": 5.0, "wilson_eff": [0.5, 1.0],
               "clusters": 2}
        rec = {"all": dict(few, k=10, n=10), "arabic": few, "latin": few}
        v = analyze._verdict("align-edge", prec, rec, {"kappa": 0.8}, True)
        self.assertEqual(v["verdict"], "review-insufficient")
        narrow = {sc: {"primary": dict(good, templates=2, families=1)} for sc in ("all", "arabic", "latin")}
        many = {"k": 120, "n": 128, "p": 0.94, "wilson": [0.88, 0.97], "deff": 1.0, "n_eff": 128.0,
                "wilson_eff": [0.88, 0.97], "clusters": 30}
        rec_ok = {"all": many, "arabic": dict(many, n=64, k=60), "latin": dict(many, n=64, k=60)}
        self.assertEqual(analyze._verdict("align-edge", narrow, rec_ok, {"kappa": 0.8}, True)["verdict"],
                         "review-insufficient")
        self.assertEqual(analyze._verdict("align-edge", prec, rec_ok, {"kappa": 0.8}, True)["verdict"], "pass")

    def test_robustness_is_reported(self):
        for v in self.res["rules"].values():
            self.assertIn(v["robust"], (True, False))
            self.assertIn("conservative", v["verdict_under"])

    def test_deterministic(self):
        again = analyze.analyze(str(self.d), str(self.d / "sealed" / "key.json"),
                                [str(self.d / "labels-A.json"), str(self.d / "labels-B.json")],
                                consensus=str(self.d / "consensus.json"))
        strip = lambda r: json.dumps({k: v for k, v in r.items() if k not in ("provenance", "inputs")},  # noqa: E731
                                     sort_keys=True, default=str)
        self.assertEqual(strip(again), strip(self.res))


if __name__ == "__main__":
    unittest.main()
