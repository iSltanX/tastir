"""Build the M0 format samples in examples/ from saved research data. Standard library only.

Sources (read-only archive, outside Git):
  research/archive/visual-geometry/results/browser.json   Chromium 159 boxes of clean/drift/alternate
  research/archive/visual-geometry/fixtures/truth.json     the template's grid, type scale and injected drift
  research/decisive/d1-kernel-parity/results/native.json   harfrust shaping and per-glyph ink (font units)
  research/decisive/d1-kernel-parity/corpus.json           D1 texts

Outputs (tracked):
  examples/research/{clean,drift,alternate}.scene.json   layout only: the research probe measured boxes,
                                                         not ink or font files, and says so explicitly
  examples/research/template.contract.json               the template contract, from truth.json
  examples/research/drift.findings.json                  the three injected defects, hand-derived from
                                                         truth.json to illustrate the format (not `check`)
  examples/mirror/save-{ltr,rtl}.scene.json              an Arabic button label with real shaping and ink
                                                         from D1, and its RTL mirror
  examples/planned/bilingual.contract.json               planned values with derivations from real glyph
                                                         bounds, hand-computed (`plan` arrives in PP.2)

Run: python3 -I tools/research_samples.py   (from the repository root)
"""
import hashlib
import json
import math
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
VG = ROOT / "research/archive/visual-geometry"
D1 = ROOT / "research/decisive/d1-kernel-parity"
OUT = ROOT / "examples"
FONTS = VG / "type/fonts"


