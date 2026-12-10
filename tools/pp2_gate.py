"""PP.2 acceptance in Chromium (docs/roadmap.md §MP, docs/adr/0017-typographic-planning.md).

Two questions, measured on pages generated from contracts that `tastir plan` wrote:

1. **No ink collision.** Every text of the extended D1 corpus (conformance/corpus/plan.json `lines`) and
   of the planning corpora (`corpus-ink/v1`) is a line of its own, set in the font of its script at the
   planned size, one block under the other at the line height under test: the planned one (rounded to a
   4 px rhythm, and unrounded), and the common defaults `normal` and `1.2`. Chromium draws them; each
   line's ink is read alone from the raster (plan-measure.ts shoots every third line at a time, at DPR 4,
   luminance < 128 as in D2). Reported per font and line height: the consecutive pairs whose inks share
   a pixel (a collision), the smallest gap between the ink of a line and of the next, and the gap the
   worst pair of the corpus would have (the deepest ink below a baseline over the highest above one,
   whatever the order of the lines). A text with characters the font does not map is drawn by Chromium
   in a fallback font that the plan never saw (the Roboto Flex of the suite is a subset); its pairs are
   counted apart, and the verdict is on the texts the font covers.
2. **Line estimates.** Every paragraph of the corpus is set at 160, 240, 320 and 480 px; the lines
   Chromium makes are counted and compared with `line-count.estimate/1` (the `max-lines` items of the
   plan report, one role per paragraph). The roadmap asks for 95% within one line.

Usage (research Python: numpy, Pillow, fontTools):
  research/.venv/bin/python -I tools/pp2_gate.py prepare <work> --tastir target/release/tastir
  node probe/tools/plan-measure.ts <work>/jobs.json <work>/measured
  research/.venv/bin/python -I tools/pp2_gate.py analyze <work> [--out summary.json]
`scripts/pp2-gate.sh` runs the three. `analyze` exits 1 when a planned line height collides or the line
estimates miss the 95% bar, 0 otherwise.
"""
import argparse
import hashlib
import json
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
CORPUS = json.loads((ROOT / "conformance/corpus/plan.json").read_text(encoding="utf-8"))
INK = json.loads((ROOT / "conformance/corpus/typeset.json").read_text(encoding="utf-8"))["ink_corpora"]
PROFILE = ROOT / "examples/profiles/ui.profile.json"

# (instance, font file, variation location, script)
INSTANCES = [
    ("plex_ar", "IBMPlexSansArabic-Regular.otf", {}, "Arab"),
    ("noto_ar", "NotoSansArabic.ttf", {}, "Arab"),
    ("noto_ar_w700", "NotoSansArabic.ttf", {"wght": 700}, "Arab"),
    ("amiri", "Amiri-Regular.ttf", {}, "Arab"),
    ("plex_la", "IBMPlexSans-Regular.otf", {}, "Latn"),
    ("noto_sans", "NotoSans-Regular.ttf", {}, "Latn"),
    ("noto_serif", "NotoSerif-Regular.ttf", {}, "Latn"),
    ("source_sans", "SourceSansPro-Regular.ttf", {}, "Latn"),
    ("roboto_flex", "RobotoFlex.subset.ttf", {}, "Latn"),
]
WIDTHS = [160, 240, 320, 480]
CHUNK = 20
THRESH = 128
VARIANTS = ("planned", "planned-unrounded", "normal", "1.2")


def font_path(name):
    return ROOT / "conformance/fonts" / name


def langs(script):
    return ["ar", "fa", "ur"] if script == "Arab" else ["la"]


def paragraphs(script):
    return [p for p in CORPUS["paragraphs"] if p["lang"] in langs(script)]


def lines(script):
    """Every text of the extended D1 corpus in the script, then the planning corpora, once each."""
    out = []
    names = ["ar-stacking", "fa", "ur"] if script == "Arab" else ["la"]
    for t in [t for g in langs(script) for t in CORPUS["lines"][g]] + [t for n in names for t in INK[n]]:
        if t not in out:
            out.append(t)
    return out


