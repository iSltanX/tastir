"""`check` (status only) for the six rule types of contract 0.2 (and the harmonized values and descendants of a
0.4 size rule, ADR-0017 §8), written from the contract semantics
(docs/formats/README.md, crates/tastir-core/src/check/mod.rs documentation), not translated from the Rust.

Output: {"findings": [{"rule", "element", "status"}]}, one entry per finding, keyed by the finding's
subject (for `spacing`, the later member of each consecutive pair). Status: violation, pass or abstain.

Scope of this oracle: the root frame has the identity transform and a y-down axis. Elements in other
frames are read by `size-in-tokens` alone, which needs their frame's unit and no geometry: their run
sizes and baseline pitches are converted from that unit to the root's (MR, PR.1). Every other rule on
a scene with more than one frame, or a case it cannot decide from the documents, raises `Unsupported`
(the protocol answers `unsupported`).

Semantics, briefly:
- members: role members in role order (ids first, then CSS matches in document order), no repeats;
  an id absent from the scene abstains; an excepted member abstains and is nobody's peer;
  a proposed rule or grid abstains on every member.
- verdict: violation when |measured - expected| > tolerance, else pass; the expected value is the
  nearest allowed one; a value that meets only a proposed allowed value abstains. A deviation past
  the tolerance only by the binary representation of the numbers is on it (docs/formats/README.md:
  a slack of 1e-9 of the larger number, and of 1 at least).
- unknown geometry abstains; in `spacing` it keeps its member's place between its neighbours.
"""
import math
import re

INCH = {"css-px": 1 / 96, "pt": 1 / 72, "mm": 1 / 25.4}


class Unsupported(Exception):
    pass


def within(measured, expected, tol):
    """The one comparison with a declared tolerance every rule makes."""
    return abs(measured - expected) <= tol + max(abs(measured), abs(expected), 1) / 10 ** 9


# ------------------------------------------------------------------ units and values

def convert(value, src, dst, dpr):
    if src == dst:
        return value
    def inch(u):
        if u in INCH:
            return INCH[u]
        if u == "device-px" and dpr:
            return 1 / (96 * dpr)
        return None
    a, b = inch(src), inch(dst)
    if a is None or b is None:
        return None
    return value * a / b


def scale_values(scale):
    d = scale["definition"]
    if d["method"] == "explicit":
        vals = list(d["values"])
    else:
        vals = []
        for k in range(d["min_step"], d["max_step"] + 1):
            v = d["base"]
            for _ in range(abs(k)):
                v = v * d["ratio"] if k > 0 else v / d["ratio"]
            vals.append(v)
    r = scale.get("rounding")
    if r and r["step"] > 0:
        fn = {"nearest": lambda q: math.floor(q + 0.5), "floor": math.floor, "ceil": math.ceil}[r["mode"]]
        vals = [fn(v / r["step"]) * r["step"] for v in vals]
    return vals


def origin_of(obj):
    return (obj.get("provenance") or {}).get("origin", "declared")


def token_origin(tok):
    return ((tok.get("$extensions") or {}).get("org.tastir") or {}).get("provenance", {}).get("origin", "declared")


def allowed_values(contract, allowed, unit, dpr, ratio_base):
    """[(value in root unit, adopted)] for the tokens and scales named."""
    out = []
    def add(v, u, adopted):
        x = v * ratio_base if (u == "ratio" and ratio_base is not None) else (None if u == "ratio" else convert(v, u, unit, dpr))
        if x is not None:
            out.append((x, adopted))
    for path in allowed.get("tokens", []):
        tok = contract["tokens"][path]
        adopted = token_origin(tok) != "proposed"
        val = tok["$value"]
        if isinstance(val, dict):
            u = {"px": "css-px", "pt": "pt", "mm": "mm"}.get(val["unit"])
            if u:
                add(val["value"], u, adopted)
        elif isinstance(val, (int, float)) and not isinstance(val, bool):
            add(val, "ratio", adopted)
    system = contract.get("system", {})
    for sid in allowed.get("scales", []):
        sc = next((s for s in system.get("scales", []) if s["id"] == sid), None)
        if sc is not None:
            for v in scale_values(sc):
                add(v, sc["unit"], origin_of(sc) != "proposed")
            continue
        sp = next(s for s in system.get("spacing", []) if s["id"] == sid)
        for m in sp["multiples"]:
            add(sp["base"] * m, sp["unit"], origin_of(sp) != "proposed")
    return out


