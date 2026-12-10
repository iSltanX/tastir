"""P2.2 acceptance on the D2 buttons: after `tastir repair --center … --target ink`, the ink of every
label is centred on the block axis of its button **on the new Chromium raster**, not only in the
re-measured scene.

roadmap §M2, P2.2: "repairs the Arabic D2 buttons by the `ink` target". The deviation is measured
as tools/m1_gate.py measures D2 (luminance < 128, pixel i covers [i, i+1), 4 px padding around the
button box) on the screenshot the probe took of the repaired copy, and compared with the declared
tolerance of the contract rule `label.block.ink` (examples/buttons/labels.contract.json).

Inputs: the scenes and screenshots `tastir repair` wrote before and after (viewport 2440x900,
DPR 4, as D2), and the research archive (only to confirm the screenshot before is D2's raster).
Nothing in the research archive is written.

Usage (research Python: numpy and Pillow):
  research/.venv/bin/python -I tools/m2_repair.py --before-scene b.json --after-scene a.json \
      --before-png b.png --after-png a.png [--research <dir>] [--out summary.json]
Exit 0 when every Arabic label (and every Latin one) is within the tolerance after the repair on
the raster, the Arabic labels do no worse than the Latin ones, and the button boxes did not move.
"""
import argparse
import json
import statistics as st
import sys
from pathlib import Path

import numpy as np
from PIL import Image

sys.path.insert(0, str(Path(__file__).resolve().parent))  # -I leaves the script's directory out
from m1_gate import measured_ink  # noqa: E402  (the D2 raster method, unchanged)

ROOT = Path(__file__).resolve().parent.parent
GROUPS = [(k, s) for k in ("plex_ar", "noto_ar", "plex_la") for s in (14, 16, 20)]


def contract_tolerance():
    c = json.loads((ROOT / "examples/buttons/labels.contract.json").read_text())
    rule = next(r for r in c["rules"] if r["id"] == "label.block.ink")
    assert rule["tolerance"]["unit"] == "css-px"
    return rule["tolerance"]["value"], rule["tolerance"]["reason"]


def stats(v):
    return {"n": len(v), "max_abs": round(max(abs(x) for x in v), 3), "median": round(st.median(v), 3),
            "min": round(min(v), 3), "max": round(max(v), 3), "spread": round(max(v) - min(v), 3)}


def main():
    ap = argparse.ArgumentParser()
    for a in ("--before-scene", "--after-scene", "--before-png", "--after-png"):
        ap.add_argument(a, required=True)
    ap.add_argument("--research", default="research")
    ap.add_argument("--out")
    args = ap.parse_args()
    tol, reason = contract_tolerance()
    before = {e["id"]: e for e in json.loads(Path(args.before_scene).read_text())["elements"]}
    after = {e["id"]: e for e in json.loads(Path(args.after_scene).read_text())["elements"]}
    dpr = json.loads(Path(args.after_scene).read_text())["frames"][0]["device_pixel_ratio"]
    img_b = np.asarray(Image.open(args.before_png).convert("L"))
    img_a = np.asarray(Image.open(args.after_png).convert("L"))
    d2_png = Path(args.research) / "decisive/d2-arabic-ink-in-browser/results/page@4x.png"
    same_as_d2 = None
    if d2_png.exists():
        same_as_d2 = int(np.any(np.asarray(Image.open(d2_png).convert("RGB"))
                                != np.asarray(Image.open(args.before_png).convert("RGB")), axis=2).sum())

    rows, boxes_moved = [], []
    for key, size in GROUPS:
        for i in range(16):
            bid = f"#{key}-{size}-{i}"
            lid = f"{bid} > span > span:nth-of-type(1)"
            rb, ra = before[bid]["geometry"]["layout"]["rect"], after[bid]["geometry"]["layout"]["rect"]
            if rb != ra:
                boxes_moved.append(bid)
            box = [ra["x0"], ra["y0"], ra["x1"], ra["y1"]]
            cy = (box[1] + box[3]) / 2
            mb, ma = measured_ink(img_b, box, dpr), measured_ink(img_a, box, dpr)
            ink_b = before[lid]["geometry"]["ink"]["rect"]
            ink_a = after[lid]["geometry"]["ink"]["rect"]
            pb = (ink_b["y0"] + ink_b["y1"]) / 2 - cy
            after_ink = (ink_a["y0"] + ink_a["y1"]) / 2 - cy
            rows.append({
                "id": bid[1:], "font": key, "size": size,
                "raster_before": float((mb[1] + mb[3]) / 2 - cy), "raster_after": float((ma[1] + ma[3]) / 2 - cy),
                "scene_before": round(pb, 4), "scene_after": round(after_ink, 4),
            })

    groups = {}
    for key, size in GROUPS:
        g = [r for r in rows if r["font"] == key and r["size"] == size]
        groups[f"{key}@{size}"] = {
            "raster_before": stats([r["raster_before"] for r in g]),
            "raster_after": stats([r["raster_after"] for r in g]),
            "scene_after_max_abs": round(max(abs(r["scene_after"]) for r in g), 4),
            "within_tolerance_after": int(sum(abs(r["raster_after"]) <= tol for r in g)),
        }
    arabic = [r for r in rows if r["font"] != "plex_la"]
    latin = [r for r in rows if r["font"] == "plex_la"]
    rate = lambda rs: sum(abs(r["raster_after"]) <= tol for r in rs) / len(rs)  # noqa: E731
    worst = lambda rs, k: max(abs(r[k]) for r in rs)  # noqa: E731
    out = {
        "tolerance": {"value": tol, "unit": "css-px", "reason": reason, "rule": "label.block.ink"},
        "dpr": dpr,
        "screenshot_before_vs_d2_raster_different_pixels": same_as_d2,
        "buttons": len(rows), "arabic": len(arabic), "latin": len(latin),
        "button_boxes_moved": boxes_moved,
        "arabic_raster_max_abs_before": round(worst(arabic, "raster_before"), 3),
        "arabic_raster_max_abs_after": round(worst(arabic, "raster_after"), 3),
        "latin_raster_max_abs_before": round(worst(latin, "raster_before"), 3),
        "latin_raster_max_abs_after": round(worst(latin, "raster_after"), 3),
        "arabic_within_tolerance_after": f"{sum(abs(r['raster_after']) <= tol for r in arabic)}/{len(arabic)}",
        "latin_within_tolerance_after": f"{sum(abs(r['raster_after']) <= tol for r in latin)}/{len(latin)}",
        "groups": groups,
        "gate": {
            "every Arabic label within the tolerance on the new raster": rate(arabic) == 1.0,
            "every Latin label within the tolerance on the new raster": rate(latin) == 1.0,
            "Arabic does no worse than Latin": rate(arabic) >= rate(latin),
            "no button box moved": not boxes_moved,
        },
        "rows": rows,
    }
    text = json.dumps(out, ensure_ascii=False, indent=1)
    if args.out:
        Path(args.out).write_text(text + "\n")
    print(json.dumps({k: v for k, v in out.items() if k != "rows"}, ensure_ascii=False, indent=1))
    sys.exit(0 if all(out["gate"].values()) else 1)


if __name__ == "__main__":
    main()