def intent(inst, file, variations, script, rhythm):
    lang = "ar" if script == "Arab" else "en"
    paras = paragraphs(script)
    content = [{"role": "body", "lang": p["lang"] if script == "Arab" else "en", "text": p["text"]} for p in paras]
    roles = [{"id": "body", "select": {"css": [".l"]}, "type_step": 0}]
    for p in paras:
        roles.append({"id": f"p-{p['id']}", "type_step": 0})
        content.append({"role": f"p-{p['id']}", "lang": p["lang"] if script == "Arab" else "en", "text": p["text"]})
    choices = {
        "type_scale": {"unit": "css-px", "definition": {"method": "modular", "base": 16, "ratio": 1.25, "min_step": -1, "max_step": 3},
                       "rounding": {"step": 1, "mode": "nearest"}},
        "line_height": {"clearance": {"value": 1, "unit": "css-px"}},
    }
    if rhythm:
        choices["rhythm"] = {"unit": "css-px", "step": 4, "origin": 0}
    path = font_path(file)
    font = {"id": "text", "family": "PlanFont", "scripts": [script], "file": str(path),
            "sha256": hashlib.sha256(path.read_bytes()).hexdigest()}
    if variations:
        font["variations"] = variations
    return {
        "format": "tastir.intent/0.1", "id": f"pp2-{inst}", "profile": {"id": "ui", "version": "0"}, "medium": "html",
        "direction": "rtl" if script == "Arab" else "ltr",
        "space": {"kind": "breakpoints", "unit": "css-px", "entries": [{"id": "page", "inline_size": 900}]},
        "scripts": [{"script": script, "languages": ["ar", "fa", "ur"] if script == "Arab" else ["en"]}],
        "fonts": [font], "roles": roles, "content": content, "choices": choices,
        "constraints": [{"id": "body.no-collision", "kind": {"type": "no-ink-collision", "roles": ["body"]}}] + [
            {"id": f"lines-{w}", "kind": {"type": "max-lines", "roles": [r["id"] for r in roles[1:]], "lines": 1,
                                          "inline_size": {"value": w, "unit": "px"}}} for w in WIDTHS],
    }


def style(file, variations, size, line_height):
    fvs = ", ".join(f'"{k}" {v}' for k, v in variations.items()) or "normal"
    url = font_path(file).as_uri()
    return f"""<style>
@font-face {{ font-family: "PlanFont"; src: url("{url}"); }}
html, body {{ margin: 0; background: #fff; }}
body {{ padding: 48px 32px; }}
.l, p {{ font-family: "PlanFont"; font-size: {size}px; line-height: {line_height}; color: #000;
  font-variation-settings: {fvs}; font-kerning: normal; }}
.l {{ white-space: nowrap; }}
.m {{ display: inline-block; width: 0; height: 0; vertical-align: baseline; }}
p {{ margin: 0 0 24px; }}
body.show-0 .l:not(.c0), body.show-1 .l:not(.c1), body.show-2 .l:not(.c2) {{ color: transparent; }}
</style>"""


def esc(t):
    return t.replace("&", "&amp;").replace("<", "&lt;").replace(">", "&gt;")