def judge(measured, allowed, tol):
    adopted = [v for v, a in allowed if a]
    proposed = [v for v, a in allowed if not a]
    if adopted:
        if any(within(measured, v, tol) for v in adopted):
            return "pass"
        if any(within(measured, v, tol) for v in proposed):
            return "abstain"
        return "violation"
    return "abstain"


# ------------------------------------------------------------------ geometry

def rect_of(element, kind):
    g = (element.get("geometry") or {}).get(kind)
    if not isinstance(g, dict) or "rect" not in g:
        return None
    r = g["rect"]
    return (r["x0"], r["y0"], r["x1"], r["y1"])


class Page:
    def __init__(self, scene):
        root = next((f for f in scene["frames"] if f["id"] == scene["root_frame"]), None)
        if root is None:
            raise Unsupported("the root frame is missing")
        if root["transform"] != [1, 0, 0, 1, 0, 0]:
            raise Unsupported("root transform is not the identity")
        if root.get("y_axis") != "down":
            raise Unsupported("this oracle reads y-down frames")
        self.unit = root["unit"]
        self.dpr = root.get("device_pixel_ratio")
        self.dir = root.get("direction")
        ext = root.get("extent")
        self.extent = (ext["x0"], ext["y0"], ext["x1"], ext["y1"]) if ext else None
        self.els = {e["id"]: e for e in scene["elements"]}
        self.order = [e["id"] for e in scene["elements"]]
        self.fonts = {f["id"]: f for f in scene.get("fonts", [])}
        self.frame_units = {f["id"]: f["unit"] for f in scene["frames"]}
        self.single_frame = len(scene["frames"]) == 1

    def in_root(self, eid, value):
        """`value`, a length in the frame of element `eid`, in the root frame's unit (None when the
        units do not convert)."""
        return convert(value, self.frame_units.get(self.els[eid]["frame"], self.unit), self.unit, self.dpr)

    def container_dir(self, eid):
        p = self.els[eid].get("parent")
        return self.els[p]["direction"] if p else self.dir

    def container_box(self, eid):
        p = self.els[eid].get("parent")
        if p:
            return rect_of(self.els[p], "layout")
        return self.extent


def inline_pos(r, d):
    """(start, end) inline coordinates: x in LTR, -x in RTL."""
    return (r[0], r[2]) if d == "ltr" else (-r[2], -r[0])


def logical(r, d):
    s, e = inline_pos(r, d)
    return {"inline-start": s, "inline-end": e, "block-start": r[1], "block-end": r[3]}


def span(r, d, axis):
    return inline_pos(r, d) if axis == "inline" else (r[1], r[3])


# ------------------------------------------------------------------ roles

CSS_SPACE = " \t\n\r\f"
ESCAPE = re.compile(r"\\(?:([0-9a-fA-F]{1,6})[ \t\n\r\f]?|(.))", re.S)


def tokens(sel):
    """The selector as (character, escaped) pairs: an escape of CSS Syntax 3 (a backslash and up to six hex
    digits, ended by a white space if there is one, or a backslash and any other character) is one character
    that is never syntax."""
    out, at = [], 0
    while at < len(sel):
        m = ESCAPE.match(sel, at) if sel[at] == "\\" else None
        if m:
            n = int(m.group(1), 16) if m.group(1) else None
            out.append((m.group(2) if n is None else
                        chr(n) if 0 < n <= 0x10FFFF and not 0xD800 <= n <= 0xDFFF else "\ufffd", True))
            at = m.end()
        else:
            if sel[at] != "\\":
                out.append((sel[at], False))
            at += 1
    return out


