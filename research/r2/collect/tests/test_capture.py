import json
import shutil
import subprocess
import sys
import tempfile
import time
import unittest
from pathlib import Path

from tests.helpers import COLLECT, TASTIR, PAGES

CAPTURE = COLLECT / "capture.py"


def run_capture(*args):
    cmd = [sys.executable, str(CAPTURE), *map(str, args)]
    if TASTIR:
        cmd[2:2] = ["--tastir", str(TASTIR)]
    return subprocess.run(cmd, capture_output=True, text=True)


class RefuseLive(unittest.TestCase):
    def test_live_refused_before_any_browser(self):
        out = Path(tempfile.mkdtemp())
        try:
            # nonexistent probe/tastir: if the refusal came after the tool checks the message would differ
            for url in ("http://example.invalid/", "https://example.invalid/a/b"):
                r = subprocess.run([sys.executable, str(CAPTURE), "--out", str(out), "--probe", "/nonexistent/probe",
                                    "--tastir", "/nonexistent/tastir", url], capture_output=True, text=True)
                self.assertEqual(r.returncode, 2, r.stderr)
                self.assertIn("--allow-live", r.stderr)
            self.assertFalse((out / "index.jsonl").exists(), "nothing may be recorded or run")
            self.assertEqual(list(out.iterdir()), [])
        finally:
            shutil.rmtree(out, ignore_errors=True)


@unittest.skipUnless(TASTIR, "tastir binary not found (set TASTIR_BIN)")
class CaptureLocal(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.out = Path(tempfile.mkdtemp(prefix="r2-corpus-"))
        cls.pages = [PAGES / "rtl-page.html", PAGES / "bidi-line.html", PAGES / "arabic-wrap.html"]
        t0 = time.time()
        cls.first = run_capture("--out", cls.out, "--no-system-fonts", *cls.pages)
        cls.first_seconds = time.time() - t0

    @classmethod
    def tearDownClass(cls):
        shutil.rmtree(cls.out, ignore_errors=True)

    def folders(self):
        return sorted(p for p in self.out.iterdir() if p.is_dir())

    def test_three_pages_captured(self):
        self.assertEqual(self.first.returncode, 0, self.first.stderr)
        fs = self.folders()
        self.assertEqual(len(fs), 3)
        slugs = sorted(f.name.rsplit("--", 1)[0] for f in fs)
        self.assertEqual(slugs, ["arabic-wrap", "bidi-line", "rtl-page"])
        for f in fs:
            cj = json.loads((f / "capture.json").read_text(encoding="utf-8"))
            self.assertEqual(cj["format"], "tastir.r2.capture/0.1")
            self.assertTrue(f.name.endswith("--" + cj["capture_id"]))
            self.assertFalse(cj["live"])
            self.assertRegex(cj["captured_at"], r"^\d{4}-\d\d-\d\dT\d\d:\d\d:\d\dZ$")
            for name in ("fragment.json", "scene.json", "viewport.png"):
                self.assertIn(name, cj["files"])
                self.assertTrue((f / name).is_file())
            self.assertEqual(cj["options"]["viewport"], "1280x900")
            self.assertEqual(cj["document_sha256"], json.loads((f / "fragment.json").read_text())["source"]["sha256"])
            # capture.json exact serialisation
            raw = (f / "capture.json").read_text(encoding="utf-8")
            self.assertEqual(raw, json.dumps(cj, sort_keys=True, ensure_ascii=False, indent=1) + "\n")
            r = subprocess.run([str(TASTIR), "validate", str(f / "scene.json")], capture_output=True, text=True)
            self.assertEqual(r.returncode, 0, r.stderr)
        index = [json.loads(l) for l in (self.out / "index.jsonl").read_text().splitlines()]
        self.assertEqual([e["status"] for e in index[:3]], ["new"] * 3)

    def test_determinism_and_verify(self):
        before = {f.name: f for f in self.folders()}
        r = run_capture("--out", self.out, "--no-system-fonts", *self.pages)
        self.assertEqual(r.returncode, 0, r.stderr)
        self.assertEqual(sorted(f.name for f in self.folders()), sorted(before))
        index = [json.loads(l) for l in (self.out / "index.jsonl").read_text().splitlines()]
        self.assertEqual([e["status"] for e in index[-3:]], ["unchanged"] * 3)
        self.assertEqual({e["dir"] for e in index[-3:]}, set(before))
        v = subprocess.run([sys.executable, str(CAPTURE), "--verify", str(self.out)], capture_output=True, text=True)
        self.assertEqual(v.returncode, 0, v.stdout + v.stderr)

    def test_verify_fails_after_byte_change(self):
        copy = Path(tempfile.mkdtemp(prefix="r2-corpus-copy-"))
        try:
            shutil.copytree(self.out, copy, dirs_exist_ok=True)
            target = next(copy.glob("rtl-page--*")) / "scene.json"
            data = bytearray(target.read_bytes())
            data[len(data) // 2] ^= 0x01
            target.write_bytes(bytes(data))
            v = subprocess.run([sys.executable, str(CAPTURE), "--verify", str(copy)], capture_output=True, text=True)
            self.assertEqual(v.returncode, 1, v.stdout)
            self.assertIn("scene.json", v.stdout)
        finally:
            shutil.rmtree(copy, ignore_errors=True)

    def test_volatile_field_does_not_change_id_but_content_does(self):
        # elapsed_ms is the only fragment field excluded from the fingerprint
        sys.path.insert(0, str(COLLECT))
        import capture
        frag = next(self.out.glob("rtl-page--*")) / "fragment.json"
        obj = json.loads(frag.read_text())
        a = capture.normalise_fragment(frag.read_bytes())
        obj["diagnostics"]["elapsed_ms"] += 12345
        b = capture.normalise_fragment(json.dumps(obj).encode())
        self.assertEqual(a, b)
        obj["page"]["language"] = "zz"
        self.assertNotEqual(a, capture.normalise_fragment(json.dumps(obj).encode()))

    def test_missing_input_is_recorded_as_failed(self):
        out = Path(tempfile.mkdtemp())
        try:
            r = run_capture("--out", out, "--no-system-fonts", "/nonexistent/page.html")
            self.assertEqual(r.returncode, 1)
            e = json.loads((out / "index.jsonl").read_text().splitlines()[0])
            self.assertEqual(e["status"], "failed")
            self.assertIn("not found", e["reason"])
        finally:
            shutil.rmtree(out, ignore_errors=True)


if __name__ == "__main__":
    unittest.main()
