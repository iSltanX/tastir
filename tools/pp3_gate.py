"""PP.3 acceptance: plan → draw → check (docs/roadmap.md §MP, docs/adr/0018-geometric-planning.md).

For each of the three domain profiles, an Arabic intent and a bilingual one (Arabic first), each
right-to-left and mirrored, that leave to `lutea plan` what PP.3 computes: a part of every grid,
and the rhythm (and the spacing scale where the profile declares none) from a base unit.

1. **plan**: `lutea plan` writes the contract; nothing may be infeasible, undecided or unplanned.
2. **draw**: a page per breakpoint or page size, generated from that contract and nothing else for
   every size: the grid's container, margins, columns and gutters, the gap between blocks taken from
   the spacing scale, each role's font size, line height and family, and the secondary script at the
   harmonized size. The intent supplies only the text, the elements' ids and the font files.
3. **check**: `lutea measure` reads the page in Chromium, and `lutea check` reads the scene
   a) against the planned contract exactly as `plan` wrote it, and
   b) against the same contract with rules that hold the drawing to the planned geometry: every
      element starts on a column line, stacked elements are apart by a value of the spacing scale,
      the planned families are the ones set, and no ink leaves its container.
   Both must give zero violations and zero abstentions. The rhythm has no rule in the contract
   format, so it is read from the scene: every element's block-start edge and block size are whole
   rhythm steps from the container's block-start edge.
4. **a broken page must fail**: one page of each domain is drawn again with an element shifted off
   its column, a size off the scale and a gap off the spacing scale; the check must name all three.

Usage (standard library only):
  python3 -I tools/pp3_gate.py <work> --lutea target/release/lutea [--out summary.json]
`scripts/pp3-gate.sh` builds and runs it. Exit 0 when every page passes and every broken page fails.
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
RHYTHM_SLACK = 0.1  # css px: Chromium lays out in units of 1/64 px, and mm are not whole px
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
    if variant == "arabic":
        first = intent["scripts"][0]
        intent["scripts"] = [first]
        intent["fonts"] = [f for f in intent["fonts"] if first["script"] in f["scripts"]]
        intent["content"] = [c for c in intent["content"] if c["lang"] in first["languages"]]
        choices.pop("harmonization", None)
    return intent


def plan(lutea, work, name, intent, domain):
    ipath = work / "intents" / f"{name}.intent.json"
    write(ipath, intent)
    report_path = work / "intents" / f"{name}.plan.json"
    contract_path = work / "intents" / f"{name}.contract.json"
    r = subprocess.run([lutea, "plan", str(ipath), "--profile", str(ROOT / f"examples/profiles/{domain}.profile.json"),
                        "--out", str(report_path), "--contract", str(contract_path)], capture_output=True, text=True)
    if r.returncode != 0:
        fail(f"lutea plan {name} exited {r.returncode}: {r.stderr}")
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


def draw(intent, contract, entry, broken=False):
    """The page of one space entry. Returns (html, element ids, ids stacked one under another)."""
    grid = next(g for g in contract["system"]["grids"] if g["id"] == entry)
    u = CSS_UNIT[grid["unit"]]
    tokens = contract["tokens"]
    families = {f["id"]: tokens[f"font.family.{f['id']}"]["$value"][0] for f in intent["fonts"]}
    of_script = {s: f["id"] for f in intent["fonts"] for s in f["scripts"]}
    primary = intent["scripts"][0]
    secondary = intent["scripts"][1] if len(intent["scripts"]) > 1 else None
    harmonizations = contract["system"].get("harmonizations", [])
    factor = harmonizations[0]["factor"] if harmonizations else 1.0
    gap, gap_unit = stack_gap(contract)
    gap_css = f"{gap!r}{CSS_UNIT[gap_unit]}"

    faces = "".join(f'@font-face {{ font-family: "{families[f["id"]]}"; src: url("{Path(f["file"]).as_uri()}"); }}\n'
                    for f in intent["fonts"])
    size_of = lambda role: tokens[f"font.size.{role}"]["$value"]  # noqa: E731
    roles = sorted(contract["roles"], key=lambda r: -px(size_of(r["id"])["value"], size_of(r["id"])["unit"]))
    blocks, ids, stacked = [], [], []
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
            ids.append(eid)
            # The element's share of the samples, dealt in turn over the role's elements.
            mine = lambda group: group[i::len(selectors)] or group[:1]  # noqa: E731
            head, *tail = mine(first)
            # The first text is the element's own (the check reads its runs); the rest are blocks in it.
            inner = esc(head["text"])
            inner += "".join(f'<div lang="{c["lang"]}">{esc(c["text"])}</div>' for c in tail)
            if other:
                font = families[of_script[secondary["script"]]]
                inner += "".join(
                    f'<div lang="{c["lang"]}" dir="ltr" style="font-family: \'{font}\'; '
                    f'font-size: {size["value"] * factor!r}{size["unit"]}">{esc(c["text"])}</div>' for c in mine(other))
            blocks.append({"id": eid, "row": row, "column": 1 + (i * span if side_by_side else 0), "span": span,
                           "lang": head["lang"], "family": families[of_script[primary["script"]]],
                           "size": size["value"], "unit": size["unit"], "line": f"{line['value']!r}{line['unit']}",
                           "extra": "", "inner": inner})

    if broken:
        # Three defects: an element shifted off its column line, a size that is no step of the scale,
        # and a gap that is no value of the spacing scale.
        by_id = {b["id"]: b for b in blocks}
        by_id[stacked[0]]["extra"] += "; margin-inline-start: 3px"
        by_id[stacked[1]]["size"] += 1.5
        by_id[stacked[-1]]["extra"] += "; margin-block-start: 3px"

    body = "\n".join(
        f'<div id="{b["id"]}" class="e" lang="{b["lang"]}" style="grid-row: {b["row"]}; '
        f'grid-column: {b["column"]} / span {b["span"]}; font-family: \'{b["family"]}\'; '
        f'font-size: {b["size"]!r}{b["unit"]}; line-height: {b["line"]}{b["extra"]}">{b["inner"]}</div>'
        for b in blocks)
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
  grid-template-columns: repeat({grid['columns']}, {grid['column_width']!r}{u}); column-gap: {grid['gutter']!r}{u};
  row-gap: {gap_css}; align-content: start; align-items: start; }}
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
    return html, ids, stacked


# ---------------------------------------------------------------- checking

def gate_contract(contract, entry, ids, stacked):
    """The planned contract with the rules that hold the drawing to the planned geometry."""
    c = copy.deepcopy(contract)
    c["roles"] += [{"id": "gate-all", "select": {"css": [f"#{e}" for e in ids]}},
                   {"id": "gate-stack", "select": {"css": [f"#{e}" for e in stacked]}}]
    families = sorted(t["$value"][0] for p, t in c["tokens"].items() if p.startswith("font.family."))
    rule = lambda rid, roles, kind, tol=TOLERANCE: {"id": rid, "applies_to": roles, "kind": kind,  # noqa: E731
                                                    **({"tolerance": tol} if tol else {})}
    c["rules"] += [
        rule("gate.column-start", ["gate-all"], {"type": "align-edge", "edge": "inline-start", "geometry": "layout",
                                                 "target": {"kind": "grid", "grid": entry, "lines": "column-start"}}),
        rule("gate.stack-gap", ["gate-stack"], {"type": "spacing", "axis": "block", "geometry": "layout",
                                                "allowed": {"scales": ["space"]}}),
        rule("gate.family", ["gate-all"], {"type": "font-identity", "families": families}, None),
        rule("gate.ink-inside", ["gate-all"], {"type": "no-overflow", "geometry": "ink"}),
    ]
    return c


def run_check(lutea, scene, contract_path, out_path):
    r = subprocess.run([lutea, "check", str(scene), str(contract_path)], capture_output=True, text=True)
    if r.returncode not in (0, 1):
        fail(f"lutea check {scene} {contract_path}: {r.stderr}")
    out_path.write_text(r.stdout, encoding="utf-8")
    findings = json.loads(r.stdout)
    notes = [line for line in r.stderr.splitlines() if "[" in line]
    return findings, notes


def violations(findings):
    return sorted({(f["rule"], f["elements"][0]) for f in findings["findings"] if f["outcome"]["status"] == "violation"})


def layout_rect(element):
    """The element's layout box as [x, y, inline size, block size] in CSS px."""
    r = element["geometry"]["layout"]["rect"]
    return [r["x0"], r["y0"], r["x1"] - r["x0"], r["y1"] - r["y0"]]