def cut(toks, sep):
    parts, depth = [[]], 0
    for t in toks:
        if t == ("(", False):
            depth += 1
        elif t == (")", False):
            depth = max(depth - 1, 0)
        if t == (sep, False) and depth == 0:
            parts.append([])
        else:
            parts[-1].append(t)
    return parts


def parse_steps(toks):
    out = []
    for step in cut(toks, ">"):
        while step and not step[0][1] and step[0][0] in CSS_SPACE:
            step = step[1:]
        while step and not step[-1][1] and step[-1][0] in CSS_SPACE:
            step = step[:-1]
        syntax = {c for c, escaped in step if not escaped}
        s = "".join(c for c, _ in step)
        if not step or syntax & set(CSS_SPACE):
            return None
        if step[0] == ("#", False):
            if len(step) == 1 or {c for c, escaped in step[1:] if not escaped} & set(".[:#"):
                return None
            out.append(("id", s[1:], None))
        elif step == [("*", False)]:
            out.append(("any", None, None))
        else:
            tag, _, pseudo = s.partition(":")
            if any(escaped for _, escaped in step) or not re.fullmatch(r"[A-Za-z][A-Za-z0-9-]*", tag):
                return None
            if pseudo or s.endswith(":"):
                if not re.fullmatch(r"nth-(of-type|child)\([0-9]+\)", pseudo):
                    return None
                out.append(("tag", tag.lower(), ":" + pseudo))
            else:
                out.append(("tag", tag.lower(), None))
    return out


def step_ok(c, a):
    if c[0] == "any":
        return True
    if c[0] == "id":
        return a[0] == "id" and a[1] == c[1]
    if a[0] != "tag" or a[1] != c[1]:
        return False
    return c[2] is None or c[2] == a[2]


def css_members(page, selector):
    toks = tokens(selector)
    if len(cut(toks, "+")) > 1 or len(cut(toks, "~")) > 1:
        return []
    chains = []
    for part in cut(toks, ","):
        steps = parse_steps(part)
        if steps is None:
            return []  # unresolvable: selects nothing
        chains.append(steps)
    found = []
    for eid in page.order:
        a = page.els[eid].get("anchor", {})
        if a.get("kind") != "css-selector":
            continue
        asteps = parse_steps(tokens(a["selector"]))
        if asteps is None:
            continue
        if any(len(c) == len(asteps) and all(step_ok(x, y) for x, y in zip(c, asteps)) for c in chains):
            found.append(eid)
    return found


def select(page, sel):
    ids = list(dict.fromkeys(sel.get("elements", [])))
    matched = set()
    for s in sel.get("css", []):
        matched.update(css_members(page, s))
    ids += [e for e in page.order if e in matched and e not in ids]
    return ids


# ------------------------------------------------------------------ check

def check(inp):
    scene, contract = inp["scene"], inp["contract"]
    page = Page(scene)
    roles = {r["id"]: r for r in contract.get("roles", [])}
    findings = []
    for rule in contract.get("rules", []):
        members = []
        for rid in rule["applies_to"]:
            for e in select(page, roles[rid]["select"]):
                if e not in members:
                    members.append(e)
        excepted = set()
        for ex in contract.get("exceptions", []):
            if ex["rule"] == rule["id"]:
                excepted.update(select(page, ex["select"]))
        state = {e: ("missing" if e not in page.els else "excepted" if e in excepted else "active") for e in members}
        out = lambda e, s: findings.append({"rule": rule["id"], "element": e, "status": s})  # noqa: E731
        if origin_of(rule) == "proposed":
            for e in members:
                out(e, "abstain")
            continue
        tol = 0.0
        if rule.get("tolerance"):
            t = rule["tolerance"]
            tol = convert(t["value"], t["unit"], page.unit, page.dpr)
            if tol is None:
                for e in members:
                    out(e, "abstain")
                continue
        kind = rule["kind"]
        if not page.single_frame and kind["type"] != "size-in-tokens":
            raise Unsupported("this oracle reads the geometry of single-frame scenes only")
        fn = {"align-edge": align_edge, "size-in-tokens": size_in_tokens, "spacing": spacing, "center": center,
              "no-overflow": no_overflow, "font-identity": font_identity}[kind["type"]]
        for e, s in fn(page, contract, kind, members, state, tol):
            out(e, s)
    return {"findings": findings}


