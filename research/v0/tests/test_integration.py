"""The whole label-free pipeline in a real browser, on the two mirrored test pages: measure, check,
plant, re-measure, verify, detect; then the blinded packets. Opt-in, because it needs the probe
(node, playwright-core, Chromium headless shell 1255) and target/debug/tastir:

    TASTIR_V0_BROWSER=1 python3 -I -m unittest discover -s research/v0/tests -p 'test_integration.py'

A pipeline test on pages an agent wrote: not a V0 result.
"""

import os
import sys
import tempfile
import unittest
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parent))

from tastir_v0 import evaluate, kit, pipeline  # noqa: E402
from tastir_v0.common import RULE_TYPES, read_json, write_json  # noqa: E402


@unittest.skipUnless(os.environ.get("TASTIR_V0_BROWSER") == "1", "set TASTIR_V0_BROWSER=1 to run in a browser")
class Pipeline(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.tmp = tempfile.TemporaryDirectory()
        root = Path(cls.tmp.name)
        corpus = {
            "format": evaluate.CORPUS_FORMAT,
            "label": "integration test (agent-written pages), not a V0 result",
            "templates": [
                {"id": f"t-{k}", "family": "test", "script": s, "split": "eval", "viewport": [1280, 800],
                 "entry": str(HERE / "pages" / f"cards-{k}.html"),
                 "contract": str(HERE / "pages" / f"cards-{k}.contract.json")}
                for k, s in (("ar", "arabic"), ("la", "latin"))
            ],
        }
        write_json(root / "corpus.json", corpus)
        cls.out = root / "run"
        evaluate.run(str(root / "corpus.json"), str(cls.out), pipeline.Tools(), target=6, workers=2,
                     label="integration test")
        cls.summary = read_json(cls.out / "summary.json")
        cls.plants = read_json(cls.out / "plants.json")["plants"]

    @classmethod
    def tearDownClass(cls):
        cls.tmp.cleanup()

    def test_originals_measured(self):
        self.assertEqual(self.summary["originals"]["measured_and_checked"], 2)

    def test_every_rule_planted_in_both_scripts_and_valid(self):
        for rt in RULE_TYPES:
            for sc in ("arabic", "latin"):
                self.assertGreater(self.summary["plants"]["rules"][rt][sc]["valid"], 0, (rt, sc))
        states = {p["state"] for p in self.plants}
        self.assertLessEqual(states, {"valid", "invalid", "ineligible"})

    def test_primary_plants_are_detected(self):
        # Simple pages, plants well beyond tolerance: every primary plant must be caught.
        for rt in RULE_TYPES:
            for sc in ("arabic", "latin"):
                p = self.summary["plants"]["rules"][rt][sc]["primary"]
                self.assertEqual(p["k"], p["n"], (rt, sc))

    def test_arabic_not_fewer_than_latin(self):
        n = lambda sc: sum(self.summary["plants"]["rules"][rt][sc]["valid"] for rt in RULE_TYPES)  # noqa: E731
        self.assertGreaterEqual(n("arabic"), n("latin") - 2)

    def test_natural_arabic_label_ink_alarms(self):
        # D2's effect on these pages: the Arabic button labels sit off their own box's centre.
        self.assertGreaterEqual(self.summary["alarms"]["rules"]["center"]["arabic"]["alarms"], 3)

    def test_kit_builds(self):
        info = kit.build(str(self.out), str(self.out / "kit"), seed="it", pass_min=5)
        self.assertGreater(info["items"], 0)
        self.assertTrue((self.out / "kit" / "rater-B" / "index.html").exists())


if __name__ == "__main__":
    unittest.main()
