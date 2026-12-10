"""Blinded packets, the labels format and the time log, on browser-free fixtures."""

import json
import os
import shutil
import struct
import sys
import tempfile
import unittest
import zlib
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parent))

from tastir_v0 import evaluate, kit, labels, plant as P, timelog  # noqa: E402
from tastir_v0.common import read_json, sha256_file, write_json  # noqa: E402
from test_plant import all_plants, context  # noqa: E402


def png(path: Path, w: int, h: int) -> None:
    raw = b"".join(b"\x00" + b"\xff" * (3 * w) for _ in range(h))

    def chunk(t, d):
        return struct.pack(">I", len(d)) + t + d + struct.pack(">I", zlib.crc32(t + d) & 0xFFFFFFFF)

    path.write_bytes(b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", struct.pack(">IIBBBBB", w, h, 8, 2, 0, 0, 0))
                     + chunk(b"IDAT", zlib.compress(raw, 9)) + chunk(b"IEND", b""))


def fake_run(root: Path) -> Path:
    """A run directory built from the fixtures (no browser): originals, natural alarms and passes,
    and a few valid manipulation-check plants on both pages."""
    run = root / "run"
    contexts, originals, plants = {}, {}, []
    for k in ("ar", "la"):
        tid = f"cards-{k}"
        d = run / "originals" / tid
        d.mkdir(parents=True)
        shutil.copyfile(HERE / "fixtures" / f"cards-{k}.scene.json", d / "page.scene.json")
        png(d / "page.png", 64, 40)
        originals[tid] = {"template": tid, "ok": True, "check_ok": True,
                          "scene": f"originals/{tid}/page.scene.json", "screenshot": f"originals/{tid}/page.png"}
        ctx = context(k, tid)
        contexts[tid] = ctx
        for p in all_plants(ctx)[:6]:
            # each plant on a screenshot of its own, as in a real run (the mutant's)
            m = run / "mutants" / tid
            m.mkdir(parents=True, exist_ok=True)
            png(m / f"{p['id']}.png", 64, 40)
            p.update(id=f"{tid}-{p['id']}", state="valid", manipulation_check=True, scene=originals[tid]["scene"],
                     screenshot=f"mutants/{tid}/{p['id']}.png", detection={"outcome": "detected"})
            plants.append(p)
    natural, passes = evaluate._natural(contexts, {t: {"family": "test", "script": t[-2:]} for t in contexts})
    write_json(run / "run.json", {"format": "tastir-v0.run/0.1", "label": "test", "originals": originals,
                                  "templates": [{"id": t} for t in contexts]})
    write_json(run / "natural.json", {"alarms": natural, "passes": passes})
    write_json(run / "plants.json", {"plants": plants})
    return run