def inactive(members, state):
    """Abstentions for missing and excepted members; the active ones to judge."""
    return [(e, "abstain") for e in members if state[e] != "active"], [e for e in members if state[e] == "active"]


def align_edge(page, contract, kind, members, state, tol):
    res, active = inactive(members, state)
    edge, geom = kind["edge"], kind["geometry"]
    target = kind["target"]
    if target["kind"] == "grid":
        grid = next(g for g in contract["system"]["grids"] if g["id"] == target["grid"])
        k = convert(1, grid["unit"], page.unit, page.dpr)
        if origin_of(grid) == "proposed" or edge.startswith("block") or k is None:
            return res + [(e, "abstain") for e in active]
        first = grid["margin_inline_start"] * k + (grid["column_width"] * k if target["lines"] == "column-end" else 0)
        lines = [first + i * (grid["column_width"] * k + grid["gutter"] * k) for i in range(grid["columns"])]
        size = grid["container_inline_size"] * k
        for e in active:
            r = rect_of(page.els[e], geom)
            box, d = None, None
            p = page.els[e].get("parent")
            while p:  # nearest ancestor of the grid's inline size
                pr = rect_of(page.els[p], "layout")
                if pr and within(pr[2] - pr[0], size, tol):
                    box, d = pr, page.els[p]["direction"]
                    break
                p = page.els[p].get("parent")
            if box is None and page.extent and within(page.extent[2] - page.extent[0], size, tol):
                box, d = page.extent, page.dir
            if r is None or box is None:
                res.append((e, "abstain"))
                continue
            pos = logical(r, d)[edge] - logical(box, d)["inline-start"]
            res.append((e, judge(pos, [(v, True) for v in lines], tol)))
        return res
    # shared: the coordinate most members share
    pos, dirs = {}, set()
    for e in active:
        r = rect_of(page.els[e], geom)
        if r is not None:
            d = page.container_dir(e)
            dirs.add(d)
            pos[e] = logical(r, d)[edge]
    unknown = [(e, "abstain") for e in active if e not in pos]
    if len(pos) < 2 or (edge.startswith("inline") and len(dirs) > 1):
        return res + unknown + [(e, "abstain") for e in pos]
    groups = [frozenset(f for f, q in pos.items() if within(q, v, tol)) for v in pos.values()]
    top = max(len(g) for g in groups)
    if len({g for g in groups if len(g) == top}) > 1:
        return res + unknown + [(e, "abstain") for e in pos]
    ref = min(v for v, g in zip(pos.values(), groups) if len(g) == top)
    return res + unknown + [(e, "pass" if within(v, ref, tol) else "violation") for e, v in pos.items()]


def zoom(el):
    """The CSS zoom in force on the element: computed lengths are without it."""
    try:
        z = float((el.get("computed") or {}).get("zoom", "1"))
    except ValueError:
        return 1.0
    return z if math.isfinite(z) and z > 0 else 1.0


def px(s):
    s = (s or "").strip()
    if s.endswith("px"):
        try:
            return float(s[:-2])
        except ValueError:
            return None
    return None


def below(page, eid, top):
    """True when the element `eid` is under `top` in the scene's tree (not `top` itself). A cycle of
    parents (which scene validation does not refuse) is walked at most once round."""
    p, seen = page.els[eid].get("parent"), set()
    while p and p not in seen:
        if p == top:
            return eid != top
        seen.add(p)
        p = page.els[p].get("parent")
    return False


