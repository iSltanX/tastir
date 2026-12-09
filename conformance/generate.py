"""Generate the conformance suite (cases, documents, fonts) from the read-only research archive.

Deterministic and re-runnable: the same archive gives byte-identical output, with no absolute
paths and no timestamps. It needs the oracle's dependencies plus numpy and pillow (the D2 raster
measurement), so run it with the research environment:

    research/.venv/bin/python conformance/generate.py           # rewrite cases/, documents/, fonts/
    research/.venv/bin/python conformance/generate.py --check   # generate to a temp dir and diff

The expected values of `measure-text` come from the oracle and are cross-checked against D1's Rust
output (the generator fails on any difference). The expected values of `ink-prediction` are measured
on the Chromium raster. The expected statuses of `check` come from the research labels, never from
the oracle.
"""
import argparse
import hashlib
import json
import shutil
import sys
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "oracle"))

import numpy as np  # noqa: E402
from PIL import Image  # noqa: E402

from lutea_oracle.text import load_font, measure_text  # noqa: E402

VG = ROOT / "research/archive/visual-geometry"
D1 = ROOT / "research/decisive/d1-kernel-parity"
D2 = ROOT / "research/decisive/d2-arabic-ink-in-browser"
FONT_SRC = VG / "type/fonts"
FONT_FILES = ["IBMPlexSansArabic-Regular.otf", "NotoSansArabic.ttf", "IBMPlexSans-Regular.otf"]
FONT_LICENSES = {
    "IBMPlexSansArabic-Regular.otf": "Plex-OFL.txt",
    "IBMPlexSans-Regular.otf": "Plex-OFL.txt",
    "NotoSansArabic.ttf": "Noto-OFL.txt",
}
GENERATED = ("cases", "documents", "fonts")


def rel(path):
    return path.relative_to(ROOT).as_posix()


def dump(obj):
    return json.dumps(obj, indent=2, ensure_ascii=False) + "\n"


class Writer:
    def __init__(self, out):
        self.out = out
        for d in GENERATED:
            shutil.rmtree(out / d, ignore_errors=True)

    def json(self, relpath, obj):
        self.bytes(relpath, dump(obj).encode("utf-8"))

    def bytes(self, relpath, data):
        path = self.out / relpath
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_bytes(data)


# ---------------------------------------------------------------- scripts

def scripts_of(text):
    """ISO 15924 scripts of a text by Unicode block: Arabic blocks -> Arab, Latin letters and ASCII
    digits -> Latn. Punctuation and spaces count for neither; Arabic-Indic digits are Arab."""
    found = set()
    for ch in text:
        cp = ord(ch)
        if 0x0600 <= cp <= 0x06FF or 0x0750 <= cp <= 0x077F or 0x08A0 <= cp <= 0x08FF \
                or 0xFB50 <= cp <= 0xFDFF or 0xFE70 <= cp <= 0xFEFF:
            found.add("Arab")
        elif ch.isascii() and ch.isalnum() or 0x00C0 <= cp <= 0x024F:
            found.add("Latn")
    return sorted(found)


# ---------------------------------------------------------------- fonts

def gen_fonts(w):
    rows = []
    for name in FONT_FILES:
        data = (FONT_SRC / name).read_bytes()
        w.bytes(f"fonts/{name}", data)
        rows.append((name, hashlib.sha256(data).hexdigest(), FONT_LICENSES[name]))
    for lic in sorted(set(FONT_LICENSES.values())):
        w.bytes(f"fonts/{lic}", (FONT_SRC / lic).read_bytes())
    lines = [
        "# خطوط حزمة المطابقة",
        "",
        "نسخ حرفية من `research/archive/visual-geometry/type/fonts/` (المصدر للقراءة فقط). كل الخطوط مرخَّصة "
        "بترخيص SIL Open Font License 1.1، ونصوص الترخيص بجوارها. تحقق منها بـ`shasum -a 256 *.otf *.ttf`.",
        "",
        "| الملف | SHA-256 | الترخيص | نص الترخيص |",
        "|---|---|---|---|",
    ]
    for name, digest, lic in rows:
        lines.append(f"| `{name}` | `{digest}` | SIL OFL 1.1 | `{lic}` |")
    lines.append("")
    w.bytes("fonts/README.md", "\n".join(lines).encode("utf-8"))


