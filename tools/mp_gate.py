"""Helpers for the MP gate demo (scripts/mp-gate.sh): read a findings document, make a page variant at a
common default line height, and draw one element of several measured pages side by side.

  findings <findings.json> [--expect-clean] [--expect-only RULE@ELEMENT ...] [--expect-rule RULE]
      print the summary and every non-pass finding; --expect-clean fails on any violation or abstention;
      --expect-only fails unless the violations are exactly the named ones and nothing abstains (a known
      gap, named so that the demo turns clean the day it is fixed); --expect-rule fails unless RULE has a
      violation
  variant <page.html> <out.html> <line-height>
      the same page with the body role's line height overridden (#lead, #verse, #note), nothing else; write
      it beside the page, so that its relative font urls resolve
  witness <page.html> <out.html> <css rule>
      the same page with one css rule added, nothing else (a defect the check must name); written anywhere,
      its relative font urls rewritten to resolve from where it is written
  compare <out.png> <#id> (<label> <scene.json> <screenshot.png>)...
      crop the element named by the css selector from each screenshot (the scene gives its rectangle and the
      device pixel ratio), and place the crops side by side, each with its label above it

Needs Pillow for `compare` (the research Python). Writes only the files it is given.
"""

import json
import os
import re
import sys


def findings(path, expect_clean=False, expect_rule=None, expect_only=None):
    doc = json.load(open(path, encoding="utf-8"))
    summary = doc["summary"]
    print(f"{path}: {summary}")
    bad = [f for f in doc["findings"] if f["outcome"]["status"] != "pass"]
    for f in bad:
        o = f["outcome"]
        print(f"  {o['status']:9} {f['rule']:20} {', '.join(f['elements'])}"
              f"  measured {o.get('measured')}  expected {o.get('expected')}  {o.get('reason', '')}")
    if expect_clean and (summary.get("violation", 0) or summary.get("abstain", 0)):
        sys.exit(f"{path}: expected no violation and no abstention")
    if expect_clean and not summary.get("pass", 0):
        sys.exit(f"{path}: nothing was checked")
    if expect_only is not None:
        got = sorted(f"{f['rule']}@{e}" for f in bad if f["outcome"]["status"] == "violation" for e in f["elements"])
        if summary.get("abstain", 0) or got != sorted(expect_only):
            sys.exit(f"{path}: expected exactly the violations {sorted(expect_only)}, got {got}"
                     f" and {summary.get('abstain', 0)} abstention(s)")
    if expect_rule and not any(f["rule"] == expect_rule and f["outcome"]["status"] == "violation" for f in bad):
        sys.exit(f"{path}: expected a violation of {expect_rule}")


def variant(src, dst, line_height):
    html = open(src, encoding="utf-8").read()
    # the variant sits beside the page, so that its relative font urls resolve as the page's do, and is ignored by
    # git there. A <base> would not do: inserted before </head>, after the style sheet, Chromium resolves the
    # sheet's @font-face urls against the document's own URL and loads no font (MR PR.1, probe page base-late;
    # a <base> before the style sheet works, probe page base-fonts)
    style = (f"<style>/* MP gate demo: the common default, not the plan */"
             f" #lead, #verse, #note {{ line-height: {line_height} !important; }}</style>")
    if "</head>" not in html:
        sys.exit(f"{src}: no </head>")
    open(dst, "w", encoding="utf-8").write(html.replace("</head>", style + "\n</head>", 1))


def witness(src, dst, rule):
    html = open(src, encoding="utf-8").read()
    if "</head>" not in html:
        sys.exit(f"{src}: no </head>")
    here, there = os.path.dirname(os.path.abspath(src)), os.path.dirname(os.path.abspath(dst))

    def moved(m):
        url = m.group(2)
        if re.match(r"^[a-z]+:|^/", url):
            return m.group(0)
        return f'url({m.group(1)}{os.path.relpath(os.path.join(here, url), there)}{m.group(1)})'
    html = re.sub(r'url\((["\']?)([^"\')]+)\1\)', moved, html)
    style = f"<style>/* MP gate demo: a defect on purpose */ {rule}</style>"
    open(dst, "w", encoding="utf-8").write(html.replace("</head>", style + "\n</head>", 1))


def compare(out, selector, triples):
    from PIL import Image, ImageDraw

    crops = []
    for label, scene_path, png_path in triples:
        scene = json.load(open(scene_path, encoding="utf-8"))
        dpr = scene["frames"][0].get("device_pixel_ratio", 1.0)
        el = next((e for e in scene["elements"]
                   if e.get("anchor", {}).get("selector") == selector), None)
        if el is None:
            sys.exit(f"{scene_path}: no element {selector}")
        rects = [el["geometry"]["layout"]["rect"]]
        ink = el["geometry"].get("ink", {}).get("rect")
        if ink:
            rects.append(ink)
        x0 = min(r["x0"] for r in rects) - 8
        y0 = min(r["y0"] for r in rects) - 8
        x1 = max(r["x1"] for r in rects) + 8
        y1 = max(r["y1"] for r in rects) + 8
        img = Image.open(png_path).convert("RGB")
        box = tuple(round(v * dpr) for v in (x0, y0, x1, y1))
        crops.append((label, img.crop(box)))
    pad, head = 24, 44
    width = sum(c.width for _, c in crops) + pad * (len(crops) + 1)
    height = max(c.height for _, c in crops) + head + pad
    canvas = Image.new("RGB", (width, height), "white")
    draw = ImageDraw.Draw(canvas)
    x = pad
    for label, crop in crops:
        draw.text((x, 12), label, fill="black")
        canvas.paste(crop, (x, head))
        draw.rectangle((x - 1, head - 1, x + crop.width, head + crop.height), outline=(200, 200, 200))
        x += crop.width + pad
    canvas.save(out)
    print(f"{out}: {canvas.width}x{canvas.height}, {selector} from {len(crops)} pages")


def main(argv):
    if not argv:
        sys.exit(__doc__)
    cmd, rest = argv[0], argv[1:]
    if cmd == "findings":
        path = rest[0]
        expect_clean = "--expect-clean" in rest
        expect_rule = rest[rest.index("--expect-rule") + 1] if "--expect-rule" in rest else None
        expect_only = [rest[i + 1] for i, a in enumerate(rest) if a == "--expect-only"] or None
        findings(path, expect_clean, expect_rule, expect_only)
    elif cmd == "variant":
        variant(*rest)
    elif cmd == "witness":
        witness(*rest)
    elif cmd == "compare":
        out, selector, items = rest[0], rest[1], rest[2:]
        if len(items) % 3:
            sys.exit("compare: give <label> <scene.json> <screenshot.png> triples")
        compare(out, selector, [tuple(items[i:i + 3]) for i in range(0, len(items), 3)])
    else:
        sys.exit(__doc__)


if __name__ == "__main__":
    main(sys.argv[1:])
