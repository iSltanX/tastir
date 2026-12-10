"""M2 gate demo: the slide-4 badges of demos/m2-slides, ink centring in their own box, measured on the
Chromium raster before and after `tastir repair` (not on the analytic prediction alone).

The badges are light text on a dark slide with a 1.5px light border and 24px corner radius: the window
excludes the border and the rounded corners (inset 4px vertically, 28px horizontally), and counts as
ink every pixel whose luminance differs from the window's median by more than 60.
Usage: research/.venv/bin/python -I tools/m2_gate_badges.py <before.scene> <before.png> <after.scene> <after.png> [dpr]
"""
import json
import sys

import numpy as np
from PIL import Image

KEY = "section:nth-of-type(4) > div > div:nth-of-type(4) > span"


def offsets(scene_path, png_path, dpr):
    scene = json.loads(open(scene_path).read())
    img = np.asarray(Image.open(png_path).convert("L")).astype(int)
    out = []
    for e in scene["elements"]:
        if KEY not in e["id"]:
            continue
        b = e["geometry"]["layout"]["rect"]
        x0, y0, x1, y1 = (int(round(v * dpr)) for v in (b["x0"] + 28, b["y0"] + 4, b["x1"] - 28, b["y1"] - 4))
        win = img[y0:y1, x0:x1]
        ys, _ = np.nonzero(np.abs(win - np.median(win)) > 60)
        top, bottom = (y0 + ys.min()) / dpr, (y0 + ys.max() + 1) / dpr
        centre = (b["y0"] + b["y1"]) / 2
        ink = e["geometry"]["ink"]["rect"]
        out.append({"text": e["text"]["content"], "raster": round((top + bottom) / 2 - centre, 3),
                    "analytic": round((ink["y0"] + ink["y1"]) / 2 - centre, 3)})
    return out


def main():
    bs, bp, as_, ap = sys.argv[1:5]
    dpr = float(sys.argv[5]) if len(sys.argv) > 5 else 2.0
    before, after = offsets(bs, bp, dpr), offsets(as_, ap, dpr)
    print(json.dumps({"before": before, "after": after}, ensure_ascii=False, indent=1))
    ok = all(abs(r["raster"]) <= 0.75 for r in after) and any(abs(r["raster"]) > 0.75 for r in before)
    sys.exit(0 if ok else 1)


if __name__ == "__main__":
    main()
