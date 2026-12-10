"""M1 gate: `tastir measure` on the D2 buttons page must reproduce D2 from the product path.

roadmap §M1: the 95th percentile of the ink edge error is <= 0.6 px against the Chromium raster,
and the Arabic ink scatter is the same.

Inputs: a scene written by `tastir measure` on research/decisive/d2-arabic-ink-in-browser/results/
page.html (viewport 2440x900, DPR 4, as D2), and the saved raster `page@4x.png` with D2's own
summary. The raster is measured exactly as D2's analyze.py does (luminance < 128, pixel i covers
[i, i+1), 4 px padding around the button box). Nothing in the research archive is written.

Usage (research Python: numpy and Pillow):
  research/.venv/bin/python -I tools/m1_gate.py <scene.json> [--research <research dir>] [--out <summary.json>]
Exit 0 when both gate conditions hold, 1 otherwise.
"""
import argparse
import json
import statistics as st
import sys
from pathlib import Path

import numpy as np
from PIL import Image

THRESH = 128
P95_LIMIT = 0.6         # roadmap §M1
SCATTER_LIMIT = 0.25    # |our predicted spread - D2's measured spread| per group, CSS px: one raster
                        # sample at DPR 4 is 0.25 px, the resolution of the measured spread itself


def measured_ink(img, box, dpr):
    l, t, r, b = box
    pad = 4
    x0, y0, x1, y1 = (int(np.floor((l - pad) * dpr)), int(np.floor((t - pad) * dpr)),
                      int(np.ceil((r + pad) * dpr)), int(np.ceil((b + pad) * dpr)))
    ys, xs = np.nonzero(img[y0:y1, x0:x1] < THRESH)
    return [(x0 + xs.min()) / dpr, (y0 + ys.min()) / dpr, (x0 + xs.max() + 1) / dpr, (y0 + ys.max() + 1) / dpr]


def spread(v):
    return max(v) - min(v)


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("scene")
    ap.add_argument("--research", default="research")
    ap.add_argument("--out")
    args = ap.parse_args()
    d2 = Path(args.research) / "decisive/d2-arabic-ink-in-browser/results"
    probe = json.loads((d2 / "probe.json").read_text())
    summary = json.loads((d2 / "d2-summary.json").read_text())
    scene = json.loads(Path(args.scene).read_text())
    dpr = probe["dpr"]
    img = np.asarray(Image.open(d2 / "page@4x.png").convert("L"))
    by_id = {e["id"]: e for e in scene["elements"]}
    d2_rows = {r["id"]: r for r in summary["rows"]}

    rows, missing = [], []
    for btn in probe["buttons"]:
        el = by_id.get(f"#{btn['id']} > span > span:nth-of-type(1)")
        ink = el and el["geometry"].get("ink")
        if not ink or "rect" not in ink:
            missing.append(btn["id"])
            continue
        r = ink["rect"]
        pred = [r["x0"], r["y0"], r["x1"], r["y1"]]
        meas = measured_ink(img, btn["box"], dpr)
        l, t, rr, b = btn["box"]
        cy = (t + b) / 2
        d2_pred = [m + e for m, e in zip(meas, d2_rows[btn["id"]]["edge_err"])]  # D2's analytic prediction
        key, size, _ = btn["id"].rsplit("-", 2)
        rows.append({
            "id": btn["id"], "font": key, "size": int(size), "text": btn["text"],
            "edge_err": [p - m for p, m in zip(pred, meas)],
            "vs_d2_prediction": max(abs(p - q) for p, q in zip(pred, d2_pred)),
            "v_offset_measured": (meas[1] + meas[3]) / 2 - cy,
            "v_offset_predicted": (pred[1] + pred[3]) / 2 - cy,
        })

    errs = [abs(e) for r in rows for e in r["edge_err"]]
    groups = {}
    for key in ("plex_ar", "noto_ar", "plex_la"):
        for size in (14, 16, 20):
            g = [r for r in rows if r["font"] == key and r["size"] == size]
            if not g:
                continue
            ours = spread([r["v_offset_predicted"] for r in g])
            raster = spread([r["v_offset_measured"] for r in g])
            d2g = summary["groups"][f"{key}@{size}"]
            groups[f"{key}@{size}"] = {
                "n": len(g),
                "ink_centre_spread_tastir_measure": round(ours, 3),
                "ink_centre_spread_raster": round(raster, 3),
                "ink_centre_spread_d2_measured": d2g["v_offset_measured"]["spread"],
                "ink_centre_spread_d2_predicted": d2g["v_offset_predicted"]["spread"],
                "max_abs_edge_err": round(max(abs(e) for r in g for e in r["edge_err"]), 3),
            }
    arabic = {k: v for k, v in groups.items() if not k.startswith("plex_la")}
    scatter_dev = max(abs(v["ink_centre_spread_tastir_measure"] - v["ink_centre_spread_d2_measured"])
                      for v in arabic.values()) if arabic else float("inf")
    p95 = float(np.percentile(errs, 95)) if errs else float("inf")
    out = {
        "buttons": len(probe["buttons"]), "measured": len(rows), "ink_missing": missing,
        "edge_err": {"n": len(errs), "median": round(st.median(errs), 3) if errs else None,
                     "p95": round(p95, 3), "max": round(max(errs), 3) if errs else None,
                     "d2_p95": summary["overall"]["edge_err_p95"], "d2_max": summary["overall"]["edge_err_max"]},
        "max_difference_from_d2_analytic_prediction": round(max(r["vs_d2_prediction"] for r in rows), 6) if rows else None,
        "groups": groups,
        "arabic_scatter_max_deviation_from_d2": round(scatter_dev, 3),
        "gate": {
            f"edge_err_p95 <= {P95_LIMIT}": p95 <= P95_LIMIT and not missing,
            f"arabic scatter within {SCATTER_LIMIT} px of D2": scatter_dev <= SCATTER_LIMIT,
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
