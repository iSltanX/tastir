#!/usr/bin/env python3
"""Regenerate the browser-free test fixtures from the two pipeline-test pages (needs the probe,
Chromium headless shell build 1255 and target/debug/tastir):

    python3 -I research/v0/tests/make_fixtures.py

For each of tests/pages/cards-{ar,la}.html it measures the page, checks it under its contract and
writes a reduced copy of the scene, the fragment and the findings to tests/fixtures/ (only the
fields the planting tool reads), so that the unit tests run without a browser. The fixtures are
measurements of pages an agent wrote for testing; they are not V0 data.
"""

from __future__ import annotations

import os
import sys
import tempfile
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parent))

from tastir_v0 import pipeline  # noqa: E402
from tastir_v0.common import read_json, write_json  # noqa: E402

KEEP_COMPUTED = (
    "position", "display", "box-sizing", "direction",
    "margin-top", "margin-right", "margin-bottom", "margin-left",
    "padding-top", "padding-right", "padding-bottom", "padding-left",
)


def reduce_scene(scene: dict) -> dict:
    els = []
    for e in scene["elements"]:
        g = {}
        for k in ("layout", "ink"):
            r = (e.get("geometry") or {}).get(k)
            if isinstance(r, dict) and isinstance(r.get("rect"), dict):
                g[k] = {"rect": r["rect"]}
        x = {k: e[k] for k in ("id", "parent", "direction", "tag", "kind") if k in e}
        x["geometry"] = g
        t = e.get("text")
        if t:
            x["text"] = {
                "content": t.get("content", ""),
                "lines": [{"layout": ln.get("layout")} for ln in t.get("lines", [])],
                "runs": [{"font": r.get("font"), "font_size": r.get("font_size")} for r in t.get("runs", [])],
            }
        els.append(x)
    return {
        "format": scene["format"],
        "root_frame": scene["root_frame"],
        "frames": scene["frames"],
        "fonts": [{"id": f["id"], "family": f.get("family")} for f in scene.get("fonts", [])],
        "elements": els,
        "_note": "reduced for tests (research/v0/tests/make_fixtures.py); not a valid tastir.scene document",
    }


def reduce_fragment(frag: dict) -> dict:
    return {
        "elements": [
            {"id": e["id"], "parent": e.get("parent"),
             "computed": {k: v for k, v in (e.get("computed") or {}).items() if k in KEEP_COMPUTED}}
            for e in frag["elements"]
        ],
        "_note": "reduced for tests; not a valid probe fragment",
    }


def main() -> int:
    tools = pipeline.Tools()
    tools.viewport = (1280, 800)
    out = HERE / "fixtures"
    with tempfile.TemporaryDirectory() as tmp:
        for k in ("ar", "la"):
            page = HERE / "pages" / f"cards-{k}.html"
            m = pipeline.measure(page, tmp, f"cards-{k}", tools)
            if not m.ok:
                print(m.error, file=sys.stderr)
                return 1
            c = pipeline.check(m.scene, HERE / "pages" / f"cards-{k}.contract.json",
                               os.path.join(tmp, f"cards-{k}.findings.json"), tools)
            if not c.ok:
                print(c.error, file=sys.stderr)
                return 1
            write_json(out / f"cards-{k}.scene.json", reduce_scene(read_json(m.scene)))
            write_json(out / f"cards-{k}.fragment.json", reduce_fragment(read_json(m.fragment)))
            findings = read_json(c.findings)
            findings["scene"]["uri"] = f"cards-{k}.scene.json (reduced)"
            findings["contract"]["uri"] = f"research/v0/tests/pages/cards-{k}.contract.json"
            write_json(out / f"cards-{k}.findings.json", findings)
            print(f"cards-{k}: {c.summary}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
