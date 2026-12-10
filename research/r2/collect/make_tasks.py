#!/usr/bin/env python3
"""Label-task generator for R2 (neutral: no R2 method is imported or computed here).

For each capture folder (or bare scene.json) it lists the paragraph-text / replaced elements, their logical
start edges, and candidate alignment groups found by single linkage. The labeller sees only geometry.
"""
import argparse
import hashlib
import json
import os
import re
import statistics
import sys
from pathlib import Path

FORMAT = "tastir.r2.label-task/0.1"
EPS = 1e-9


def sha256_bytes(b):
    return hashlib.sha256(b).hexdigest()


def dumps(obj):
    return json.dumps(obj, sort_keys=True, ensure_ascii=False, indent=1) + "\n"


def rect_of(el):
    lay = (el.get("geometry") or {}).get("layout")
    r = lay.get("rect") if isinstance(lay, dict) else None
    if not isinstance(r, dict) or not all(isinstance(r.get(k), (int, float)) for k in ("x0", "y0", "x1", "y1")):
        return None
    return r


def font_size_of(el):
    fs = (el.get("computed") or {}).get("font-size")
    if isinstance(fs, str):
        m = re.fullmatch(r"\s*([0-9.]+)px\s*", fs)
        if m:
            return round(float(m.group(1)), 4)
    runs = (el.get("text") or {}).get("runs") or []
    for r in runs:
        if isinstance(r.get("font_size"), (int, float)):
            return round(float(r["font_size"]), 4)
    return None


def snippet(el):
    t = (el.get("text") or {}).get("content") or ""
    return re.sub(r"\s+", " ", t).strip()[:40]


def extract_elements(scene):
    """Elements with a non-zero layout box in the root (page) frame and direct text or an image."""
    root = scene.get("root_frame")
    frame = next((f for f in scene.get("frames", []) if f.get("id") == root), None)
    ext = (frame or {}).get("extent")
    out, skipped = [], {"other_frame": 0, "no_box": 0, "zero_box": 0, "outside_page": 0}
    for el in scene.get("elements", []):
        kind = el.get("kind")
        if kind not in ("text", "image"):
            continue
        if el.get("frame") != root:
            skipped["other_frame"] += 1
            continue
        r = rect_of(el)
        if r is None:
            skipped["no_box"] += 1
            continue
        if r["x1"] - r["x0"] <= 0 or r["y1"] - r["y0"] <= 0:
            skipped["zero_box"] += 1
            continue
        if ext and (r["x1"] <= ext["x0"] or r["x0"] >= ext["x1"] or r["y1"] <= ext["y0"] or r["y0"] >= ext["y1"]):
            skipped["outside_page"] += 1
            continue
        direction = el.get("direction", "ltr")
        edge = r["x1"] if direction == "rtl" else r["x0"]
        out.append({
            "id": el["id"],
            "selector": (el.get("anchor") or {}).get("selector"),
            "kind": kind,
            "tag": el.get("tag"),
            "rect": {k: r[k] for k in ("x0", "y0", "x1", "y1")},
            "start_edge": edge,
            "direction": direction,
            "text": snippet(el),
            "font_size": font_size_of(el) if kind == "text" else None,
        })
    out.sort(key=lambda e: (e["start_edge"], e["id"]))
    return out, skipped, frame


def candidate_groups(elements, tol, near):
    groups = []
    cur = []
    for e in elements:  # already sorted by edge
        if cur and e["start_edge"] - cur[-1]["start_edge"] <= tol + EPS:
            cur.append(e)
        else:
            if len(cur) >= 2:
                groups.append(cur)
            cur = [e]
    if len(cur) >= 2:
        groups.append(cur)
    result = []
    for g in groups:
        med = statistics.median(m["start_edge"] for m in g)
        members = {m["id"] for m in g}
        nr = [e["id"] for e in elements
              if e["id"] not in members and tol + EPS < abs(e["start_edge"] - med) <= near + EPS]
        result.append({"edge": med, "members": [m["id"] for m in g], "near": nr})
    result.sort(key=lambda g: (g["edge"], g["members"][0]))
    for i, g in enumerate(result):
        g["group_id"] = "g%03d" % i
    return result