def sha256(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def write(rel, doc):
    path = OUT / rel
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(json.dumps(doc, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")
    print("wrote", path.relative_to(ROOT))


def script_of(text):
    if any("؀" <= c <= "ۿ" or "ݐ" <= c <= "ݿ" for c in text):
        return "Arab"
    return "Latn"


def rect(x, y, w, h):
    return {"x0": x, "y0": y, "x1": x + w, "y1": y + h}


UNKNOWN_NOT_COMPUTED = {"unknown": "not-computed"}

# ---------------------------------------------------------------- research scenes (clean/drift/alternate)

browser = json.loads((VG / "results/browser.json").read_text(encoding="utf-8"))
truth = json.loads((VG / "fixtures/truth.json").read_text(encoding="utf-8"))
W, H = browser["viewport"]


def research_scene(name):
    html = VG / f"fixtures/{name}.html"
    elements = []
    for order, e in enumerate(browser["scenes"][name]):
        el = {
            "id": e["id"],
            "kind": "text" if e["text"] else "box",
            "anchor": {"kind": "css-selector", "selector": f"#{e['id']}"},
            "frame": "page",
            "paint_order": order,
            "tag": e["tag"],
            "direction": e["dir"],
            "geometry": {
                "layout": {"rect": rect(e["x"], e["y"], e["w"], e["h"]), "source": "adapter"},
                # The research probe did not compute ink; the unknown is explicit, never a zero.
                "ink": UNKNOWN_NOT_COMPUTED,
            },
            "computed": {"font-weight": e["weight"]},
        }
        if e["font"] is not None:
            el["computed"]["font-size"] = f"{e['font']}px"
        if e["text"]:
            n = len(e["text"])  # Python str length counts code points
            el["text"] = {
                "content": e["text"],
                "lines": [],
                "runs": [
                    {
                        "range": {"start": 0, "end": n, "unit": "codepoint"},
                        "script": script_of(e["text"]),
                        "direction": e["dir"],
                        "bidi_level": 1 if e["dir"] == "rtl" else 0,
                        "font": "requested-arial",
                        "font_size": e["font"],
                        "origin": UNKNOWN_NOT_COMPUTED,
                    }
                ],
            }
        elements.append(el)
    return {
        "format": "lutea.scene/0.2",
        "source": {
            "media": "html",
            "uri": f"research/archive/visual-geometry/fixtures/{name}.html",
            "sha256": sha256(html),
        },
        "adapter": {
            "name": "visual-geometry research probe (experiments/render.cjs)",
            "version": "research archive 2026-12-09",
            "engine": f"Chromium {browser['engine']} via Playwright {browser['playwright']}",
            "platform": f"{browser['platform']} {browser['arch']}",
        },
        "root_frame": "page",
        "frames": [
            {
                "id": "page",
                "unit": "css-px",
                "y_axis": "down",
                "direction": "ltr",  # the fixtures' <html> is left-to-right
                "transform": [1, 0, 0, 1, 0, 0],
                "device_pixel_ratio": browser["deviceScaleFactor"],
                "extent": rect(0, 0, W, H),
            }
        ],
        "fonts": [
            {
                "id": "requested-arial",
                "requested": "Arial, sans-serif",
                # Which face Chromium used (Arial, or a system fallback for Arabic) was not recorded.
                "family": {"unknown": "not-computed"},
                "file": {"kind": "unresolved"},
                "sha256": {"unknown": "font-file-unavailable"},
                "units_per_em": {"unknown": "font-file-unavailable"},
            }
        ],
        "elements": elements,
    }


for name in ("clean", "drift", "alternate"):
    write(f"research/{name}.scene.json", research_scene(name))

# ---------------------------------------------------------------- template contract (truth.json)

g = truth["grid"]
column_width = g["pitch"] - g["gutter"]
margin_end = W - g["left"] - g["columns"] * column_width - (g["columns"] - 1) * g["gutter"]
base, ratio = truth["type"]["base"], truth["type"]["ratio"]
sizes = [base * ratio**k for k in range(5)]
size_names = ["body", "lead", "subtitle", "value", "title"]
ids = [e["id"] for e in browser["scenes"]["clean"]]
text_ids = [e["id"] for e in browser["scenes"]["clean"] if e["text"]]
half_px = {
    "value": 0.5,
    "unit": "css-px",
    "reason": "half a CSS pixel absorbs sub-pixel layout rounding; assumption ا-2, measured in gate V0",
}
contract = {
    "format": "lutea.contract/0.2",
    "id": "research-template",
    "description": "The research template (visual-geometry fixtures): a four-column grid and a 1.25 type "
    "scale on 16px, as declared in fixtures/truth.json.",
    "profile": {"id": "editorial", "version": "0"},
    "tokens": {
        f"font.size.{n}": {"$type": "dimension", "$value": {"value": v, "unit": "px"}}
        for n, v in zip(size_names, sizes)
    },
    "system": {
        "scales": [
            {
                "id": "type",
                "unit": "css-px",
                "definition": {"method": "modular", "base": base, "ratio": ratio, "min_step": 0, "max_step": 4},
            }
        ],
        "grids": [
            {
                "id": "page",
                "unit": "css-px",
                "container_inline_size": W,
                "columns": g["columns"],
                "column_width": column_width,
                "gutter": g["gutter"],
                "margin_inline_start": g["left"],
                "margin_inline_end": margin_end,
            }
        ],
    },
    "roles": [
        {"id": "panel", "select": {"elements": [i for i in ids if i.startswith("panel-")]}},
        {"id": "masthead", "select": {"elements": ["running", "title", "subtitle"]},
         "description": "Running head, title and subtitle start on the first column line."},
        {"id": "text", "select": {"elements": text_ids}},
    ],
    "rules": [
        {
            "id": "grid.panels",
            "applies_to": ["panel"],
            "kind": {"type": "align-edge", "edge": "inline-start", "geometry": "layout",
                     "target": {"kind": "grid", "grid": "page", "lines": "column-start"}},
            "tolerance": half_px,
        },
        {
            "id": "grid.masthead",
            "applies_to": ["masthead"],
            "kind": {"type": "align-edge", "edge": "inline-start", "geometry": "layout",
                     "target": {"kind": "grid", "grid": "page", "lines": "column-start"}},
            "tolerance": half_px,
            "description": "The page is left-to-right, so inline-start is the left edge even for the "
            "Arabic line: the containing block decides, not the text.",
        },
        {
            "id": "type.sizes",
            "applies_to": ["text"],
            "kind": {"type": "size-in-tokens", "property": "font-size", "allowed": {"scales": ["type"]}},
            "tolerance": {"value": 0.01, "unit": "css-px",
                          "reason": "computed font sizes are reported to 1/64 px; this only absorbs float noise"},
        },
    ],
}
write("research/template.contract.json", contract)

# ---------------------------------------------------------------- illustrative findings for drift

drift = {e["id"]: e for e in browser["scenes"]["drift"]}
column_starts = [g["left"] + k * g["pitch"] for k in range(g["columns"])]


def violation(rule, rule_type, el, geometry, measured, expected, delta, tol, edge=None, evidence=None):
    f = {
        "rule": rule, "rule_type": rule_type, "elements": [el], "geometry": geometry,
        "outcome": {"status": "violation", "measured": measured, "expected": expected,
                    "delta": delta, "tolerance": tol},
        "evidence": evidence or [],
    }
    if edge:
        f["edge"] = edge
        f["axis"] = "inline"
    return f


px = lambda v: {"value": v, "unit": "css-px"}  # noqa: E731
findings = {
    "format": "lutea.findings/0.1",
    "scene": {"uri": "examples/research/drift.scene.json"},
    "contract": {"uri": "examples/research/template.contract.json"},
    "engine": {"name": "hand-derived from fixtures/truth.json (illustrates the format; not produced by check)",
               "version": "M0"},
    "findings": [
        violation("grid.panels", "align-edge", "panel-1", "layout", px(drift["panel-1"]["x"]),
                  {"kind": "one-of", "values": column_starts, "unit": "css-px"},
                  px(drift["panel-1"]["x"] - 208), px(0.5), edge="inline-start",
                  evidence=[{"kind": "peers", "description": "panel-0, panel-2 and panel-3 sit on column lines 48, 368, 528"}]),
        violation("grid.masthead", "align-edge", "title", "layout", px(drift["title"]["x"]),
                  {"kind": "one-of", "values": column_starts, "unit": "css-px"},
                  px(drift["title"]["x"] - 48), px(0.5), edge="inline-start",
                  evidence=[{"kind": "peers", "description": "running head and subtitle start at 48"}]),
        violation("type.sizes", "size-in-tokens", "label-2", "layout", px(drift["label-2"]["font"]),
                  {"kind": "one-of", "values": sizes, "unit": "css-px"},
                  px(drift["label-2"]["font"] - 16), px(0.01),
                  evidence=[{"kind": "peers", "description": "the other labels are 16px; 16 and 20 are equidistant, "
                             "the delta is reported from the value the peers use"}]),
    ],
    "summary": {"violation": 3, "pass": 0, "abstain": 0},
}
write("research/drift.findings.json", findings)

# ---------------------------------------------------------------- Arabic label with real shaping, and its mirror

corpus = json.loads((D1 / "corpus.json").read_text(encoding="utf-8"))
native = json.loads((D1 / "results/native.json").read_text(encoding="utf-8"))
case_id = "t000-f0"  # «حفظ» in IBM Plex Sans Arabic
case = next(c for c in corpus["cases"] if c["id"] == case_id)
shaped = next(c for c in native["cases"] if c["id"] == case_id)
text = case["text"]
utf8_to_cp = {len(text[:i].encode("utf-8")): i for i in range(len(text) + 1)}
font_file = FONTS / case["font"]
upem = 1000  # head.unitsPerEm of IBM Plex Sans Arabic (checked with fontTools)
size = 16.0
k = size / upem
page = rect(0, 0, 400, 120)
button = rect(24, 38, 120, 44)
advance_px = shaped["advance"] * k
baseline = 66.0  # a chosen baseline inside the button for the sample
origin_x = button["x0"] + (120 - advance_px) / 2  # visually centred by advance
t = shaped["tight"]
ink = {"x0": origin_x + t[0] * k, "y0": baseline - t[3] * k, "x1": origin_x + t[2] * k, "y1": baseline - t[1] * k}
glyph_bounds = {row[0]: row[1] for row in native["glyph_bounds"][case["font"]]}


def mirror(r):
    return {"x0": page["x0"] + page["x1"] - r["x1"], "y0": r["y0"], "x1": page["x0"] + page["x1"] - r["x0"], "y1": r["y1"]}


def label_scene(direction):
    m = (lambda r: r) if direction == "ltr" else mirror
    ox = origin_x if direction == "ltr" else page["x1"] - (origin_x + advance_px)
    glyphs = []
    for gid, cluster, xa, ya, xo, yo in shaped["glyphs"]:
        b = glyph_bounds.get(gid)
        glyphs.append({
            "glyph_id": gid, "cluster": utf8_to_cp[cluster], "x_advance": xa, "y_advance": ya,
            "x_offset": xo, "y_offset": yo,
            "ink": {"x0": b[0], "y0": b[1], "x1": b[2], "y1": b[3]} if b else {"unknown": "glyph-outline-missing"},
        })
    return {
        "format": "lutea.scene/0.2",
        "source": {"media": "html", "uri": f"examples/mirror/save-{direction} (synthetic page, real shaping)"},
        "adapter": {"name": "tools/research_samples.py", "version": "M0",
                    "engine": "harfrust 0.16.2 + skrifa 0.50.0 + kurbo 0.13.1 (D1 native run)"},
        "root_frame": "page",
        "frames": [{"id": "page", "unit": "css-px", "y_axis": "down", "direction": direction,
                    "transform": [1, 0, 0, 1, 0, 0], "device_pixel_ratio": 1, "extent": page}],
        "fonts": [{
            "id": "plex-arabic", "requested": "IBM Plex Sans Arabic", "family": "IBM Plex Sans Arabic",
            "weight": 400, "file": {"kind": "web", "uri": f"research/archive/visual-geometry/type/fonts/{case['font']}"},
            "sha256": sha256(font_file), "units_per_em": upem,
        }],
        "elements": [
            {"id": "save", "kind": "box", "anchor": {"kind": "css-selector", "selector": "#save"}, "frame": "page",
             "paint_order": 0, "tag": "button", "direction": direction,
             "paint": {"background": "#1f4fd1"},
             "geometry": {"layout": {"rect": m(button), "source": "adapter"},
                          "ink": {"rect": m(button), "source": "adapter"}}},
            {"id": "save-label", "kind": "text", "anchor": {"kind": "css-selector", "selector": "#save > span"},
             "frame": "page", "parent": "save", "paint_order": 1, "tag": "span", "direction": "rtl",
             "paint": {"color": "#ffffff"},
             "geometry": {"layout": {"rect": m(rect(origin_x, 38 + 12, advance_px, 20)), "source": "adapter"},
                          "ink": {"rect": m(ink), "source": "core-analytic"}},
             "text": {
                 "content": text,
                 "lines": [{"range": {"start": 0, "end": len(text), "unit": "codepoint"},
                            "layout": m(rect(origin_x, 38 + 12, advance_px, 20)), "baseline": baseline}],
                 "runs": [{
                     "range": {"start": 0, "end": len(text), "unit": "codepoint"},
                     "script": "Arab", "direction": "rtl", "bidi_level": 1, "language": "ar",
                     "font": "plex-arabic", "font_size": size, "line": 0,
                     "origin": {"x": ox, "y": baseline},
                     "shaping": {"unit": "font-unit", "cluster_unit": "codepoint", "shaper": "harfrust 0.16.2",
                                 "glyphs": glyphs},
                     "ink": m(ink),
                 }],
             }},
        ],
    }


write("mirror/save-ltr.scene.json", label_scene("ltr"))
write("mirror/save-rtl.scene.json", label_scene("rtl"))

# ---------------------------------------------------------------- planned contract (hand-computed facts)

def extremes(font):
    rows = [r[1] for r in native["glyph_bounds"][font] if r[1]]
    return max(b[3] for b in rows), min(b[1] for b in rows)


facts = {}
for f in ("IBMPlexSansArabic-Regular.otf", "IBMPlexSans-Regular.otf"):
    top, bottom = extremes(f)
    facts[f] = (top, bottom, sha256(FONTS / f))
step = 4.0
clearance = 1.0
body = 16.0
# Lines of either script stack on each other: a Latin line under an Arabic line needs the highest
# Latin ink above the lowest Arabic ink, so the bound spans both fonts, not each font on its own.
span = max(t for t, _, _ in facts.values()) - min(b for _, b, _ in facts.values())
need = span / 1000 * body + clearance
line_height = math.ceil(need / step) * step
planned = {"origin": "planned"}
contract_planned = {
    "format": "lutea.contract/0.2",
    "id": "bilingual-ui-sample",
    "description": "A bilingual (Arabic/Latin) UI system with planned values. Hand-computed for the M0 format "
    "sample from D1 per-glyph ink bounds; the `plan` verb and its corpus-based methods arrive in PP.2.",
    "profile": {"id": "ui", "version": "0"},
    "tokens": {
        "font.size.body": {"$type": "dimension", "$value": {"value": body, "unit": "px"},
                           "$extensions": {"org.lutea": {"provenance": {**planned, "derivation": "scale"}}}},
        "line-height.body": {"$type": "dimension", "$value": {"value": line_height, "unit": "px"},
                             "$description": "Collision-free for any two glyphs of either font at 16px, on the 4px rhythm.",
                             "$extensions": {"org.lutea": {"provenance": {**planned, "derivation": "line-height-body"}}}},
        "font.family.arabic": {"$type": "fontFamily", "$value": ["IBM Plex Sans Arabic", "sans-serif"]},
        "font.family.latin": {"$type": "fontFamily", "$value": ["IBM Plex Sans", "sans-serif"]},
    },
    "system": {
        "scales": [{"id": "type", "unit": "css-px",
                    "definition": {"method": "modular", "base": body, "ratio": 1.2, "min_step": -1, "max_step": 4},
                    "rounding": {"step": 1, "mode": "nearest"},
                    "provenance": {**planned, "derivation": "scale"}}],
        "rhythms": [{"id": "baseline", "unit": "css-px", "step": step, "origin": 0,
                     "provenance": {**planned, "derivation": "line-height-body"}}],
        "grids": [{"id": "desktop", "unit": "css-px", "container_inline_size": 1200, "columns": 12,
                   "column_width": 70, "gutter": 24, "margin_inline_start": 48, "margin_inline_end": 48,
                   "provenance": {**planned, "derivation": "grid-desktop"}}],
    },
    "derivations": [
        {"id": "scale", "method": "scale.modular-rounded/draft",
         "inputs": {"base": body, "ratio": 1.2, "steps": [-1, 4], "rounding": "nearest 1px"},
         "note": "The ratio is the designer's choice, not a recommendation of Lutea."},
        {"id": "line-height-body", "method": "line-height.ink-collision-free/draft",
         "inputs": {"font_size_px": body, "clearance_px": clearance, "rhythm_step_px": step},
         "facts": [
             {"name": f"ink_top.{f}", "value": top, "unit": "font-unit", "source": f"sha256:{h} (D1 glyph_bounds, max y1 over all glyphs)"}
             for f, (top, bottom, h) in facts.items()
         ] + [
             {"name": f"ink_bottom.{f}", "value": bottom, "unit": "font-unit", "source": f"sha256:{h} (D1 glyph_bounds, min y0 over all glyphs)"}
             for f, (top, bottom, h) in facts.items()
         ],
         "note": f"Upper bound from single-glyph extremes across both fonts (highest top minus lowest bottom = {span:g} units): "
                 f"ceil(({need - clearance:.3f} + {clearance}) / {step}) x {step} = {line_height:g}px. "
                 "Mark stacking from shaped text is measured in PP.2; until then this bound is conservative for "
                 "base glyphs and not proven for stacked marks."},
        {"id": "grid-desktop", "method": "grid.columns-integer/draft",
         "inputs": {"container_px": 1200, "columns": 12, "gutter_px": 24, "margins_px": 48},
         "note": "column = (1200 - 2x48 - 11x24) / 12 = 70, an integer, so no rounding is needed."},
    ],
}
write("planned/bilingual.contract.json", contract_planned)