def prepare(work, tastir):
    work.mkdir(parents=True, exist_ok=True)
    (work / "intents").mkdir(exist_ok=True)
    (work / "pages").mkdir(exist_ok=True)
    jobs, plan_index = [], {}
    for inst, file, variations, script in INSTANCES:
        reports = {}
        for kind, rhythm in (("planned", True), ("planned-unrounded", False)):
            ipath = work / "intents" / f"{inst}-{kind}.intent.json"
            ipath.write_text(json.dumps(intent(inst, file, variations, script, rhythm), ensure_ascii=False, indent=1))
            rpath = work / "intents" / f"{inst}-{kind}.plan.json"
            r = subprocess.run([tastir, "plan", str(ipath), "--profile", str(PROFILE), "--out", str(rpath)],
                               capture_output=True, text=True)
            if r.returncode not in (0, 1):
                sys.exit(f"tastir plan {ipath}: {r.stderr}")
            reports[kind] = json.loads(rpath.read_text(encoding="utf-8"))
        tok = reports["planned"]["contract"]["tokens"]
        size = tok["font.size.body"]["$value"]["value"]
        lh = {k: reports[k]["contract"]["tokens"]["line-height.body"]["$value"]["value"] for k in reports}
        estimates = {}
        for f in reports["planned"]["feasibility"]:
            if f["constraint"].startswith("lines-") and f.get("value"):
                estimates[f"{f['subject'][2:]}@{f['constraint'][6:]}"] = f["value"]["value"]
        minimum = next(f["limit"]["value"] for f in reports["planned"]["feasibility"] if f["constraint"] == "body.no-collision")
        plan_index[inst] = {"script": script, "size": size, "line_height": lh, "safe_minimum": minimum, "estimates": estimates}
        # Collision pages, per line height under test, CHUNK lines a page.
        texts = lines(script)
        for variant in VARIANTS:
            height = {"planned": f"{lh['planned']}px", "planned-unrounded": f"{lh['planned-unrounded']}px"}.get(variant, variant)
            for c in range(0, len(texts), CHUNK):
                pid = f"{inst}-{variant}-{c // CHUNK}"
                body = "".join(f'<div class="l c{k % 3}" data-k="{k}" dir="auto">{esc(t)}<i class="m"></i></div>\n'
                               for k, t in enumerate(texts[c:c + CHUNK]))
                html = f'<!doctype html><html><head><meta charset="utf-8">{style(file, variations, size, height)}</head><body class="show-0">\n{body}</body></html>\n'
                (work / "pages" / f"{pid}.html").write_text(html, encoding="utf-8")
                jobs.append({"id": pid, "html": str(work / "pages" / f"{pid}.html"), "kind": "collision",
                             "instance": inst, "variant": variant, "first": c, "texts": texts[c:c + CHUNK]})
        # The paragraphs at each width, at the planned line height.
        body = "".join(f'<p data-id="{p["id"]}@{w}" dir="auto" style="width: {w}px"><span>{esc(p["text"])}</span></p>\n'
                       for w in WIDTHS for p in paragraphs(script))
        pid = f"{inst}-paragraphs"
        html = f'<!doctype html><html><head><meta charset="utf-8">{style(file, variations, size, str(lh["planned"]) + "px")}</head><body>\n{body}</body></html>\n'
        (work / "pages" / f"{pid}.html").write_text(html, encoding="utf-8")
        jobs.append({"id": pid, "html": str(work / "pages" / f"{pid}.html"), "kind": "lines", "instance": inst})
    (work / "jobs.json").write_text(json.dumps({"pages": jobs}, ensure_ascii=False, indent=1))
    (work / "plans.json").write_text(json.dumps(plan_index, ensure_ascii=False, indent=1))
    print(f"prepared {len(jobs)} pages for {len(INSTANCES)} font instances in {work}")


def uncovered(file, text):
    """Characters of `text` the font does not map (Chromium draws them in a fallback font)."""
    from fontTools.ttLib import TTFont
    cmap = TTFont(font_path(file)).getBestCmap()
    return sorted({c for c in text if ord(c) not in cmap and c not in " ‌‍​‎‏"})


