"""`check` (status only) for two rule types: align-edge (grid column starts) and size-in-tokens.

Status is `violation`, `pass` or `abstain`. Other rule types are omitted. Anything this oracle does
not implement raises `Unsupported`, which the protocol reports as `unsupported` for the case.

Units: the oracle compares numbers as given and assumes scene, grid, scale and tolerance share the
root frame's unit (css-px in every case of the suite).
"""
import math


class Unsupported(Exception):
    pass


SUPPORTED_TYPES = ("align-edge", "size-in-tokens")


def check(inp):
    scene, contract = inp["scene"], inp["contract"]
    elements = {e["id"]: e for e in scene["elements"]}
    root = next(f for f in scene["frames"] if f["id"] == scene["root_frame"])
    # The container's direction is the root frame's: it decides inline-start for top-level elements.
    direction = root.get("direction")
    if direction not in ("ltr", "rtl"):
        raise Unsupported(f"root frame direction {direction!r}")
    roles = {r["id"]: r for r in contract.get("roles", [])}
    findings = []
    for rule in contract.get("rules", []):
        kind = rule["kind"]
        if kind["type"] not in SUPPORTED_TYPES:
            continue
        measure = _align_edge(rule, contract, root, direction) if kind["type"] == "align-edge" else _size_in_tokens(rule, contract)
        excepted = _excepted(contract, rule["id"])
        seen = set()
        for role_id in rule["applies_to"]:
            for element_id in _members(roles[role_id]):
                if element_id in seen:
                    continue
                seen.add(element_id)
                if element_id in excepted:
                    status = "abstain"
                else:
                    status = measure(elements.get(element_id))
                findings.append({"rule": rule["id"], "element": element_id, "status": status})
    return {"findings": findings}


def _members(role):
    if role["select"].get("css"):
        raise Unsupported(f"role {role['id']!r} selects by CSS selector")
    return role["select"].get("elements", [])


def _excepted(contract, rule_id):
    ids = set()
    for ex in contract.get("exceptions", []):
        if ex["rule"] == rule_id:
            if ex["select"].get("css"):
                raise Unsupported("exception selects by CSS selector")
            ids.update(ex["select"].get("elements", []))
    return ids


def _tolerance(rule):
    tol = rule.get("tolerance")
    if tol is None:
        raise Unsupported(f"rule {rule['id']!r} has no tolerance")
    return tol["value"]


def _status(measured, allowed, tolerance):
    return "violation" if min(abs(measured - a) for a in allowed) > tolerance else "pass"


def _align_edge(rule, contract, root, direction):
    kind = rule["kind"]
    target = kind["target"]
    if not (target["kind"] == "grid" and target["lines"] == "column-start"
            and kind["geometry"] == "layout" and kind["edge"] == "inline-start"):
        raise Unsupported("align-edge: only inline-start layout edges against grid column-start lines")
    grid = next(g for g in contract["system"]["grids"] if g["id"] == target["grid"])
    pitch = grid["column_width"] + grid["gutter"]
    allowed = [grid["margin_inline_start"] + k * pitch for k in range(grid["columns"])]
    tolerance = _tolerance(rule)
    extent = root.get("extent")

    def measure(element):
        if element is None or extent is None or element["frame"] != root["id"]:
            return "abstain"
        layout = element.get("geometry", {}).get("layout")
        if not isinstance(layout, dict) or "rect" not in layout:
            return "abstain"
        rect = layout["rect"]
        # The container's direction decides which physical side is inline-start, never the element's own.
        measured = rect["x0"] - extent["x0"] if direction == "ltr" else extent["x1"] - rect["x1"]
        return _status(measured, allowed, tolerance)

    return measure


def _scale_values(scale):
    d = scale["definition"]
    if scale["unit"] != "css-px":
        raise Unsupported(f"scale {scale['id']!r} in unit {scale['unit']!r}")
    if d["method"] == "modular":
        values = [d["base"] * d["ratio"] ** k for k in range(d["min_step"], d["max_step"] + 1)]
    else:
        values = list(d["values"])
    rounding = scale.get("rounding")
    if rounding:
        step = rounding["step"]
        fn = {"nearest": lambda q: math.floor(q + 0.5), "floor": math.floor, "ceil": math.ceil}[rounding["mode"]]
        values = [fn(v / step) * step for v in values]
    return values


def _size_in_tokens(rule, contract):
    kind = rule["kind"]
    if kind["property"] != "font-size":
        raise Unsupported("size-in-tokens: only font-size")
    allowed = []
    for path in kind["allowed"].get("tokens", []):
        token = contract["tokens"][path]
        value = token["$value"]
        if token["$type"] != "dimension" or value["unit"] != "px":
            raise Unsupported(f"token {path!r} is not a px dimension")
        allowed.append(value["value"])
    scales = {s["id"]: s for s in contract.get("system", {}).get("scales", [])}
    for scale_id in kind["allowed"].get("scales", []):
        allowed.extend(_scale_values(scales[scale_id]))
    tolerance = _tolerance(rule)

    def measure(element):
        if element is None:
            return "abstain"
        runs = (element.get("text") or {}).get("runs") or []
        size = runs[0].get("font_size") if runs else None
        if not isinstance(size, (int, float)) or isinstance(size, bool):
            return "abstain"
        return _status(size, allowed, tolerance)

    return measure
