import json
import shutil
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

from tests.helpers import COLLECT

import agreement as ag

AGREE = COLLECT / "agreement.py"


def mk_task(i, ngroups):
    t = {"format": "tastir.r2.label-task/0.1", "capture_id": "cap%d" % i, "task_sha256": "t%d" % i,
         "groups": [{"group_id": "g%03d" % k, "edge": 1.0, "members": ["a", "b"], "near": ["n"]} for k in range(ngroups)],
         "elements": [], "font_sizes": []}
    return t


def labels(lid, task, verdicts, scale=None, spacing=None, grid=None, missed=None, drifted=None, simulated=True):
    groups = {g["group_id"]: {"verdict": v, "note": "", "drifted": (drifted or {}).get(g["group_id"], [])}
              for g, v in zip(task["groups"], verdicts)}
    d = {"format": "tastir.r2.labels/0.1", "labeler_id": lid, "task_sha256": task["task_sha256"],
         "capture_id": task["capture_id"], "tool_version": "test", "started_at": "x", "finished_at": "y",
         "decisions": {"groups": groups, "missed_lines": missed or [],
                       "scale": scale or {"declared": "no", "kind": None, "ratio_or_step": None, "base": None, "sizes_in": [], "evidence": ""},
                       "spacing_unit": spacing or {"value": None, "evidence": ""},
                       "grid": grid or {"columns": None, "gutter": None, "evidence": ""}}}
    if simulated:
        d["simulated"] = True
    return d


class Stats(unittest.TestCase):
    # Hand-computed case: 10 items, both intended 4, A-int/B-not 2, A-not/B-int 1, both not 3.
    # po=0.7, pe=0.6*0.5+0.4*0.5=0.5 -> kappa=0.4; alpha = 1 - 19*6/198 = 14/33.
    PAIRS = [("y", "y")] * 4 + [("y", "n")] * 2 + [("n", "y")] * 1 + [("n", "n")] * 3

    def test_kappa(self):
        self.assertAlmostEqual(ag.cohen_kappa(self.PAIRS), 0.4, places=12)

    def test_alpha(self):
        self.assertAlmostEqual(ag.krippendorff_alpha_nominal(self.PAIRS), 14 / 33, places=12)

    def test_perfect_and_degenerate(self):
        self.assertAlmostEqual(ag.cohen_kappa([("y", "y"), ("n", "n"), ("y", "y")]), 1.0)
        self.assertAlmostEqual(ag.krippendorff_alpha_nominal([("y", "y"), ("n", "n")]), 1.0)
        self.assertIsNone(ag.cohen_kappa([("y", "y"), ("y", "y")]))  # pe == 1: undefined, not 1
        self.assertIsNone(ag.cohen_kappa([]))

    def test_confusion(self):
        m = ag.confusion(self.PAIRS, ["n", "y"])
        self.assertEqual(m, {"n": {"n": 3, "y": 1}, "y": {"n": 2, "y": 4}})

    def test_jaccard_and_rel_close(self):
        self.assertAlmostEqual(ag.jaccard([1, 2, 3], [2, 3, 4]), 0.5)
        self.assertIsNone(ag.jaccard([], []))
        self.assertTrue(ag.rel_close(1.25, 1.26))
        self.assertFalse(ag.rel_close(1.25, 1.3))