def line_inks(job, shot_dir, dpr):
    """Per line: its ink box in CSS px (or None), its baseline, and its device-pixel mask with offset."""
    import numpy as np
    from PIL import Image

    masks = [np.asarray(Image.open(shot_dir / s).convert("L")) < THRESH for s in job["shots"]]
    out = []
    base = [ln["baseline"] for ln in job["lines"]]
    for i, ln in enumerate(job["lines"]):
        r = i % 3
        same = [j for j in range(len(base)) if j % 3 == r]
        # Device rows nearest to this line's baseline among the lines drawn in the same shot.
        lo = 0 if same.index(i) == 0 else (base[same[same.index(i) - 1]] + base[i]) / 2
        hi = 1e9 if same.index(i) == len(same) - 1 else (base[i] + base[same[same.index(i) + 1]]) / 2
        y0, y1 = int(lo * dpr), min(int(hi * dpr), masks[r].shape[0])
        m = masks[r][y0:y1]
        ys, xs = np.nonzero(m)
        if len(ys) == 0:
            out.append({"ink": None, "baseline": ln["baseline"], "rows": (y0, y1), "mask": m})
            continue
        out.append({"ink": [xs.min() / dpr, (y0 + ys.min()) / dpr, (xs.max() + 1) / dpr, (y0 + ys.max() + 1) / dpr],
                    "baseline": ln["baseline"], "rows": (y0, y1), "mask": m})
    return out


def overlap(a, b):
    """Pixels inked by both lines (their masks are in the same page coordinates)."""
    import numpy as np
    y0, y1 = max(a["rows"][0], b["rows"][0]), min(a["rows"][1], b["rows"][1])
    if y1 <= y0:
        return 0
    ma = a["mask"][y0 - a["rows"][0]:y1 - a["rows"][0]]
    mb = b["mask"][y0 - b["rows"][0]:y1 - b["rows"][0]]
    return int(np.count_nonzero(ma & mb))


