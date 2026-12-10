"""The stimulus set: its geometry is coherent, the selection is the documented one, and the files
derived from it are current. (Regenerating the stimuli themselves needs the browser probe:
`python -I r1/stimuli.py --check`, run by `tests/run.sh --browser`.)"""
import itertools
import json
import statistics as st
import unittest
from pathlib import Path

from r1 import appdata, stimuli

R1 = Path(__file__).resolve().parents[1]
DATA = json.loads((R1 / "stimuli" / "stimuli.json").read_text(encoding="utf-8"))
LABEL_CELLS = [c for c in DATA["cells"] if c.get("control") != "bar"]


class Geometry(unittest.TestCase):
    def test_every_font_and_label_measured_once(self):
        self.assertEqual(len(LABEL_CELLS), 3 * 16)
        self.assertEqual({(c["font"], c["label_index"]) for c in LABEL_CELLS},
                         {(f, i) for f, _ in stimuli.FONTS for i in range(16)})
        for c in LABEL_CELLS:
            self.assertEqual(c["label"], stimuli.LABELS[c["label_index"]])
            self.assertEqual(c["font_size"], 16)
            self.assertEqual(c["button"]["height"], 44)

    def test_e_is_b_minus_b_ink(self):
        for c in LABEL_CELLS:
            self.assertEqual(c["e"]["ink"], 0.0)
            for t in ("box", "band", "mass"):
                self.assertAlmostEqual(c["e"][t], c["b"][t] - c["b"]["ink"], delta=2e-4)

    def test_ink_target_centres_the_ink(self):
        for c in LABEL_CELLS:
            top, bottom = c["ink_rel_baseline"][1], c["ink_rel_baseline"][3]
            self.assertAlmostEqual(c["b"]["ink"] + (top + bottom) / 2, 0.0, delta=2e-4)

    def test_box_and_band_are_one_position_per_font(self):
        for f, _ in stimuli.FONTS:
            cs = [c for c in LABEL_CELLS if c["font"] == f]
            self.assertEqual(len({c["b"]["box"] for c in cs}), 1, f)
            self.assertEqual(len({c["b"]["band"] for c in cs}), 1, f)
            band = cs[0]["teeth_band_rel_baseline"]
            self.assertAlmostEqual(cs[0]["b"]["band"], -(band[0] + band[1]) / 2, delta=2e-4)

    def test_d2_magnitude_reproduced(self):
        # charter §1 (D2): the box-centred ink spread at 16 px is 3.75 px in Plex Arabic and 4.75 px in Noto
        # (measured on Chromium's rendering); the analytic prediction here must agree within 0.1 px.
        for f, spread in (("plex_ar", 3.728), ("noto_ar", 4.768)):
            e = [c["e"]["box"] for c in LABEL_CELLS if c["font"] == f]
            self.assertAlmostEqual(max(e) - min(e), spread, delta=0.1, msg=f)

    def test_selection_is_the_documented_criterion(self):
        by = {(c["font"], c["label_index"]): c["b"]["ink"] for c in LABEL_CELLS}
        chosen = DATA["experiment_labels"]
        score = lambda sub: min(st.pstdev([by[(f, i)] for i in sub]) for f, _ in stimuli.FONTS)
        best = max(score(s) for s in itertools.combinations(range(16), len(chosen)))
        self.assertAlmostEqual(score(chosen), best, places=9)
        self.assertEqual(len(chosen), stimuli.WORDS_IN_EXPERIMENT)
        self.assertEqual(sorted(c["label_index"] for c in LABEL_CELLS if c["in_experiment"] and c["font"] == "amiri"), chosen)

    def test_paths_are_drawable(self):
        for c in LABEL_CELLS:
            self.assertTrue(c["path"].startswith("M"), c["id"])
            self.assertNotIn("nan", c["path"].lower())


class Derived(unittest.TestCase):
    def test_app_data_is_current(self):
        self.assertEqual((R1 / "app" / "r1-data.js").read_text(encoding="utf-8"), appdata.text())

    def test_preview_is_current(self):
        self.assertEqual((R1 / "stimuli" / "preview.html").read_text(encoding="utf-8"), stimuli.preview_html(DATA))

    def test_measure_page_is_current(self):
        self.assertEqual((R1 / "stimuli" / "measure-page.html").read_text(encoding="utf-8"), stimuli.measure_page_html())

    def test_app_cells(self):
        d = appdata.build()
        self.assertEqual(len(d["cells"]), 3 * stimuli.WORDS_IN_EXPERIMENT + 1)
        for c in d["cells"]:
            preds = [c["predictions_e"][t] for t in ("box", "band", "ink")]
            self.assertAlmostEqual(c["anchor"], sum(preds) / 3, delta=2e-4)
            # every contract target lies well inside the QUEST+ range (anchor +- 8 px)
            for p in preds:
                self.assertLess(abs(p - c["anchor"]), 5.0, c["id"])
            # a catch trial is far beyond every target
            self.assertGreater(c["catch_e"], max(abs(p) for p in c["predictions_e"].values()) + 2.0, c["id"])
        practice = {c["id"] for c in d["practice_cells"]}
        self.assertFalse(practice & {c["id"] for c in d["cells"]})


if __name__ == "__main__":
    unittest.main()