def size_in_tokens(page, contract, kind, members, state, tol):
    res, active = inactive(members, state)
    # Contract 0.4 (ADR-0017 §8): runs in a harmonization's secondary script are judged against
    # `harmonized`, the others against `allowed`; with `descendants`, the runs of the elements under
    # the member count as its own.
    font_size = kind["property"] == "font-size"
    secondary = {h["secondary_script"] for h in contract.get("system", {}).get("harmonizations", [])} \
        if font_size and kind.get("harmonized") else set()
    for e in active:
        el = page.els[e]
        # (size in the root unit, script) of each run, each converted from its own element's frame.
        runs = [(page.in_root(e, r["font_size"]), r["script"]) for r in (el.get("text") or {}).get("runs") or []]
        if font_size and kind.get("descendants"):
            for other in page.order:
                if below(page, other, e):
                    runs += [(page.in_root(other, r["font_size"]), r["script"])
                             for r in (page.els[other].get("text") or {}).get("runs") or []]
        runs = [(v, s) for v, s in runs if v is not None and math.isfinite(v)]
        sizes = sorted({v for v, s in runs if s not in secondary})
        second = sorted({v for v, s in runs if s in secondary})
        if not runs and px((el.get("computed") or {}).get("font-size")) is not None:
            sizes = [convert(px(el["computed"]["font-size"]) * zoom(el), "css-px", page.unit, page.dpr)]
        if font_size:
            if not sizes and not second:
                res.append((e, "abstain"))
                continue
            allowed = allowed_values(contract, kind["allowed"], page.unit, page.dpr, None)
            verdicts = [judge(v, allowed, tol) for v in sizes]
            if second:
                harmonized = allowed_values(contract, kind["harmonized"], page.unit, page.dpr, None)
                verdicts += [judge(v, harmonized, tol) for v in second]
            res.append((e, "violation" if "violation" in verdicts else "abstain" if "abstain" in verdicts else "pass"))
            continue
        else:
            base = sizes[0] if sizes else None
            lh = px((el.get("computed") or {}).get("line-height"))
            if lh is not None:
                values = [lh * zoom(el)]
            else:
                # The distinct baselines of all the element's lines in block order: a line that an
                # inline element splits is listed once per text node, at one baseline (MR, PR.1).
                bl = sorted({ln["baseline"] for ln in (el.get("text") or {}).get("lines", [])
                             if isinstance(ln["baseline"], (int, float)) and math.isfinite(ln["baseline"])})
                values = sorted({v for v in (page.in_root(e, b - a) for a, b in zip(bl, bl[1:])) if v is not None})
        if not values:
            res.append((e, "abstain"))
            continue
        allowed = allowed_values(contract, kind["allowed"], page.unit, page.dpr, base)
        verdicts = [judge(v, allowed, tol) for v in values]
        res.append((e, "violation" if "violation" in verdicts else "abstain" if "abstain" in verdicts else "pass"))
    return res


def spacing(page, contract, kind, members, state, tol):
    """The gap between each two members that follow one another on the axis, on the later one. Who
    follows whom is read from the geometry the rule names, or from the layout box of a member that
    has none: that member is still there, so its neighbours do not follow one another, and the two
    gaps beside it are unknown. A member with no box at all could be anywhere: no gap is known."""
    axis, geom = kind["axis"], kind["geometry"]
    allowed = allowed_values(contract, kind["allowed"], page.unit, page.dpr, None)
    res, line, lost = [], [], False
    for e in members:
        if state[e] == "missing":
            res.append((e, "abstain"))
            continue
        box = rect_of(page.els[e], geom)
        place = box or rect_of(page.els[e], "layout")
        if place is None:
            res.append((e, "abstain"))
            lost = True
        else:
            line.append((e, box, place, page.container_dir(e)))
    if axis == "inline" and len({d for *_, d in line}) > 1:
        return res + [(e, "abstain") for e, *_ in line]
    line.sort(key=lambda m: span(m[2], m[3], axis)[0])  # stable: role order on ties
    if len(line) == 1:
        return res + [(line[0][0], "abstain")]
    for (a, box_a, _, _), (b, box_b, _, d) in zip(line, line[1:]):
        if lost or box_a is None or box_b is None or state[a] != "active" or state[b] != "active":
            res.append((b, "abstain"))
            continue
        a0, a1 = span(box_a, d, axis)
        b0, b1 = span(box_b, d, axis)
        res.append((b, judge(max(b0 - a1, a0 - b1), allowed, tol)))
    return res