class Kit(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.tmp = tempfile.TemporaryDirectory()
        root = Path(cls.tmp.name)
        cls.rundir = fake_run(root)
        cls.out = root / "kit"
        cls.info = kit.build(str(cls.rundir), str(cls.out), seed="kit-test", pass_min=5)
        cls.a = read_json(cls.out / "rater-A" / "packet.json")
        cls.b = read_json(cls.out / "rater-B" / "packet.json")
        cls.key = read_json(cls.out / "sealed" / "key.json")

    @classmethod
    def tearDownClass(cls):
        cls.tmp.cleanup()

    def test_same_items_different_order(self):
        ia = [x["item"] for x in self.a["items"]]
        ib = [x["item"] for x in self.b["items"]]
        self.assertEqual(sorted(ia), sorted(ib))
        self.assertNotEqual(ia, ib)
        self.assertEqual(set(ia), set(self.key["items"]))

    def test_all_sources_present(self):
        for s in ("natural-alarm", "natural-pass", "plant"):
            self.assertGreater(self.info["by_source"].get(s, 0), 0, s)

    def test_packet_reveals_nothing(self):
        text = (self.out / "rater-A" / "packet.json").read_text(encoding="utf-8")
        for word in ("natural", "decoy", "plant", "violation", "uid", "cards-ar", "cards-la", "grid.cards",
                     "type.sizes", "measured", "delta", "originals", "mutant", "#c1"):
            self.assertNotIn(word, text, word)
        for item in self.a["items"]:
            self.assertEqual(set(item), {"item", "page", "class", "question", "rects"})
        self.assertTrue(all(f.startswith("pages/p") for f in (p["file"] for p in self.a["pages"].values())))

    def test_structure_does_not_reveal_the_source(self):
        """One page per item, pages in hash order, and decoys outlined like their class: a plant is
        not the only item on its page, and its page is not listed after the originals'."""
        pages = [x["page"] for x in self.a["items"]]
        self.assertEqual(len(pages), len(set(pages)))
        self.assertEqual(list(self.a["pages"]), sorted(self.a["pages"]))
        natural_outlines = {}
        for x in self.a["items"]:
            src = self.key["items"][x["item"]]["source"]
            if src.startswith("natural"):
                natural_outlines.setdefault(x["class"], set()).add(len(x["rects"]))
        for x in self.a["items"]:
            if self.key["items"][x["item"]]["source"] == "decoy" and x["class"] in natural_outlines:
                self.assertIn(len(x["rects"]), natural_outlines[x["class"]], x["class"])

    def test_plant_question_names_the_rule_edge(self):
        for x in self.a["items"]:
            k = self.key["items"][x["item"]]
            if k["source"] == "plant" and k["rule_type"] == "align-edge":
                self.assertIn("البداية", x["question"])  # the fixtures' rules are on inline-start

    def test_key_is_sealed_and_pinned(self):
        self.assertFalse((self.out / "rater-A" / "sealed").exists())
        self.assertEqual(self.a["key_sha256"], sha256_file(self.out / "sealed" / "key.json"))
        self.assertTrue((self.out / "rater-A" / "index.html").exists())
        self.assertTrue((self.out / "rater-A" / "packet.js").read_text(encoding="utf-8").startswith("window.PACKET"))

    def test_questions_are_arabic(self):
        for item in self.a["items"]:
            self.assertRegex(item["question"], "[؀-ۿ]")


class Labels(unittest.TestCase):
    def test_validation(self):
        packet = {"key_sha256": "k", "items": [{"item": "i1"}, {"item": "i2"}]}
        good = {"format": labels.LABELS_FORMAT, "rater": "R1", "created_by": "human-rater",
                "packet": {"key_sha256": "k"},
                "labels": [{"item": "i1", "answer": "yes", "visibility": "visible", "confidence": 2},
                           {"item": "i2", "answer": "no", "reason": "deliberate", "confidence": 3}]}
        self.assertEqual(labels.validate(good, packet), [])
        bad = json.loads(json.dumps(good))
        bad["labels"][0].pop("visibility")
        bad["labels"][1]["answer"] = "maybe"
        bad["packet"]["key_sha256"] = "other"
        problems = labels.validate(bad, packet)
        self.assertEqual(len(problems), 3, problems)
        missing = json.loads(json.dumps(good))
        missing["labels"].pop()
        self.assertTrue(any("not labelled" in p for p in labels.validate(missing, packet)))

    def test_binary(self):
        self.assertIs(labels.binary({"answer": "yes"}), True)
        self.assertIs(labels.binary({"answer": "other"}), False)
        self.assertIsNone(labels.binary({"answer": "cannot-judge"}))
        self.assertIsNone(labels.binary(None))


class TimeLog(unittest.TestCase):
    def test_active_minutes(self):
        with tempfile.TemporaryDirectory() as t:
            log = os.path.join(t, "time.jsonl")
            timelog.append(log, "t1", "start", now=1000.0)
            timelog.append(log, "t1", "pause", now=1600.0)
            timelog.append(log, "t1", "resume", now=2000.0)
            timelog.append(log, "t1", "stop", now=2300.0)
            timelog.append(log, "t2", "start", now=5000.0)
            r1 = timelog.active_minutes(timelog.read(log, "t1"))
            self.assertEqual(r1["minutes_active"], 15.0)
            self.assertEqual(r1["problems"], [])
            r2 = timelog.active_minutes(timelog.read(log, "t2"))
            self.assertTrue(r2["problems"])


if __name__ == "__main__":
    unittest.main()