def font_sizes(elements):
    counts = {}
    for e in elements:
        if e["font_size"] is not None:
            counts[e["font_size"]] = counts.get(e["font_size"], 0) + 1
    return [{"size": s, "count": counts[s]} for s in sorted(counts)]


def task_hash(task):
    """Content fingerprint: the task without task_sha256 and without the (machine-dependent) screenshot path."""
    t = json.loads(json.dumps(task))
    t.pop("task_sha256", None)
    if isinstance(t.get("screenshot"), dict):
        t["screenshot"].pop("path", None)
    return sha256_bytes(json.dumps(t, sort_keys=True, ensure_ascii=False, separators=(",", ":")).encode("utf-8"))


def build_task(scene, scene_bytes, capture_id, screenshot, tol, near):
    elements, skipped, frame = extract_elements(scene)
    ext = (frame or {}).get("extent") or {}
    task = {
        "format": FORMAT,
        "capture_id": capture_id,
        "scene_sha256": sha256_bytes(scene_bytes),
        "screenshot": screenshot,
        "viewport": {"width": ext.get("x1", 0) - ext.get("x0", 0), "height": ext.get("y1", 0) - ext.get("y0", 0),
                     "device_pixel_ratio": (frame or {}).get("device_pixel_ratio", 1)},
        "page_direction": (frame or {}).get("direction"),
        "parameters": {"tol": tol, "near": near},
        "elements": elements,
        "groups": candidate_groups(elements, tol, near),
        "font_sizes": font_sizes(elements),
        "skipped": skipped,
    }
    task["task_sha256"] = task_hash(task)
    return task


def load_input(path, out_dir):
    p = Path(path)
    if p.is_dir():
        scene_path = p / "scene.json"
        cj = p / "capture.json"
        capture_id = None
        if cj.is_file():
            capture_id = json.loads(cj.read_text(encoding="utf-8")).get("capture_id")
        if not capture_id:
            capture_id = p.name.rsplit("--", 1)[-1]
    else:
        scene_path = p
        capture_id = None
    scene_bytes = scene_path.read_bytes()
    if not capture_id:
        capture_id = "scene-" + sha256_bytes(scene_bytes)[:16]
    shot = scene_path.parent / "viewport.png"
    screenshot = None
    if shot.is_file():
        screenshot = {"path": Path(os.path.relpath(shot, out_dir)).as_posix(), "sha256": sha256_bytes(shot.read_bytes())}
    return json.loads(scene_bytes.decode("utf-8")), scene_bytes, capture_id, screenshot


def main(argv=None):
    ap = argparse.ArgumentParser(prog="make_tasks.py", description=__doc__)
    ap.add_argument("inputs", nargs="+")
    ap.add_argument("--out", required=True)
    ap.add_argument("--tol", type=float, default=0.5)
    ap.add_argument("--near", type=float, default=3.0)
    args = ap.parse_args(argv)
    if args.tol < 0 or args.near < args.tol:
        print("need 0 <= --tol <= --near", file=sys.stderr)
        return 2
    out = Path(args.out)
    out.mkdir(parents=True, exist_ok=True)
    rc = 0
    for inp in args.inputs:
        try:
            scene, sb, cid, shot = load_input(inp, out)
            task = build_task(scene, sb, cid, shot, args.tol, args.near)
            dest = out / ("%s.task.json" % cid)
            dest.write_text(dumps(task), encoding="utf-8")
            print("%s: %d elements, %d groups -> %s" % (inp, len(task["elements"]), len(task["groups"]), dest))
        except Exception as e:
            rc = 1
            print("failed %s: %s" % (inp, e), file=sys.stderr)
    return rc


if __name__ == "__main__":
    sys.exit(main())