def analyze(work, out_path):
    measured = json.loads((work / "measured" / "measured.json").read_text())
    jobs = {j["id"]: j for j in json.loads((work / "jobs.json").read_text())["pages"]}
    plans = json.loads((work / "plans.json").read_text())
    files = {inst: (file, script) for inst, file, _v, script in INSTANCES}
    collisions, failures = [], []
    for inst, _file, _v, script in INSTANCES:
        for variant in VARIANTS:
            pages = sorted((j for j in jobs.values() if j["kind"] == "collision" and j["instance"] == inst
                            and j["variant"] == variant), key=lambda j: j["first"])
            pairs = hits = 0
            min_gap, worst_pair, pitches, fallback_hits = None, None, set(), 0
            ascs, descs, covered_ascs, covered_descs = [], [], [], []
            uncovered_texts = set()
            for j in pages:
                m = measured[j["id"]]
                inks = line_inks(m, work / "measured", m["dpr"])
                for k in range(1, len(m["lines"])):
                    pitches.add(round(m["lines"][k]["baseline"] - m["lines"][k - 1]["baseline"], 4))
                for k, ink in enumerate(inks):
                    if ink["ink"] is not None:
                        a, d = ink["baseline"] - ink["ink"][1], ink["ink"][3] - ink["baseline"]
                        ascs.append((a, j["texts"][k]))
                        descs.append((d, j["texts"][k]))
                        if uncovered(files[inst][0], j["texts"][k]):
                            uncovered_texts.add(j["texts"][k])
                        else:
                            covered_ascs.append((a, j["texts"][k]))
                            covered_descs.append((d, j["texts"][k]))
                for k in range(len(inks) - 1):
                    a, b = inks[k], inks[k + 1]
                    if a["ink"] is None or b["ink"] is None:
                        continue
                    pairs += 1
                    gap = b["ink"][1] - a["ink"][3]
                    if min_gap is None or gap < min_gap:
                        min_gap, worst_pair = gap, [j["texts"][k], j["texts"][k + 1]]
                    n = overlap(a, b)
                    if n:
                        hits += 1
                        if uncovered(files[inst][0], j["texts"][k] + j["texts"][k + 1]):
                            fallback_hits += 1
            pitch = min(pitches) if pitches else None
            top = max(ascs) if ascs else (0, "")
            bottom = max(descs) if descs else (0, "")
            ctop = max(covered_ascs) if covered_ascs else (0, "")
            cbottom = max(covered_descs) if covered_descs else (0, "")
            row = {
                "instance": inst, "script": script, "variant": variant, "pitch": pitch, "pairs": pairs,
                "colliding_pairs": hits, "colliding_pairs_with_fallback_glyphs": fallback_hits,
                "min_gap": min_gap, "min_gap_pair": worst_pair,
                "worst_pair_gap": None if pitch is None else pitch - top[0] - bottom[0],
                "highest_ink": top, "deepest_ink": bottom,
                "texts_with_unmapped_characters": sorted(uncovered_texts),
                "covered_worst_pair_gap": None if pitch is None else pitch - ctop[0] - cbottom[0],
            }
            collisions.append(row)
            own = hits - fallback_hits
            if variant.startswith("planned") and (own or (row["covered_worst_pair_gap"] is not None and row["covered_worst_pair_gap"] <= 0)):
                failures.append(f"{inst} {variant}: {own} colliding pairs of covered texts, worst-pair gap {row['covered_worst_pair_gap']}")
    # Line estimates.
    estimates, within, exact, rows = 0, 0, 0, []
    for inst, file, _v, script in INSTANCES:
        m = measured[f"{inst}-paragraphs"]
        for p in m["paragraphs"]:
            est = plans[inst]["estimates"].get(p["id"])
            if est is None:
                failures.append(f"{inst}: no estimate for {p['id']}")
                continue
            estimates += 1
            d = int(est) - p["lines"]
            within += abs(d) <= 1
            exact += d == 0
            if d:
                rows.append({"instance": inst, "paragraph": p["id"], "estimated": int(est), "measured": p["lines"]})
    share = within / estimates if estimates else 0.0
    if share < 0.95:
        failures.append(f"line estimates within one line: {share:.3f} < 0.95")
    summary = {
        "collisions": collisions,
        "line_estimates": {"settings": estimates, "within_one_line": within, "exact": exact, "share_within_one": share,
                           "differences": rows},
        "plans": plans,
        "failures": failures,
    }
    text = json.dumps(summary, ensure_ascii=False, indent=1)
    if out_path:
        Path(out_path).write_text(text + "\n", encoding="utf-8")
    print(f"{'instance':14s} {'variant':18s} {'pitch':>8s} {'pairs':>5s} {'collide':>7s} {'(fallback)':>10s} {'min gap':>8s} {'worst-pair gap':>14s} {'(covered)':>9s}")
    for r in collisions:
        mg = "-" if r["min_gap"] is None else f"{r['min_gap']:.2f}"
        wg = "-" if r["worst_pair_gap"] is None else f"{r['worst_pair_gap']:.2f}"
        cg = "-" if r["covered_worst_pair_gap"] is None else f"{r['covered_worst_pair_gap']:.2f}"
        print(f"{r['instance']:14s} {r['variant']:18s} {r['pitch'] or 0:8.3f} {r['pairs']:5d} {r['colliding_pairs']:7d} "
              f"{r['colliding_pairs_with_fallback_glyphs']:10d} {mg:>8s} {wg:>14s} {cg:>9s}")
    print(f"line estimates: {within}/{estimates} within one line ({share:.1%}), {exact} exact")
    for f in failures:
        print("FAIL:", f)
    return 1 if failures else 0


def main():
    ap = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    sub = ap.add_subparsers(dest="cmd", required=True)
    p = sub.add_parser("prepare")
    p.add_argument("work", type=Path)
    p.add_argument("--tastir", default=str(ROOT / "target/release/tastir"))
    a = sub.add_parser("analyze")
    a.add_argument("work", type=Path)
    a.add_argument("--out")
    args = ap.parse_args()
    if args.cmd == "prepare":
        prepare(args.work.resolve(), args.tastir)
        return 0
    return analyze(args.work.resolve(), args.out)


if __name__ == "__main__":
    sys.exit(main())
