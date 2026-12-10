import copy
import json
import re
import shutil
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

from tests.helpers import COLLECT, TASTIR, MIRROR, PAGES

import make_tasks as mt


def synthetic_scene(items):
    """items: [(id, direction, x0, x1, font_size)] -> minimal scene with text elements in the page frame."""
    els = []
    for i, (eid, d, x0, x1, fs) in enumerate(items):
        els.append({"id": eid, "kind": "text", "anchor": {"kind": "css-selector", "selector": "#" + eid}, "frame": "page",
                    "tag": "p", "direction": d, "paint_order": i,
                    "geometry": {"layout": {"rect": {"x0": x0, "y0": 10 * i, "x1": x1, "y1": 10 * i + 8}, "source": "adapter"}},
                    "text": {"content": "نص " + eid, "lines": [], "runs": [{"font_size": fs}]}})
    return {"format": "tastir.scene/0.2", "root_frame": "page",
            "frames": [{"id": "page", "unit": "css-px", "direction": "ltr", "device_pixel_ratio": 1,
                        "extent": {"x0": 0, "y0": 0, "x1": 1000, "y1": 500}}], "elements": els}


def task_of(scene, tol=0.5, near=3.0):
    return mt.build_task(scene, json.dumps(scene).encode(), "cap", None, tol, near)


class Grouping(unittest.TestCase):
    def test_single_linkage_median_near_and_sizes(self):
        scene = synthetic_scene([
            ("a", "ltr", 100.0, 200, 16), ("b", "ltr", 100.4, 210, 16), ("c", "ltr", 100.8, 220, 24),  # chain 0.4+0.4
            ("d", "ltr", 102.5, 230, 16),   # 1.7 from median 100.4 -> near
            ("e", "ltr", 110.0, 240, 16),   # too far for near
            ("f", "ltr", 300.0, 400, 12),   # singleton
        ])
        t = task_of(scene)
        self.assertEqual([g["members"] for g in t["groups"]], [["a", "b", "c"]])
        g = t["groups"][0]
        self.assertAlmostEqual(g["edge"], 100.4)
        self.assertEqual(g["near"], ["d"])
        self.assertEqual(t["font_sizes"], [{"size": 12.0, "count": 1}, {"size": 16.0, "count": 4}, {"size": 24.0, "count": 1}])
        self.assertEqual([e["start_edge"] for e in t["elements"]], sorted(e["start_edge"] for e in t["elements"]))

    def test_rtl_uses_right_edge_ltr_uses_left(self):
        scene = synthetic_scene([("r1", "rtl", 10, 500, 16), ("r2", "rtl", 300, 500.3, 16), ("l1", "ltr", 500.2, 700, 16)])
        t = task_of(scene)
        edges = {e["id"]: e["start_edge"] for e in t["elements"]}
        self.assertEqual(edges, {"r1": 500, "r2": 500.3, "l1": 500.2})
        self.assertEqual(sorted(t["groups"][0]["members"]), ["l1", "r1", "r2"])

    def test_zero_boxes_and_non_text_are_skipped(self):
        scene = synthetic_scene([("a", "ltr", 5, 5, 16), ("b", "ltr", 5, 50, 16)])
        scene["elements"].append({"id": "bx", "kind": "box", "frame": "page", "direction": "ltr",
                                  "geometry": {"layout": {"rect": {"x0": 0, "y0": 0, "x1": 9, "y1": 9}}}})
        t = task_of(scene)
        self.assertEqual([e["id"] for e in t["elements"]], ["b"])
        self.assertEqual(t["skipped"]["zero_box"], 1)

    def test_task_hash_ignores_screenshot_path_only(self):
        scene = synthetic_scene([("a", "ltr", 1, 9, 16)])
        t1 = mt.build_task(scene, b"x", "cap", {"path": "../one/viewport.png", "sha256": "ab"}, 0.5, 3)
        t2 = mt.build_task(scene, b"x", "cap", {"path": "../two/viewport.png", "sha256": "ab"}, 0.5, 3)
        t3 = mt.build_task(scene, b"x", "cap", {"path": "../one/viewport.png", "sha256": "cd"}, 0.5, 3)
        self.assertEqual(t1["task_sha256"], t2["task_sha256"])
        self.assertNotEqual(t1["task_sha256"], t3["task_sha256"])

    def test_neutral_no_r2_method_imports(self):
        src = (COLLECT / "make_tasks.py").read_text(encoding="utf-8")
        imports = re.findall(r"^\s*(?:import|from)\s+([\w.]+)", src, re.M)
        self.assertTrue(set(imports) <= {"argparse", "hashlib", "json", "os", "re", "statistics", "sys", "pathlib"}, imports)