# ---------------------------------------------------------------- measure-text (D1)

TOL_MEASURE = {
    "value": 1e-6, "unit": "font-unit",
    "reason": "D1 measured a maximum difference of 4.5e-13 font units between Rust and HarfBuzz+fontTools; "
    "1e-6 leaves room for float noise and none for a real geometry difference",
}


def utf8_to_codepoint(text):
    """harfrust reports clusters as UTF-8 byte offsets; the scene and the oracle count code points."""
    m, off = {}, 0
    for i, ch in enumerate(text):
        m[off] = i
        off += len(ch.encode("utf-8"))
    return m


def maxdiff(a, b):
    if a is None or b is None:
        return 0.0 if a is None and b is None else float("inf")
    return max(abs(x - y) for x, y in zip(a, b))


def gen_measure_text(w):
    corpus = json.loads((D1 / "corpus.json").read_text(encoding="utf-8"))
    native = {c["id"]: c for c in json.loads((D1 / "results/native.json").read_text(encoding="utf-8"))["cases"]}
    problems, worst, n = [], 0.0, 0
    for c in corpus["cases"]:
        out = measure_text({"font": str(FONT_SRC / c["font"]), "text": c["text"]})
        rust = native[c["id"]]
        m = utf8_to_codepoint(c["text"])
        rust_glyphs = [[g[0], m[g[1]], *g[2:]] for g in rust["glyphs"]]
        d_ink, d_ctl = maxdiff(out["ink"], rust["tight"]), maxdiff(out["control"], rust["control"])
        worst = max(worst, d_ink, d_ctl)
        if rust_glyphs != out["glyphs"] or rust["advance"] != out["advance"] or max(d_ink, d_ctl) > 1e-6:
            problems.append((c["id"], c["text"], c["font"]))
        case_id = f"mt-{c['id']}"
        w.json(f"cases/measure-text/{case_id}.json", {
            "id": case_id,
            "kind": "measure-text",
            "scripts": scripts_of(c["text"]),
            "source": f"research/decisive/d1-kernel-parity/corpus.json#{c['id']}",
            "input": {"font": f"conformance/fonts/{c['font']}", "text": c["text"]},
            "expected": out,
            "tolerance": {"ink": TOL_MEASURE, "control": TOL_MEASURE},
            "annotations": {"cross_checked_against": "research/decisive/d1-kernel-parity/results/native.json (harfrust 0.16.2 + skrifa)"},
        })
        n += 1
    if problems:
        sys.exit(f"D1 cross-check FAILED for {len(problems)} cases, first: {problems[:5]}")
    print(f"measure-text: {n} cases; oracle vs D1 Rust: glyphs and advance identical, worst ink/control difference {worst:.3g} font units")


# ---------------------------------------------------------------- ink-prediction (D2)

TOL_INK = {
    "value": 0.75, "unit": "css-px",
    "reason": "D2 observed a maximum edge error of 0.62 px and a 95th percentile of 0.55 px between the analytic "
    "prediction and the Chromium raster (macOS, Chromium 159, device pixel ratio 4, threshold luminance 128)",
}
THRESH = 128  # luminance < 128, as in D2 analyze.py


def measured_ink(img, box, dpr):
    """Ink edges in CSS px measured on the raster (D2 analyze.py): pixel i covers [i, i+1)."""
    l, t, r, b = box
    pad = 4
    x0, y0 = int(np.floor((l - pad) * dpr)), int(np.floor((t - pad) * dpr))
    x1, y1 = int(np.ceil((r + pad) * dpr)), int(np.ceil((b + pad) * dpr))
    ys, xs = np.nonzero(img[y0:y1, x0:x1] < THRESH)
    return [(x0 + xs.min()) / dpr, (y0 + ys.min()) / dpr, (x0 + xs.max() + 1) / dpr, (y0 + ys.max() + 1) / dpr]


