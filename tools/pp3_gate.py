"""PP.3 acceptance: plan → draw → check (docs/roadmap.md §MP, docs/adr/0018-geometric-planning.md).

For each of the three domain profiles, an Arabic intent and a bilingual one (Arabic first), each
right-to-left and mirrored, that leave to `tastir plan` what PP.3 computes: a part of every grid,
and the rhythm (and the spacing scale where the profile declares none) from a base unit.

1. **plan**: `tastir plan` writes the contract; nothing may be infeasible, undecided or unplanned.
2. **draw**: a page per breakpoint or page size, generated from that contract and nothing else for
   every size: the grid's container, margins, columns and gutters, the gap between blocks taken from
   the spacing scale, each role's font size, line height and family, and the secondary script at the
   harmonized size. The intent supplies only the text, the elements' ids and the font files. Every
   piece of text is an element with an id, the secondary script's too, and a last row holds one
   empty box in each column.
3. **check**: `tastir measure` reads the page in Chromium, and `tastir check` reads the scene
   a) against the planned contract exactly as `plan` wrote it, and
   b) against the same contract with rules that hold the drawing to the planned system: every box
      starts and ends on a column line, stacked elements are apart by a value of the spacing scale,
      every text has its role's size, line height and family (the secondary script its harmonized
      size and its own family), and no ink leaves the grid container. (Not held: that ink stays
      within its column. A glyph's ink reaches past the edge of its line, in Amiri by a few px, and
      the planned grid reserves nothing for it.)
   Both must give zero violations and zero abstentions. What the contract has no rule for is read
   from the scene: each box sits on exactly the columns it was given (the column width and the
   gutter), and its block-start edge and block size are whole rhythm steps.
4. **each defect must be caught**: one page of each domain is drawn again with one defect at a time
   (an element shifted, a size, a line height, a gap, the column width, and in the secondary script
   a size and a family), and the check must name it.

Usage (standard library only):
  python3 -I tools/pp3_gate.py <work> --tastir target/release/tastir [--out summary.json]
`scripts/pp3-gate.sh` builds and runs it. Exit 0 when every page passes and every defect is caught.
"""
import argparse
import copy
import json
import math
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
PER_INCH = {"css-px": 96.0, "pt": 72.0, "mm": 25.4}
CSS_UNIT = {"css-px": "px", "pt": "pt", "mm": "mm", "px": "px"}
TOKEN_UNIT = {"px": "css-px", "pt": "pt", "mm": "mm"}
DOMAINS = ("ui", "slides", "editorial")
VARIANTS = ("arabic", "bilingual")
DIRECTIONS = ("rtl", "ltr")
DEFECTS = ("shifted", "size", "line-height", "gap", "columns")
SECONDARY_DEFECTS = ("secondary-size", "secondary-family")
SLACK = 0.1  # css px: Chromium lays out in units of 1/64 px, and mm are not whole px
TOLERANCE = {"value": 0.5, "unit": "css-px",
             "reason": "assumption ا-2 (0.5 px), the tolerance the example profiles use"}


def px(value, unit):
    return value * PER_INCH["css-px"] / PER_INCH[TOKEN_UNIT.get(unit, unit)]


def read(path):
    return json.loads(Path(path).read_text(encoding="utf-8"))


def write(path, doc):
    Path(path).write_text(json.dumps(doc, ensure_ascii=False, indent=1) + "\n", encoding="utf-8")


def fail(message):
    sys.exit(f"pp3-gate: {message}")


# ---------------------------------------------------------------- the intents