def center(page, contract, kind, members, state, tol):
    res, active = inactive(members, state)
    off = kind.get("offset")
    offset = 0.0 if off is None else convert(off["value"], off["unit"], page.unit, page.dpr)
    if offset is None:
        return res + [(e, "abstain") for e in active]
    axis, target = kind["axis"], kind["target"]
    own = kind.get("container", "parent") == "self"  # contract 0.3: the member's own box
    for e in active:
        el = page.els[e]
        if own:
            box = rect_of(el, "layout")
            d = el.get("direction", "ltr")
        else:
            box = page.container_box(e)
            d = page.container_dir(e)
        if box is None:
            res.append((e, "abstain"))
            continue
        if target in ("box", "ink"):
            r = rect_of(el, "layout" if target == "box" else "ink")
            if r is None:
                res.append((e, "abstain"))
                continue
            s0, s1 = span(r, d, axis)
            c0, c1 = span(box, d, axis)
            measured = (s0 + s1) / 2 - (c0 + c1) / 2
        else:
            lines = (el.get("text") or {}).get("lines") or []
            if axis != "block" or len(lines) != 1 or not isinstance(lines[0]["baseline"], (int, float)):
                res.append((e, "abstain"))
                continue
            measured = lines[0]["baseline"] - (box[1] + box[3]) / 2
        res.append((e, "pass" if within(measured, offset, tol) else "violation"))
    return res


def no_overflow(page, contract, kind, members, state, tol):
    res, active = inactive(members, state)
    for e in active:
        el = page.els[e]
        r = rect_of(el, kind["geometry"])
        box = page.container_box(e)
        if r is None or box is None:
            res.append((e, "abstain"))
            continue
        worst = max(box[0] - r[0], r[2] - box[2], box[1] - r[1], r[3] - box[3], 0)
        clip = el.get("clip")
        if clip:
            worst = max(worst, clip["x0"] - r[0], r[2] - clip["x1"], clip["y0"] - r[1], r[3] - clip["y1"])
        res.append((e, "pass" if within(worst, 0, tol) else "violation"))
    return res


def font_identity(page, contract, kind, members, state, tol):
    res, active = inactive(members, state)
    fams = {f.strip().strip("\"'").strip().lower() for f in kind.get("families", [])}
    shas = {s.strip().lower() for s in kind.get("sha256", [])}
    for e in active:
        runs = (page.els[e].get("text") or {}).get("runs") or []
        if not runs:
            res.append((e, "abstain"))
            continue
        bad = unknown = False
        for run in runs:
            face = page.fonts.get(run["font"])
            if face is None:
                unknown = True
                continue
            fam, sha = face["family"], face["sha256"]
            ok = True
            if fams:
                if isinstance(fam, str):
                    ok = fam.strip().strip("\"'").strip().lower() in fams
                else:
                    ok = None
            if shas and ok is not False:
                if isinstance(sha, str):
                    ok = ok if sha.lower() in shas else False
                else:
                    ok = None
            if ok is False:
                bad = True
            elif ok is None:
                unknown = True
        res.append((e, "violation" if bad else "abstain" if unknown else "pass"))
    return res