def gen_ink_prediction(w):
    probe = json.loads((D2 / "results/probe.json").read_text(encoding="utf-8"))
    dpr = probe["dpr"]
    img = np.asarray(Image.open(D2 / "results/page@4x.png").convert("L"))
    files = {"plex_ar": FONT_FILES[0], "noto_ar": FONT_FILES[1], "plex_la": FONT_FILES[2]}
    for btn in probe["buttons"]:
        key, size, _ = btn["id"].rsplit("-", 2)
        font_path = f"conformance/fonts/{files[key]}"
        case_id = f"ip-{btn['id']}"
        w.json(f"cases/ink-prediction/{case_id}.json", {
            "id": case_id,
            "kind": "ink-prediction",
            "scripts": scripts_of(btn["text"]),
            "source": f"research/decisive/d2-arabic-ink-in-browser/results/probe.json#{btn['id']} + page@4x.png",
            "input": {
                "font": font_path,
                "text": btn["text"],
                "font_size": int(size),
                "units_per_em": load_font(str(FONT_SRC / files[key])).units_per_em,
                "origin": {"x": btn["run"][0], "y": btn["baseline"]},
            },
            "expected": {"ink": measured_ink(img, btn["box"], dpr)},
            "tolerance": {"ink": TOL_INK},
            "annotations": {
                "button_box": btn["box"],
                "chromium": probe["chromium"],
                "device_pixel_ratio": dpr,
                "ink_threshold_luminance": THRESH,
            },
        })
    print(f"ink-prediction: {len(probe['buttons'])} cases")


# ---------------------------------------------------------------- check

GRID_TOLERANCE = {
    "value": 0.5, "unit": "css-px",
    "reason": "half a CSS pixel absorbs sub-pixel layout rounding; assumption ا-2, measured in gate V0",
}


def mirror_rect(r, ext):
    return {"x0": ext["x0"] + ext["x1"] - r["x1"], "y0": r["y0"], "x1": ext["x0"] + ext["x1"] - r["x0"], "y1": r["y1"]}


def mirror_scene(scene):
    """RTL mirror: every rect is reflected about the root frame's extent; each element keeps its own
    `direction`. Only what the research scenes contain is supported (known origins or shaped text are not)."""
    root = next(f for f in scene["frames"] if f["id"] == scene["root_frame"])
    ext = root["extent"]
    assert len(scene["frames"]) == 1, "mirror_scene supports a single-frame scene"
    doc = json.loads(json.dumps(scene))
    doc["frames"][0]["direction"] = "rtl"
    for el in doc["elements"]:
        assert el["frame"] == root["id"]
        if el.get("clip"):
            el["clip"] = mirror_rect(el["clip"], ext)
        for key, g in el["geometry"].items():
            if isinstance(g, dict) and "rect" in g:
                g["rect"] = mirror_rect(g["rect"], ext)
        for line in (el.get("text") or {}).get("lines", []):
            line["layout"] = mirror_rect(line["layout"], ext)
        for run in (el.get("text") or {}).get("runs", []):
            if "unknown" not in run["origin"] or run.get("shaping") or run.get("ink"):
                raise SystemExit("mirror_scene: a run with a known origin, shaping or ink is not supported")
    src = doc["source"]
    src.pop("sha256", None)
    src["uri"] = f"{src.get('uri', 'scene')} (synthetic RTL mirror)"
    adapter = doc["adapter"]
    adapter["name"] = f"conformance/generate.py mirror of: {adapter['name']}"
    adapter["version"] = "P0.2"
    return doc


def members(contract):
    """(rule, element) for every rule x role member, in contract order, without repeats."""
    roles = {r["id"]: r["select"]["elements"] for r in contract["roles"]}
    pairs = []
    for rule in contract["rules"]:
        seen = set()
        for role in rule["applies_to"]:
            for el in roles[role]:
                if el not in seen:
                    seen.add(el)
                    pairs.append((rule["id"], el))
    return pairs


def findings(contract, overrides):
    rows = [{"rule": r, "element": e, "status": overrides.get((r, e), "pass")} for r, e in members(contract)]
    return sorted(rows, key=lambda f: (f["rule"], f["element"]))