class EndToEnd(unittest.TestCase):
    def setUp(self):
        self.d = Path(tempfile.mkdtemp())
        (self.d / "tasks").mkdir()
        self.tasks = [mk_task(1, 6), mk_task(2, 4)]
        for t in self.tasks:
            (self.d / "tasks" / (t["capture_id"] + ".task.json")).write_text(json.dumps(t))

    def tearDown(self):
        shutil.rmtree(self.d, ignore_errors=True)

    def write(self, name, obj):
        p = self.d / name
        p.write_text(json.dumps(obj))
        return p

    def run_cli(self, a, b, *extra):
        return subprocess.run([sys.executable, str(AGREE), str(a), str(b), "--tasks", str(self.d / "tasks"),
                               "--out", str(self.d / "out" / "agreement.json"), *extra], capture_output=True, text=True)

    def test_values_match_hand_computation(self):
        t1, t2 = self.tasks
        # 10 groups: A intended x6, coincidental x4 ; B per the hand case above
        va = ["intended"] * 6 + ["coincidental"] * 4
        vb = ["intended"] * 4 + ["coincidental"] * 2 + ["intended"] * 1 + ["coincidental"] * 3
        a1 = labels("A", t1, va[:6]); a2 = labels("A", t2, va[6:])
        b1 = labels("B", t1, vb[:6]); b2 = labels("B", t2, vb[6:])
        pa = self.write("a1.json", a1); self.write("a2.json", a2)
        pb = self.write("b1.json", b1); self.write("b2.json", b2)
        (self.d / "A").mkdir(); (self.d / "B").mkdir()
        for n, o in (("A/1.json", a1), ("A/2.json", a2), ("B/1.json", b1), ("B/2.json", b2)):
            self.write(n, o)
        r = self.run_cli(self.d / "A", self.d / "B", "--allow-simulated")
        self.assertEqual(r.returncode, 0, r.stderr)
        out = json.loads((self.d / "out" / "agreement.json").read_text())
        g = out["groups"]["unsure_as_negative"]
        self.assertEqual(g["n"], 10)
        self.assertAlmostEqual(g["kappa"], 0.4, places=12)
        self.assertAlmostEqual(g["alpha_nominal"], 14 / 33, places=12)
        self.assertEqual(g["confusion"]["matrix"], {"no": {"no": 3, "yes": 1}, "yes": {"no": 2, "yes": 4}})
        self.assertTrue(out["contains_simulated"])
        dis = json.loads((self.d / "out" / "disagreements.json").read_text())
        self.assertEqual(len([x for x in dis if x["kind"] == "group"]), 3)

    def test_unsure_treatments_differ(self):
        t1 = self.tasks[0]
        a = labels("A", t1, ["intended", "intended", "unsure", "coincidental", "coincidental", "intended"])
        b = labels("B", t1, ["intended", "coincidental", "intended", "coincidental", "unsure", "intended"])
        pa, pb = self.write("a.json", a), self.write("b.json", b)
        out, _ = ag.run(pa, pb, self.d / "tasks", allow_simulated=True)
        self.assertEqual(out["groups"]["unsure_as_negative"]["n"], 6)
        self.assertEqual(out["groups"]["unsure_excluded"]["n"], 4)

    def test_simulated_refused_without_flag(self):
        t1 = self.tasks[0]
        pa = self.write("a.json", labels("A", t1, ["intended"] * 6))
        pb = self.write("b.json", labels("B", t1, ["intended"] * 6))
        r = self.run_cli(pa, pb)
        self.assertEqual(r.returncode, 1)
        self.assertIn("simulated", r.stderr)
        self.assertFalse((self.d / "out" / "agreement.json").exists())

    def test_unknown_and_mismatched_task_rejected(self):
        t1 = self.tasks[0]
        bad = labels("A", t1, ["intended"] * 6); bad["task_sha256"] = "nope"
        ok = labels("B", t1, ["intended"] * 6)
        r = self.run_cli(self.write("a.json", bad), self.write("b.json", ok), "--allow-simulated")
        self.assertEqual(r.returncode, 1)
        self.assertIn("mismatch", r.stderr)  # capture known, hash different = different task version
        bad["capture_id"] = "unknown-capture"
        r = self.run_cli(self.write("a.json", bad), self.write("b.json", ok), "--allow-simulated")
        self.assertEqual(r.returncode, 1)
        self.assertIn("not found", r.stderr)

    def test_same_labeler_rejected(self):
        t1 = self.tasks[0]
        a = self.write("a.json", labels("X", t1, ["intended"] * 6))
        b = self.write("b.json", labels("X", t1, ["intended"] * 6))
        self.assertEqual(self.run_cli(a, b, "--allow-simulated").returncode, 1)

    def test_scale_spacing_grid(self):
        t1, t2 = self.tasks
        sa = {"declared": "yes", "kind": "geometric", "ratio_or_step": 1.25, "base": 16, "sizes_in": [12, 16, 20], "evidence": "x"}
        sb = {"declared": "yes", "kind": "geometric", "ratio_or_step": 1.255, "base": 16, "sizes_in": [16, 20, 25], "evidence": "y"}
        sc = {"declared": "yes", "kind": "linear", "ratio_or_step": 4, "base": 8, "sizes_in": [8], "evidence": "x"}
        sd = {"declared": "no", "kind": None, "ratio_or_step": None, "base": None, "sizes_in": [], "evidence": ""}
        a = [labels("A", t1, ["intended"] * 6, scale=sa, spacing={"value": 8, "evidence": "e"}, grid={"columns": 12, "gutter": 16, "evidence": "e"}),
             labels("A", t2, ["intended"] * 4, scale=sc, spacing={"value": 4, "evidence": "e"})]
        b = [labels("B", t1, ["intended"] * 6, scale=sb, spacing={"value": 8, "evidence": "e"}, grid={"columns": 12, "gutter": 20, "evidence": "e"}),
             labels("B", t2, ["intended"] * 4, scale=sd, spacing={"value": 8, "evidence": "e"})]
        for i, o in enumerate(a):
            self.write("A%d.json" % i, o)
        for i, o in enumerate(b):
            self.write("B%d.json" % i, o)
        (self.d / "A").mkdir(); (self.d / "B").mkdir()
        for i, o in enumerate(a):
            self.write("A/%d.json" % i, o)
        for i, o in enumerate(b):
            self.write("B/%d.json" % i, o)
        out, dis = ag.run(self.d / "A", self.d / "B", self.d / "tasks", allow_simulated=True)
        s = out["scale"]
        self.assertEqual(s["ratio_or_step_agreement"], 1.0)  # 1.25 vs 1.255 differs by 0.4% < 2%
        self.assertAlmostEqual(s["sizes_jaccard_mean"], 0.5)  # {12,16,20} vs {16,20,25}: 2/4
        self.assertAlmostEqual(out["spacing_unit"]["agreement"], 0.5)
        self.assertAlmostEqual(out["grid"]["agreement"], 0.5)
        kinds = {d["kind"] for d in dis}
        self.assertTrue({"scale-sizes", "spacing-unit", "grid", "scale-declared"} <= kinds)


if __name__ == "__main__":
    unittest.main()