def intent_for(domain, variant, direction):
    """The example intent of the domain, with what PP.3 computes left to it."""
    intent = read(ROOT / f"examples/intent/{domain}-bilingual.intent.json")
    intent["id"] = f"pp3-{domain}-{variant}"
    intent.pop("description", None)
    intent["direction"] = direction
    for f in intent["fonts"]:
        f["file"] = str((ROOT / "examples/intent" / f["file"]).resolve())
    choices = intent["choices"]
    choices.pop("rhythm", None)
    if domain == "ui":
        choices["base_unit"] = {"value": 4, "unit": "css-px"}
        for grid in choices["grids"].values():
            del grid["column_width"]
    elif domain == "slides":
        choices["base_unit"] = {"value": 8, "unit": "css-px"}
        del choices["spacing"]
        del choices["grid"]["column_width"]
    else:
        # In points, the unit of the type: 3 pt is 4 px. The grid already leaves its column width out.
        choices["base_unit"] = {"value": 3, "unit": "pt"}
        for role in intent["roles"]:
            if role["id"] == "body":
                del role["line_height"]  # the example declares an unsafe one, on purpose
            if role["id"] == "caption":
                # The example's 8 pt caption is not a step of its scale, so its own page would fail
                # the profile's size rule; here it is set at a step, and bound so the rule applies.
                del role["font_size"]
                role["type_step"] = -1
                role["select"] = {"css": ["#caption"]}
    if variant == "bilingual":
        # A typographic finding, not a geometric one (ADR-0017 §8): `min-font-size` now holds the Latin text at
        # its harmonized size too, and in the three examples it is under the declared minimum (ui: 16 and 13 px
        # at the x-height factor 0.583 give 9.3 and 7.6 px against 12; slides: 24 px x the declared 0.9 gives
        # 21.6 against 24; editorial: the caption's Latin below 7 pt). The examples keep the finding;
        # this gate, which holds the geometry, leaves the minimum out, so the system it draws is the same.
        intent["constraints"] = [c for c in intent["constraints"] if c["kind"]["type"] != "min-font-size"]
    if variant == "arabic":
        first = intent["scripts"][0]
        intent["scripts"] = [first]
        intent["fonts"] = [f for f in intent["fonts"] if first["script"] in f["scripts"]]
        intent["content"] = [c for c in intent["content"] if c["lang"] in first["languages"]]
        choices.pop("harmonization", None)
    return intent


def plan(tastir, work, name, intent, domain):
    ipath = work / "intents" / f"{name}.intent.json"
    write(ipath, intent)
    report_path = work / "intents" / f"{name}.plan.json"
    contract_path = work / "intents" / f"{name}.contract.json"
    r = subprocess.run([tastir, "plan", str(ipath), "--profile", str(ROOT / f"examples/profiles/{domain}.profile.json"),
                        "--out", str(report_path), "--contract", str(contract_path)], capture_output=True, text=True)
    if r.returncode != 0:
        fail(f"tastir plan {name} exited {r.returncode}: {r.stderr}")
    report = read(report_path)
    s = report["summary"]
    if s["infeasible"] or s["abstain"] or s["unplanned"]:
        fail(f"{name}: the plan is not complete: {s}, {report['unplanned']}")
    return report, read(contract_path)


# ---------------------------------------------------------------- drawing

def viewport(intent, entry):
    """The breakpoint's or page's inline size in CSS px, whole."""
    e = next(e for e in intent["space"]["entries"] if e["id"] == entry)
    inline = e.get("inline_size")
    if inline is None:
        profile = read(ROOT / f"examples/profiles/{intent['profile']['id']}.profile.json")
        inline = next(s for s in profile["planning"]["sizes"] if s["id"] == e["preset"])["inline_size"]
    return math.ceil(px(inline, intent["space"]["unit"]) - 1e-9)


def stack_gap(contract):
    """The smallest spacing of the planned scale that is at least two rhythm steps and a whole number
    of them, as (value, unit)."""
    scale, rhythm = contract["system"]["spacing"][0], contract["system"]["rhythms"][0]
    step = px(rhythm["step"], rhythm["unit"])
    for m in sorted(scale["multiples"]):
        v = px(scale["base"] * m, scale["unit"])
        k = v / step
        if v >= 2 * step - 1e-9 and abs(k - round(k)) < 1e-9:
            return scale["base"] * m, scale["unit"]
    fail("no spacing of the planned scale is a whole number of rhythm steps")