def rhythm_errors(scene_path, contract, ids):
    """Largest distance, in px, of an element's block-start edge or block size from a whole number
    of rhythm steps."""
    scene = read(scene_path)
    elements = {e["id"]: e for e in scene["elements"]}
    rhythm = contract["system"]["rhythms"][0]
    step, origin = px(rhythm["step"], rhythm["unit"]), px(rhythm["origin"], rhythm["unit"])
    top = layout_rect(elements["#grid"])[1]
    off = lambda v: abs(v - round(v / step) * step)  # noqa: E731
    worst = 0.0
    for e in ids:
        _x, y, _w, h = layout_rect(elements[f"#{e}"])
        worst = max(worst, off(y - top - origin), off(h))
    return worst, step


def measure(lutea, page, scene, width):
    r = subprocess.run([lutea, "measure", str(page), "--viewport", f"{width}x1400", "--out", str(scene)],
                       capture_output=True, text=True)
    if r.returncode != 0:
        fail(f"lutea measure {page}: {r.stderr}")


# ---------------------------------------------------------------- the run

def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("work", type=Path)
    ap.add_argument("--lutea", required=True)
    ap.add_argument("--out", type=Path)
    args = ap.parse_args()
    work = args.work.resolve()
    for sub in ("intents", "pages", "scenes", "findings"):
        (work / sub).mkdir(parents=True, exist_ok=True)
    lutea = str(Path(args.lutea).resolve())
    rows, broken_rows, problems = [], [], []

    for domain in DOMAINS:
        for variant in VARIANTS:
            for direction in DIRECTIONS:
                name = f"{domain}-{variant}-{direction}"
                intent = intent_for(domain, variant, direction)
                report, contract = plan(lutea, work, name, intent, domain)
                for g in contract["system"]["grids"]:
                    entry = g["id"]
                    page_name = f"{name}-{entry}"
                    html, ids, stacked = draw(intent, contract, entry)
                    page = work / "pages" / f"{page_name}.html"
                    page.write_text(html, encoding="utf-8")
                    scene = work / "scenes" / f"{page_name}.scene.json"
                    measure(lutea, page, scene, viewport(intent, entry))
                    planned_path = work / "intents" / f"{name}.contract.json"
                    planned, notes_a = run_check(lutea, scene, planned_path, work / "findings" / f"{page_name}.planned.json")
                    gate_path = work / "intents" / f"{page_name}.gate-contract.json"
                    write(gate_path, gate_contract(contract, entry, ids, stacked))
                    gate, notes_b = run_check(lutea, scene, gate_path, work / "findings" / f"{page_name}.gate.json")
                    worst, step = rhythm_errors(scene, contract, ids)
                    methods = sorted({d["method"] for d in contract["derivations"]
                                      if d["id"].split(".")[0] in ("grid", "rhythm", "spacing")})
                    row = {"page": page_name, "domain": domain, "variant": variant, "direction": direction,
                           "entry": entry, "elements": len(ids), "planned": planned["summary"],
                           "gate": gate["summary"], "rhythm_step_px": step, "rhythm_worst_px": round(worst, 4),
                           "geometry_methods": methods}
                    rows.append(row)
                    for label, found, notes in (("planned contract", planned, notes_a), ("gate contract", gate, notes_b)):
                        s = found["summary"]
                        if s["violation"] or s["abstain"] or not s["pass"]:
                            bad = [(f["rule"], f["elements"][:1], f["outcome"]) for f in found["findings"]
                                   if f["outcome"]["status"] != "pass"]
                            problems.append(f"{page_name}, {label}: {s} {bad[:4]} {notes[:3]}")
                    if worst > RHYTHM_SLACK:
                        problems.append(f"{page_name}: off the rhythm by {worst:.3f} px (step {step} px)")

                    # The broken page of the domain: its bilingual right-to-left one.
                    if variant == "bilingual" and direction == "rtl" and entry == contract["system"]["grids"][-1]["id"]:
                        html, ids, stacked = draw(intent, contract, entry, broken=True)
                        page = work / "pages" / f"{page_name}.broken.html"
                        page.write_text(html, encoding="utf-8")
                        scene = work / "scenes" / f"{page_name}.broken.scene.json"
                        measure(lutea, page, scene, viewport(intent, entry))
                        found, _notes = run_check(lutea, scene, gate_path,
                                                  work / "findings" / f"{page_name}.broken.json")
                        got = violations(found)
                        want = {("gate.column-start", f"#{stacked[0]}"), ("text.size", f"#{stacked[1]}")}
                        spaced = any(r == "gate.stack-gap" for r, _e in got)
                        caught = want <= set(got) and spaced
                        broken_rows.append({"page": page_name, "violations": got, "caught_all_three": caught})
                        if not caught:
                            problems.append(f"{page_name}, broken page: expected {sorted(want)} and a stack gap, got {got}")

    width = max(len(r["page"]) for r in rows)
    print(f"{'page':<{width}}  elements  planned contract (pass/viol/abst)  with geometry rules  rhythm worst px")
    for r in rows:
        a, b = r["planned"], r["gate"]
        print(f"{r['page']:<{width}}  {r['elements']:>8}  {a['pass']:>14}/{a['violation']}/{a['abstain']:<14}  "
              f"{b['pass']:>8}/{b['violation']}/{b['abstain']:<8}  {r['rhythm_worst_px']:>8}")
    for r in broken_rows:
        print(f"broken {r['page']}: {len(r['violations'])} violations, all three defects named: {r['caught_all_three']}")
    summary = {"pages": rows, "broken": broken_rows, "problems": problems}
    if args.out:
        write(args.out, summary)
    if problems:
        print("\n".join(problems), file=sys.stderr)
        sys.exit(1)
    total = sum(r["planned"]["violation"] + r["gate"]["violation"] for r in rows)
    print(f"pp3-gate: {len(rows)} pages, {total} violations; {len(broken_rows)} broken pages, all refused")


if __name__ == "__main__":
    main()