class MirrorScenes(unittest.TestCase):
    def test_ltr_and_rtl_mirror_have_same_structure(self):
        ltr = json.loads((MIRROR / "save-ltr.scene.json").read_text())
        rtl = json.loads((MIRROR / "save-rtl.scene.json").read_text())
        tl, tr = task_of(ltr), task_of(rtl)
        shape = lambda t: (len(t["elements"]), [len(g["members"]) for g in t["groups"]], t["font_sizes"],
                           [(e["kind"], e["direction"], e["font_size"], e["rect"]["x1"] - e["rect"]["x0"]) for e in t["elements"]])
        self.assertEqual(shape(tl), shape(tr))
        self.assertEqual(len(tl["elements"]), 1)
        for t in (tl, tr):
            for e in t["elements"]:
                self.assertEqual(e["direction"], "rtl")
                self.assertEqual(e["start_edge"], e["rect"]["x1"])

    def test_mirror_with_duplicated_label_gives_group_in_both(self):
        for name in ("save-ltr", "save-rtl"):
            scene = json.loads((MIRROR / (name + ".scene.json")).read_text())
            lab = next(e for e in scene["elements"] if e["kind"] == "text")
            twin = copy.deepcopy(lab)
            twin["id"] = "twin"
            twin["geometry"]["layout"]["rect"]["y0"] += 30
            twin["geometry"]["layout"]["rect"]["y1"] += 30
            scene["elements"].append(twin)
            t = task_of(scene)
            self.assertEqual([len(g["members"]) for g in t["groups"]], [2])
            self.assertEqual(t["groups"][0]["edge"], lab["geometry"]["layout"]["rect"]["x1"])

    def test_cli_is_deterministic(self):
        out1, out2 = Path(tempfile.mkdtemp()), Path(tempfile.mkdtemp())
        try:
            for o in (out1, out2):
                r = subprocess.run([sys.executable, str(COLLECT / "make_tasks.py"), str(MIRROR / "save-rtl.scene.json"),
                                    "--out", str(o)], capture_output=True, text=True)
                self.assertEqual(r.returncode, 0, r.stderr)
            a = next(out1.glob("*.task.json")).read_bytes()
            b = next(out2.glob("*.task.json")).read_bytes()
            self.assertEqual(a, b)
            self.assertEqual(json.loads(a)["format"], "tastir.r2.label-task/0.1")
        finally:
            shutil.rmtree(out1, ignore_errors=True)
            shutil.rmtree(out2, ignore_errors=True)


@unittest.skipUnless(TASTIR, "tastir binary not found (set TASTIR_BIN)")
class CapturedRtlPage(unittest.TestCase):
    def test_rtl_page_capture(self):
        work = Path(tempfile.mkdtemp())
        try:
            r = subprocess.run([sys.executable, str(COLLECT / "capture.py"), "--tastir", str(TASTIR), "--out", str(work / "c"),
                                "--no-system-fonts", str(PAGES / "rtl-page.html")], capture_output=True, text=True)
            self.assertEqual(r.returncode, 0, r.stderr)
            cap = next((work / "c").glob("rtl-page--*"))
            r = subprocess.run([sys.executable, str(COLLECT / "make_tasks.py"), str(cap), "--out", str(work / "t")],
                               capture_output=True, text=True)
            self.assertEqual(r.returncode, 0, r.stderr)
            t = json.loads(next((work / "t").glob("*.task.json")).read_text())
            self.assertEqual(t["page_direction"], "rtl")
            by = {e["id"]: e for e in t["elements"]}
            self.assertEqual(by["#title"]["start_edge"], by["#title"]["rect"]["x1"])
            self.assertEqual(by["#note"]["start_edge"], by["#note"]["rect"]["x1"])
            self.assertEqual(by["#latin"]["direction"], "ltr")
            self.assertEqual(by["#latin"]["start_edge"], by["#latin"]["rect"]["x0"])
            self.assertEqual(by["#inner"]["start_edge"], by["#inner"]["rect"]["x1"])
            self.assertEqual(t["screenshot"]["path"].endswith("viewport.png"), True)
            self.assertEqual([f["size"] for f in t["font_sizes"]], [20.0, 32.0])
        finally:
            shutil.rmtree(work, ignore_errors=True)


if __name__ == "__main__":
    unittest.main()