def esc(t):
    return t.replace("&", "&amp;").replace("<", "&lt;").replace(">", "&gt;")


def draw(intent, contract, entry, defect=None):
    """The page of one space entry, with one defect when asked. Returns the page and what is on it:
    `texts` (each element with its role, script and columns), `stacked` (ids one under another),
    `markers` (the empty box of each column) and, with a defect, the rule and element that must be
    reported (`want`)."""
    grid = next(g for g in contract["system"]["grids"] if g["id"] == entry)
    u = CSS_UNIT[grid["unit"]]
    tokens = contract["tokens"]
    rhythm = contract["system"]["rhythms"][0]
    step_css = f"{rhythm['step']!r}{CSS_UNIT[rhythm['unit']]}"
    families = {f["id"]: tokens[f"font.family.{f['id']}"]["$value"][0] for f in intent["fonts"]}
    of_script = {s: f["id"] for f in intent["fonts"] for s in f["scripts"]}
    primary = intent["scripts"][0]
    secondary = intent["scripts"][1] if len(intent["scripts"]) > 1 else None
    harmonizations = contract["system"].get("harmonizations", [])
    factor = harmonizations[0]["factor"] if harmonizations else 1.0
    first_family = families[of_script[primary["script"]]]
    second_family = families[of_script[secondary["script"]]] if secondary else None
    gap, gap_unit = stack_gap(contract)
    gap_css = f"{gap!r}{CSS_UNIT[gap_unit]}"

    faces = "".join(f'@font-face {{ font-family: "{families[f["id"]]}"; src: url("{Path(f["file"]).as_uri()}"); }}\n'
                    for f in intent["fonts"])
    size_of = lambda role: tokens[f"font.size.{role}"]["$value"]  # noqa: E731
    roles = sorted(contract["roles"], key=lambda r: -px(size_of(r["id"])["value"], size_of(r["id"])["unit"]))
    blocks, texts, stacked = [], [], []
    row = 0
    for role in roles:
        rid = role["id"]
        selectors = role["select"]["css"]
        size, line = size_of(rid), tokens[f"line-height.{rid}"]["$value"]
        samples = [c for c in intent["content"] if c["role"] == rid]
        first = [c for c in samples if c["lang"] in primary["languages"]]
        other = [c for c in samples if secondary and c["lang"] in secondary["languages"]]
        # Several short texts sit side by side on the columns; anything else takes a row each.
        side_by_side = len(selectors) > 1 and all(len(c["text"]) <= 20 for c in samples)
        span = max(1, grid["columns"] // (2 * len(selectors))) if side_by_side else grid["columns"]
        for i, selector in enumerate(selectors):
            eid = selector.removeprefix("#")
            if i == 0 or not side_by_side:
                row += 1
                stacked.append(eid)
            column = 1 + (i * span if side_by_side else 0)
            place = {"role": rid, "column": column, "span": span}
            # The element's share of the samples, dealt in turn over the role's elements.
            mine = lambda group: group[i::len(selectors)] or group[:1]  # noqa: E731
            lead, *more = mine(first)
            texts.append({"id": eid, "script": "primary", **place})
            children = []
            for k, c in enumerate(more):
                children.append({"id": f"{eid}-p{k}", "lang": c["lang"], "text": c["text"], "dir": None,
                                 "family": None, "size": None})
                texts.append({"id": f"{eid}-p{k}", "script": "primary", **place})
            for k, c in enumerate(mine(other)):
                children.append({"id": f"{eid}-s{k}", "lang": c["lang"], "text": c["text"], "dir": "ltr",
                                 "family": second_family, "size": size["value"] * factor})
                texts.append({"id": f"{eid}-s{k}", "script": "secondary", **place})
            blocks.append({"id": eid, "row": row, "column": column, "span": span, "lang": lead["lang"],
                           "family": first_family, "size": size["value"], "unit": size["unit"],
                           "line": f"{line['value']!r}{line['unit']}", "extra": "", "text": lead["text"],
                           "children": children})
    markers = [f"col-{k + 1}" for k in range(grid["columns"])]

    by_id = {b["id"]: b for b in blocks}
    role_of = {t["id"]: t["role"] for t in texts}
    column_width = grid["column_width"]
    want = None
    if defect == "shifted":
        by_id[stacked[0]]["extra"] += "; margin-inline-start: 3px"
        want = ("gate.column-start", stacked[0])
    elif defect == "size":
        by_id[stacked[1]]["size"] += 1.5
        want = (f"gate.size.{role_of[stacked[1]]}", stacked[1])
    elif defect == "line-height":
        b = by_id[stacked[1]]
        b["line"] = f"calc({b['line']} + {step_css})"
        want = (f"gate.line-height.{role_of[stacked[1]]}", stacked[1])
    elif defect == "gap":
        by_id[stacked[-1]]["extra"] += "; margin-block-start: 3px"
        want = ("gate.stack-gap", stacked[-1])
    elif defect == "columns":
        column_width -= 3
        want = ("gate.column-end", markers[0])
    elif defect in SECONDARY_DEFECTS:
        block, child = next((b, c) for b in blocks for c in b["children"] if c["dir"] == "ltr")
        if defect == "secondary-size":
            child["size"] += 1.5
            want = (f"gate.size.{role_of[block['id']]}.secondary", child["id"])
        else:
            child["family"] = first_family
            want = (f"gate.family.{role_of[block['id']]}.secondary", child["id"])

    def element(b):
        inner = esc(b["text"])
        for c in b["children"]:
            attrs = f' dir="{c["dir"]}"' if c["dir"] else ""
            style = f' style="font-family: \'{c["family"]}\'; font-size: {c["size"]!r}{b["unit"]}"' if c["family"] else ""
            inner += f'<div id="{c["id"]}" lang="{c["lang"]}"{attrs}{style}>{esc(c["text"])}</div>'
        return (f'<div id="{b["id"]}" class="e" lang="{b["lang"]}" style="grid-row: {b["row"]}; '
                f'grid-column: {b["column"]} / span {b["span"]}; font-family: \'{b["family"]}\'; '
                f'font-size: {b["size"]!r}{b["unit"]}; line-height: {b["line"]}{b["extra"]}">{inner}</div>')

    body = "\n".join([element(b) for b in blocks] +
                     [f'<div id="{m}" style="grid-row: {row + 1}; grid-column: {k + 1}; block-size: {step_css}"></div>'
                      for k, m in enumerate(markers)])
    container = f"{grid['container_inline_size']!r}{u}"
    html = f"""<!doctype html>
<html lang="{primary['languages'][0]}" dir="{intent['direction']}">
<head>
<meta charset="utf-8">
<style>
{faces}html, body {{ margin: 0; padding: 0; background: #fff; color: #000; }}
#grid {{ display: grid; box-sizing: border-box; inline-size: {container}; margin-inline: auto;
  padding-block: {gap_css}; padding-inline-start: {grid['margin_inline_start']!r}{u};
  padding-inline-end: {grid['margin_inline_end']!r}{u};
  grid-template-columns: repeat({grid['columns']}, {column_width!r}{u}); column-gap: {grid['gutter']!r}{u};
  row-gap: {gap_css}; align-content: start; align-items: start; justify-content: start; }}
.e {{ margin: 0; min-inline-size: 0; font-kerning: normal; font-synthesis: none; }}
</style>
</head>
<body>
<main id="grid">
{body}
</main>
</body>
</html>
"""
    return {"html": html, "texts": texts, "blocks": [b["id"] for b in blocks], "stacked": stacked,
            "markers": markers, "want": want}


# ---------------------------------------------------------------- checking

def gate_contract(intent, contract, entry, page):
    """The planned contract with the rules that hold the drawing to the planned system."""
    c = copy.deepcopy(contract)
    tokens = c["tokens"]
    families = {f["id"]: tokens[f"font.family.{f['id']}"]["$value"][0] for f in intent["fonts"]}
    of_script = {s: f["id"] for f in intent["fonts"] for s in f["scripts"]}
    harmonizations = c["system"].get("harmonizations", [])
    factor = harmonizations[0]["factor"] if harmonizations else 1.0
    role = lambda rid, ids: {"id": rid, "select": {"css": [f"#{e}" for e in ids]}}  # noqa: E731

    def rule(rid, roles, kind, tol=TOLERANCE):
        return {"id": rid, "applies_to": roles, "kind": kind, **({"tolerance": tol} if tol else {})}

    texts = [t["id"] for t in page["texts"]]
    c["roles"] += [role("gate-blocks", page["blocks"]), role("gate-boxes", texts + page["markers"]),
                   role("gate-stack", page["stacked"])]
    on_grid = lambda edge, lines: {"type": "align-edge", "edge": edge, "geometry": "layout",  # noqa: E731
                                   "target": {"kind": "grid", "grid": entry, "lines": lines}}
    c["rules"] += [
        rule("gate.column-start", ["gate-boxes"], on_grid("inline-start", "column-start")),
        rule("gate.column-end", ["gate-boxes"], on_grid("inline-end", "column-end")),
        rule("gate.stack-gap", ["gate-stack"], {"type": "spacing", "axis": "block", "geometry": "layout",
                                                "allowed": {"scales": ["space"]}}),
        # On the grid's own children: their container is the grid, margins included. A text nested
        # in an element has that element's column as its container, which glyph ink may reach past.
        rule("gate.ink-inside", ["gate-blocks"], {"type": "no-overflow", "geometry": "ink"}),
    ]
    size_rule = lambda prop, token: {"type": "size-in-tokens", "property": prop,  # noqa: E731
                                     "allowed": {"tokens": [token]}}
    for rid in sorted({t["role"] for t in page["texts"]}):
        for script, suffix in (("primary", ""), ("secondary", ".secondary")):
            ids = [t["id"] for t in page["texts"] if t["role"] == rid and t["script"] == script]
            if not ids:
                continue
            members = f"gate-{script}-{rid}"
            c["roles"].append(role(members, ids))
            size = tokens[f"font.size.{rid}"]["$value"]
            size_token = f"font.size.{rid}"
            if script == "secondary":
                size_token = f"gate.secondary-size.{rid}"
                tokens[size_token] = {"$type": "dimension",
                                      "$value": {"value": size["value"] * factor, "unit": size["unit"]}}
            family = families[of_script[intent["scripts"][0 if script == "primary" else 1]["script"]]]
            c["rules"] += [
                rule(f"gate.size.{rid}{suffix}", [members], size_rule("font-size", size_token)),
                rule(f"gate.line-height.{rid}{suffix}", [members], size_rule("line-height", f"line-height.{rid}")),
                rule(f"gate.family.{rid}{suffix}", [members], {"type": "font-identity", "families": [family]}, None),
            ]
    return c


def run_check(tastir, scene, contract_path, out_path):
    r = subprocess.run([tastir, "check", str(scene), str(contract_path)], capture_output=True, text=True)
    if r.returncode not in (0, 1):
        fail(f"tastir check {scene} {contract_path}: {r.stderr}")
    out_path.write_text(r.stdout, encoding="utf-8")
    findings = json.loads(r.stdout)
    notes = [line for line in r.stderr.splitlines() if "[" in line]
    return findings, notes


def violations(findings):
    return sorted({(f["rule"], f["elements"][0]) for f in findings["findings"] if f["outcome"]["status"] == "violation"})


def layout_rect(element):
    """The element's layout box as (left, top, right, bottom) in CSS px."""
    r = element["geometry"]["layout"]["rect"]
    return r["x0"], r["y0"], r["x1"], r["y1"]


def scene_errors(scene_path, intent, contract, entry, page):
    """What the contract has no rule for, read from the scene, as the largest distance in px:
    each box from the exact columns it was given, and its block-start edge and block size from a
    whole number of rhythm steps."""
    elements = {e["id"]: e for e in read(scene_path)["elements"]}
    grid = next(g for g in contract["system"]["grids"] if g["id"] == entry)
    rhythm = contract["system"]["rhythms"][0]
    step, origin = px(rhythm["step"], rhythm["unit"]), px(rhythm["origin"], rhythm["unit"])
    width, gutter, margin = (px(grid[k], grid["unit"]) for k in ("column_width", "gutter", "margin_inline_start"))
    left, top, right, _bottom = layout_rect(elements["#grid"])
    boxes = [(t["id"], t["column"], t["span"]) for t in page["texts"]] \
        + [(m, k + 1, 1) for k, m in enumerate(page["markers"])]
    columns = rhythm_off = 0.0
    off = lambda v: abs(v - round(v / step) * step)  # noqa: E731
    for eid, column, span in boxes:
        x0, y0, x1, y1 = layout_rect(elements[f"#{eid}"])
        start = right - x1 if intent["direction"] == "rtl" else x0 - left
        want_start = margin + (column - 1) * (width + gutter)
        want_size = span * width + (span - 1) * gutter
        columns = max(columns, abs(start - want_start), abs((x1 - x0) - want_size))
        rhythm_off = max(rhythm_off, off(y0 - top - origin), off(y1 - y0))
    return columns, rhythm_off, len(boxes)


def measure(tastir, page, scene, width):
    r = subprocess.run([tastir, "measure", str(page), "--viewport", f"{width}x1400", "--out", str(scene)],
                       capture_output=True, text=True)
    if r.returncode != 0:
        fail(f"tastir measure {page}: {r.stderr}")


# ---------------------------------------------------------------- the run

def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("work", type=Path)
    ap.add_argument("--tastir", required=True)
    ap.add_argument("--out", type=Path)
    args = ap.parse_args()
    work = args.work.resolve()
    for sub in ("intents", "pages", "scenes", "findings"):
        (work / sub).mkdir(parents=True, exist_ok=True)
    tastir = str(Path(args.tastir).resolve())
    rows, defects, problems = [], [], []
    expected_pages = 0

    def render(name, intent, page, entry):
        path = work / "pages" / f"{name}.html"
        path.write_text(page["html"], encoding="utf-8")
        scene = work / "scenes" / f"{name}.scene.json"
        measure(tastir, path, scene, viewport(intent, entry))
        return scene

    for domain in DOMAINS:
        for variant in VARIANTS:
            for direction in DIRECTIONS:
                name = f"{domain}-{variant}-{direction}"
                intent = intent_for(domain, variant, direction)
                _report, contract = plan(tastir, work, name, intent, domain)
                entries = [e["id"] for e in intent["space"]["entries"]]
                grids = [g["id"] for g in contract["system"]["grids"]]
                if sorted(grids) != sorted(entries):
                    fail(f"{name}: a grid for every space entry was expected: {entries}, planned {grids}")
                expected_pages += len(entries)
                for entry in entries:
                    page_name = f"{name}-{entry}"
                    page = draw(intent, contract, entry)
                    scene = render(page_name, intent, page, entry)
                    planned_path = work / "intents" / f"{name}.contract.json"
                    planned, notes_a = run_check(tastir, scene, planned_path, work / "findings" / f"{page_name}.planned.json")
                    gate_path = work / "intents" / f"{page_name}.gate-contract.json"
                    write(gate_path, gate_contract(intent, contract, entry, page))
                    gate, notes_b = run_check(tastir, scene, gate_path, work / "findings" / f"{page_name}.gate.json")
                    columns, rhythm_off, boxes = scene_errors(scene, intent, contract, entry, page)
                    methods = sorted({d["method"] for d in contract["derivations"]
                                      if d["id"].split(".")[0] in ("grid", "rhythm", "spacing")})
                    secondary = sum(t["script"] == "secondary" for t in page["texts"])
                    if (variant == "bilingual") != (secondary > 0):
                        problems.append(f"{page_name}: {secondary} texts in a secondary script on a {variant} page")
                    rows.append({"page": page_name, "domain": domain, "variant": variant, "direction": direction,
                                 "entry": entry, "boxes": boxes, "secondary_texts": secondary,
                                 "planned": planned["summary"], "gate": gate["summary"],
                                 "columns_worst_px": round(columns, 4), "rhythm_worst_px": round(rhythm_off, 4),
                                 "geometry_methods": methods})
                    for label, found, notes in (("planned contract", planned, notes_a), ("gate contract", gate, notes_b)):
                        s = found["summary"]
                        if s["violation"] or s["abstain"] or not s["pass"]:
                            bad = [(f["rule"], f["elements"][:1], f["outcome"]) for f in found["findings"]
                                   if f["outcome"]["status"] != "pass"]
                            problems.append(f"{page_name}, {label}: {s} {bad[:4]} {notes[:3]}")
                    if columns > SLACK:
                        problems.append(f"{page_name}: off its columns by {columns:.3f} px")
                    if rhythm_off > SLACK:
                        problems.append(f"{page_name}: off the rhythm by {rhythm_off:.3f} px")

                    # One defect at a time, on the domain's bilingual right-to-left page.
                    if variant == "bilingual" and direction == "rtl" and entry == entries[-1]:
                        for defect in DEFECTS + SECONDARY_DEFECTS:
                            broken = draw(intent, contract, entry, defect)
                            scene = render(f"{page_name}.{defect}", intent, broken, entry)
                            found, _notes = run_check(tastir, scene, gate_path,
                                                      work / "findings" / f"{page_name}.{defect}.json")
                            rule, element = broken["want"]
                            got = violations(found)
                            caught = (rule, f"#{element}") in got
                            defects.append({"page": page_name, "defect": defect, "expected": [rule, f"#{element}"],
                                            "violations": len(got), "caught": caught})
                            if not caught:
                                problems.append(f"{page_name}, defect {defect}: expected {rule} on #{element}, got {got[:6]}")

    width = max(len(r["page"]) for r in rows)
    print(f"{'page':<{width}}  boxes  planned contract  with gate rules  columns px  rhythm px")
    print(f"{'':<{width}}         pass/viol/abst    pass/viol/abst")
    for r in rows:
        a, b = r["planned"], r["gate"]
        print(f"{r['page']:<{width}}  {r['boxes']:>5}  {a['pass']:>6}/{a['violation']}/{a['abstain']:<7}  "
              f"{b['pass']:>6}/{b['violation']}/{b['abstain']:<6}  {r['columns_worst_px']:>10}  {r['rhythm_worst_px']:>9}")
    for d in defects:
        print(f"defect {d['page']} {d['defect']:<16} {'caught' if d['caught'] else 'MISSED'} ({d['expected'][0]})")
    if len(rows) != expected_pages or len(defects) != len(DOMAINS) * len(DEFECTS + SECONDARY_DEFECTS):
        problems.append(f"{len(rows)} pages of {expected_pages}, {len(defects)} defects drawn: some were skipped")
    summary = {"pages": rows, "defects": defects, "problems": problems}
    if args.out:
        write(args.out, summary)
    if problems:
        print("\n".join(problems), file=sys.stderr)
        sys.exit(1)
    total = sum(r["planned"]["violation"] + r["gate"]["violation"] for r in rows)
    print(f"pp3-gate: {len(rows)} pages, {total} violations; {len(defects)} defects, all caught")


if __name__ == "__main__":
    main()