def check_pair(w, name, scripts, source, scene_ref, contract_ref, scene, contract, expected, annotations):
    """Write the LTR case and its RTL mirror (same contract, mirrored scene, identical expected)."""
    mirror_ref = scene_ref.replace(".scene.json", ".rtl.scene.json")
    w.json(mirror_ref.removeprefix("conformance/"), mirror_scene(scene))
    ltr_id, rtl_id = f"ck-{name}-ltr", f"ck-{name}-rtl"
    for case_id, direction, ref in ((ltr_id, "ltr", scene_ref), (rtl_id, "rtl", mirror_ref)):
        ann = dict(annotations)
        ann["direction"] = direction  # mirror bookkeeping only; the oracle reads the scene's root frame
        if direction == "rtl":
            ann["mirror_of"] = ltr_id
        w.json(f"cases/check/{case_id}.json", {
            "id": case_id,
            "kind": "check",
            "scripts": scripts,
            "source": source,
            "input": {"scene": {"$ref": ref}, "contract": {"$ref": contract_ref}},
            "expected": {"rule_types": sorted({r["kind"]["type"] for r in contract["rules"]}), "findings": expected},
            "tolerance": {},
            "annotations": ann,
        })


def gen_check(w):
    examples = ROOT / "examples/research"
    contract_ref = "conformance/documents/research-template.contract.json"
    contract_bytes = (examples / "template.contract.json").read_bytes()
    w.bytes("documents/research-template.contract.json", contract_bytes)
    contract = json.loads(contract_bytes)
    # Truth of the research fixtures (fixtures/truth.json): the drift injects exactly these three defects.
    truth = json.loads((VG / "fixtures/truth.json").read_text(encoding="utf-8"))
    assert truth["drift"] == {"panel-1.x": 4, "title.x": 8, "label-2.font-size": 2}
    drift = {("grid.panels", "panel-1"): "violation", ("grid.masthead", "title"): "violation",
             ("type.sizes", "label-2"): "violation"}
    n = 0
    for name, overrides in (("clean", {}), ("drift", drift), ("alternate", {})):
        scene_bytes = (examples / f"{name}.scene.json").read_bytes()
        ref = f"conformance/documents/research-{name}.scene.json"
        w.bytes(f"documents/research-{name}.scene.json", scene_bytes)
        check_pair(
            w, f"research-{name}", ["Arab", "Latn"],
            f"research/archive/visual-geometry/results/browser.json#scenes.{name} + fixtures/truth.json "
            "(via examples/research)",
            ref, contract_ref, json.loads(scene_bytes), contract, findings(contract, overrides),
            {"sample": name, "violations_injected": sorted(f"{r}/{e}" for r, e in overrides)},
        )
        n += 2

    # ---- the 30 challenge cases
    labels = json.loads((VG / "fixtures/challenge.json").read_text(encoding="utf-8"))
    results = json.loads((VG / "results/challenges.json").read_text(encoding="utf-8"))["scenes"]
    browser = json.loads((VG / "results/browser.json").read_text(encoding="utf-8"))
    width, height = browser["viewport"]
    grid = contract["system"]["grids"][0]
    challenge_contract = {
        "format": "lutea.contract/0.1",
        "id": "challenge-template",
        "description": "The research template reduced to what the challenge scenes measure: the four panels and "
        "the grid rule. The challenge scenes carry layout boxes only, no text.",
        "profile": contract["profile"],
        "system": {"grids": contract["system"]["grids"]},
        "roles": [{"id": "panel", "select": {"elements": [f"panel-{k}" for k in range(4)]}}],
        "rules": [{
            "id": "grid.panels", "applies_to": ["panel"],
            "kind": {"type": "align-edge", "edge": "inline-start", "geometry": "layout",
                     "target": {"kind": "grid", "grid": grid["id"], "lines": "column-start"}},
            "tolerance": GRID_TOLERANCE,
        }],
    }
    exception_contract = json.loads(json.dumps(challenge_contract))
    exception_contract["id"] = "challenge-template-with-exception"
    exception_contract["description"] += (" A declared exception covers panel-1: this is how the research's "
                                          "`override` (a designer-annotated, intended offset) is expressed.")
    exception_contract["exceptions"] = [{
        "rule": "grid.panels", "select": {"elements": ["panel-1"]},
        "reason": "the designer declared this panel's offset from the column line as intended (legal exception)",
    }]
    w.json("documents/challenge.contract.json", challenge_contract)
    w.json("documents/challenge-exception.contract.json", exception_contract)
    adapter = {
        "name": "visual-geometry research probe (experiments/challenge-render.cjs)",
        "version": "research archive 2026-12-09",
        "engine": f"Chromium {browser['engine']} via Playwright {browser['playwright']} (engine as recorded in "
                  "browser.json; challenges.json does not record its own)",
        "platform": f"{browser['platform']} {browser['arch']}",
    }
    extent = {"x0": 0, "y0": 0, "x1": width, "y1": height}
    assert len(labels) == 30 and set(results) == {c["case"] for c in labels}
    for c in labels:
        ch = c["change"]
        assert ch["id"] == "panel-1" and ch["property"] == "left"
        boxes = results[c["case"]]
        by_id = {b["id"]: b for b in boxes}
        assert by_id["panel-1"]["x"] == 208 + ch["delta"] and [by_id[f"panel-{k}"]["x"] for k in (0, 2, 3)] == [48, 368, 528]
        scene = {
            "format": "lutea.scene/0.1",
            "source": {"media": "html",
                       "uri": f"research/archive/visual-geometry/fixtures/{c['source']}.html "
                              f"(panel-1 left += {ch['delta']}px in the browser, case {c['case']})"},
            "adapter": adapter,
            "root_frame": "page",
            "frames": [{"id": "page", "unit": "css-px", "y_axis": "down", "direction": "ltr", "transform": [1, 0, 0, 1, 0, 0],
                        "device_pixel_ratio": browser["deviceScaleFactor"], "extent": extent}],
            "elements": [{
                "id": b["id"], "kind": "box", "anchor": {"kind": "css-selector", "selector": f"#{b['id']}"},
                "frame": "page", "paint_order": order, "tag": "div", "direction": "ltr",
                "geometry": {"layout": {"rect": {"x0": b["x"], "y0": b["y"], "x1": b["x"] + b["w"], "y1": b["y"] + b["h"]},
                                        "source": "adapter"},
                             "ink": {"unknown": "not-computed"}},
            } for order, b in enumerate(boxes)],
        }
        has_exception = c["override"] > 0
        # Contract semantics, from the research label alone: the offset is `delta` px against a 0.5 px tolerance.
        if has_exception:
            status = "abstain"
        else:
            status = "violation" if ch["delta"] > GRID_TOLERANCE["value"] else "pass"
        used = exception_contract if has_exception else challenge_contract
        used_ref = "conformance/documents/" + ("challenge-exception.contract.json" if has_exception else "challenge.contract.json")
        scene_ref = f"conformance/documents/challenge-{c['case']}.scene.json"
        w.json(f"documents/challenge-{c['case']}.scene.json", scene)
        check_pair(
            w, f"challenge-{c['case']}", ["Arab"] if c["lang"] == "ar" else ["Latn"],
            f"research/archive/visual-geometry/fixtures/challenge.json#{c['case']} + results/challenges.json#scenes.{c['case']}",
            scene_ref, used_ref, scene, used, findings(used, {("grid.panels", "panel-1"): status}),
            {"case": c["case"], "truth_issue": c["truth_issue"], "override": c["override"], "lang": c["lang"],
             "family": c["family"], "change": ch},
        )
        n += 2
    print(f"check: {n} cases ({n // 2} LTR + {n // 2} RTL mirrors)")


# ---------------------------------------------------------------- main

def generate(out):
    w = Writer(out)
    gen_fonts(w)
    gen_measure_text(w)
    gen_ink_prediction(w)
    gen_check(w)


def tree(path):
    return {p.relative_to(path).as_posix(): p.read_bytes() for d in GENERATED if (path / d).exists()
            for p in sorted((path / d).rglob("*")) if p.is_file()}


def main():
    ap = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    ap.add_argument("--check", action="store_true", help="generate to a temp dir and compare, without rewriting")
    args = ap.parse_args()
    if not args.check:
        generate(ROOT / "conformance")
        return
    with tempfile.TemporaryDirectory() as tmp:
        generate(Path(tmp))
        fresh, current = tree(Path(tmp)), tree(ROOT / "conformance")
    diff = sorted(k for k in set(fresh) | set(current) if fresh.get(k) != current.get(k))
    if diff:
        sys.exit(f"conformance/ differs from a fresh generation in {len(diff)} files, first: {diff[:5]}")
    print(f"consistent: {len(fresh)} generated files identical to a fresh generation")


if __name__ == "__main__":
    main()
