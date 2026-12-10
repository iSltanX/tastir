"""Planting defects (PREREGISTRATION §5): deterministic, seeded, on the HTML and the contract together.

A *site* is a `pass` finding of the original page under its contract: an element (or a pair, for
`spacing`) the contract covers, that meets its rule. A *plant* breaks exactly that rule at that site
by one CSS rule appended to the page (`<style data-tastir-v0-plant>`, `!important`), so the page body
and every element's anchor stay as they were. The contract supplies what "breaking" means: the
rule's tolerance (the size of a geometric plant is a multiple of it), its allowed values (an
off-token size), its allowed families (a face outside them), its axis, target and container.

Ground truth is written before any mutant is measured: what was changed, where, by how much, and
what the measurement must show. `verify` then checks on the mutant's scene that the change happened
and nothing else moved (or, for operators that reflow, only what follows from it). An invalid plant
is recorded and replaced by the next site in the seeded order; it is never counted as a miss.

Operators (one per rule type; the CSS is physical, computed from the original scene, so that the
direction of the page is handled by the geometry and not by the mapping of logical properties):

| rule type      | operator        | CSS                                                       |
|----------------|-----------------|-----------------------------------------------------------|
| align-edge     | shift           | position: relative; left|top: Δ                            |
| center/parent  | shift           | position: relative; left|top: Δ                            |
| center/self    | padding-shift   | padding on the axis moved by Δ from one side to the other  |
| size-in-tokens | font-size       | font-size: s′ (off every allowed value)                    |
| spacing        | margin          | the later member's margin facing the earlier one, + Δ      |
| no-overflow    | push-out        | position: relative; moved past the nearest container edge by Δ |
| font-identity  | font-family     | font-family: a substitute face outside the allowed ones    |
"""

from __future__ import annotations

import html as htmlmod
import re
from dataclasses import dataclass
from pathlib import Path

from .common import (
    REPO_ROOT,
    SceneIndex,
    finding_key,
    h,
    h_unit,
    seeded_order,
    seeded_sign,
    sha256_file,
    status,
)

PLANTS_FORMAT = "tastir-v0.plants/0.1"
LEVELS = ("L1", "L2", "L3")
SIZE_FACTORS = {"L1": 0.06, "L2": 0.12, "L3": 0.25}
EPS_MOVE = 0.05  # px: "did not move" (layout is reported to 1/64 px; this absorbs float noise)
EPS_CHANGE = 0.1  # px: an intended change was realised

# Substitute faces for font-identity plants (OFL, in conformance/fonts): the first one whose family
# the rule does not allow is used. Frozen with the preregistration.
SUBSTITUTES = {
    "arabic": [
        ("Amiri", "conformance/fonts/Amiri-Regular.ttf"),
        ("Noto Sans Arabic", "conformance/fonts/NotoSansArabic.ttf"),
        ("IBM Plex Sans Arabic", "conformance/fonts/IBMPlexSansArabic-Regular.otf"),
    ],
    "latin": [
        ("Noto Serif", "conformance/fonts/NotoSerif-Regular.ttf"),
        ("Source Sans Pro", "conformance/fonts/SourceSansPro-Regular.ttf"),
        ("IBM Plex Sans", "conformance/fonts/IBMPlexSans-Regular.otf"),
    ],
}


def shift_magnitude(level: str, tol: float) -> float:
    """Size of a geometric plant: 2× the tolerance (L1, at the boundary), max(4×tol, 2 px) (L2),
    max(8×tol, 4 px) (L3)."""
    if level == "L1":
        return round(2.0 * tol, 4)
    if level == "L2":
        return round(max(4.0 * tol, 2.0), 4)
    if level == "L3":
        return round(max(8.0 * tol, 4.0), 4)
    raise ValueError(level)


def px(v) -> float | None:
    if isinstance(v, (int, float)):
        return float(v)
    if isinstance(v, str) and v.endswith("px"):
        try:
            return float(v[:-2])
        except ValueError:
            return None
    return None


def tolerance_px(rule: dict) -> float | None:
    t = rule.get("tolerance")
    if not t:
        return None
    if t.get("unit") in ("css-px", "px"):
        return float(t["value"])
    return None


@dataclass
class Context:
    """One original page with everything planting needs."""

    template: str
    html: Path
    scene: dict
    fragment: dict
    findings: dict
    contract: dict
    contract_path: str = ""

    def __post_init__(self):
        self.idx = SceneIndex(self.scene)
        self.frag = {e["id"]: e for e in self.fragment.get("elements", [])}
        self.rules = {r["id"]: r for r in self.contract.get("rules", [])}

    def computed(self, el: str, prop: str) -> str | None:
        return ((self.frag.get(el) or {}).get("computed") or {}).get(prop)

    def positionable(self, el: str) -> bool:
        return self.computed(el, "position") in ("static", "relative")


# ---------------------------------------------------------------------------------------------
# Sites


def sites(ctx: Context, rule_type: str) -> list[dict]:
    """Every pass finding of `rule_type` that an operator can break, with the script of its subject."""
    out = []
    for f in ctx.findings.get("findings", []):
        if f["rule_type"] != rule_type or status(f) != "pass":
            continue
        rule = ctx.rules.get(f["rule"])
        if rule is None:
            continue
        subject = f["elements"][0]
        if ctx.idx.get(subject) is None or subject not in ctx.frag:
            continue
        site = {
            "template": ctx.template,
            "rule": f["rule"],
            "rule_type": rule_type,
            "subject": subject,
            "other": f["elements"][1] if len(f["elements"]) > 1 else None,
            "script": ctx.idx.script(subject),
            "finding": {
                "key": [f["rule"], list(f["elements"])],
                "axis": f.get("axis"),
                "edge": f.get("edge"),
                "geometry": f.get("geometry"),
                "measured": f["outcome"].get("measured"),
                "expected": f["outcome"].get("expected"),
                "tolerance": f["outcome"].get("tolerance"),
            },
        }
        site["id"] = h(ctx.template, *site["finding"]["key"])[:12]
        if _eligible(ctx, site, rule):
            out.append(site)
    return out


def _eligible(ctx: Context, site: dict, rule: dict) -> bool:
    kind = rule["kind"]
    t = site["rule_type"]
    s = site["subject"]
    if t in ("align-edge", "center", "spacing", "no-overflow") and tolerance_px(rule) is None:
        return False
    if t == "align-edge":
        if kind["target"]["kind"] == "shared" and _measured_members(ctx, site["rule"]) < 3:
            # with two members, moving one makes two groups of one: the rule abstains
            # (insufficient-members) by design, so the plant could never be detected
            return False
        return ctx.positionable(s) and site["finding"]["axis"] in ("inline", "block")
    if t == "center":
        if kind.get("container") == "self":
            return bool(ctx.idx.get(s).get("text") or ctx.idx.children.get(s))
        return ctx.positionable(s)
    if t == "size-in-tokens":
        runs = ((ctx.idx.get(s).get("text") or {}).get("runs")) or []
        return kind.get("property") == "font-size" and bool(runs) and site["finding"]["measured"] is not None
    if t == "spacing":
        o = site["other"]
        return o is not None and ctx.idx.layout(o) is not None and ctx.idx.layout(s) is not None and o in ctx.frag
    if t == "no-overflow":
        return site["other"] is not None and ctx.idx.layout(site["other"]) is not None and ctx.positionable(s)
    if t == "font-identity":
        return bool((ctx.idx.get(s).get("text") or {}).get("runs"))
    return False


# ---------------------------------------------------------------------------------------------
# Building one plant


def build(ctx: Context, site: dict, level: str, seed: str, plant_id: str) -> dict | None:
    """The plant for `site` at `level`, or None when the operator cannot apply here (recorded by the
    caller as an ineligible site). Deterministic in (seed, site, level)."""
    rule = ctx.rules[site["rule"]]
    t = site["rule_type"]
    sign = seeded_sign(seed, plant_id, "sign")
    base = {
        "id": plant_id,
        "template": ctx.template,
        "rule": site["rule"],
        "rule_type": t,
        "subject": site["subject"],
        "other": site["other"],
        "script": site["script"],
        "site": site["finding"],
        "site_id": site["id"],
        "level": level,
    }
    sel = site["subject"]
    if t in ("align-edge", "center", "no-overflow", "spacing"):
        tol = tolerance_px(rule)
        mag = shift_magnitude(level, tol)
    if t == "align-edge" or (t == "center" and rule["kind"].get("container") != "self"):
        axis = site["finding"]["axis"] or rule["kind"].get("axis")
        delta = sign * mag
        if t == "align-edge" and not _breaks(site, mag, tolerance_px(rule)):
            return None
        decl = _shift_decl(axis, delta)
        return {
            **base,
            "operator": "shift",
            "axis": axis,
            "magnitude_px": mag,
            "delta_px": delta,
            "css": _css(sel, decl),
            "expect": {"kind": "displacement", "axis": axis, "delta_px": delta},
        }
    if t == "center":  # container: self
        axis = rule["kind"]["axis"]
        a, b = ("padding-top", "padding-bottom") if axis == "block" else ("padding-left", "padding-right")
        pa, pb = px(ctx.computed(sel, a)), px(ctx.computed(sel, b))
        if pa is None or pb is None:
            return None
        for s in (sign, -sign):
            delta = s * mag
            if pa + delta >= 0 and pb - delta >= 0:
                decl = [f"{a}: {_num(pa + delta)}px", f"{b}: {_num(pb - delta)}px"]
                return {
                    **base,
                    "operator": "padding-shift",
                    "method": "transfer",
                    "axis": axis,
                    "magnitude_px": mag,
                    "delta_px": delta,
                    "css": _css(sel, decl),
                    "expect": {"kind": "content-shift", "axis": axis, "delta_px": delta},
                }
        if ctx.computed(sel, "box-sizing") == "border-box":
            # No padding to move (a fixed-size button whose label the browser centres): add 2Δ on
            # one side; a border-box keeps its size and the centred content moves by Δ. If the
            # content is not centred the measured shift differs and the plant is invalid.
            delta = sign * mag
            decl = [f"{a}: {_num(pa + 2 * delta)}px"] if delta > 0 else [f"{b}: {_num(pb - 2 * delta)}px"]
            return {
                **base,
                "operator": "padding-shift",
                "method": "centred-grow",
                "axis": axis,
                "magnitude_px": mag,
                "delta_px": delta,
                "css": _css(sel, decl),
                "expect": {"kind": "content-shift", "axis": axis, "delta_px": delta},
            }
        return None
    if t == "size-in-tokens":
        measured = float(site["finding"]["measured"]["value"])
        allowed = _allowed_values(site["finding"]["expected"])
        tol = (site["finding"].get("tolerance") or {}).get("value", 0.01)
        new = _off_token_size(measured, allowed, tol, SIZE_FACTORS[level], sign)
        if new is None:
            return None
        return {
            **base,
            "operator": "font-size",
            "magnitude_px": abs(new - measured),
            "delta_px": new - measured,
            "new_value": f"{_num(new)}px",
            "css": _css(sel, [f"font-size: {_num(new)}px"]),
            "expect": {"kind": "font-size", "from_px": measured, "to_px": new},
        }
    if t == "spacing":
        return _spacing(ctx, site, base, mag, sign)
    if t == "no-overflow":
        return _push_out(ctx, site, base, mag, seed, plant_id)
    if t == "font-identity":
        allowed = {_norm_family(x) for x in rule["kind"].get("families", [])}
        allowed_sha = {x.lower() for x in rule["kind"].get("sha256", [])}
        for fam, path in SUBSTITUTES[site["script"]]:
            if _norm_family(fam) not in allowed and sha256_file(REPO_ROOT / path) not in allowed_sha:
                alias = "tastir-v0-substitute"
                url = (REPO_ROOT / path).resolve().as_uri()
                face = f'@font-face {{ font-family: "{alias}"; src: url("{url}"); }}'
                return {
                    **base,
                    "level": "single",
                    "operator": "font-family",
                    "new_value": fam,
                    "css": face + "\n" + _css(sel, [f'font-family: "{alias}"']),
                    "substitute": {"family": fam, "file": path, "sha256": sha256_file(REPO_ROOT / path)},
                    "expect": {"kind": "font-family", "family": fam},
                }
        return None
    return None


def _num(v: float) -> str:
    s = f"{v:.4f}".rstrip("0").rstrip(".")
    return s if s not in ("-0", "") else "0"


def _css(selector: str, decls: list[str]) -> str:
    body = "; ".join(d + " !important" for d in decls)
    return f"{selector} {{ {body}; }}"


def _shift_decl(axis: str, delta: float) -> list[str]:
    if axis == "inline":
        return ["position: relative", f"left: {_num(delta)}px", "right: auto"]
    return ["position: relative", f"top: {_num(delta)}px", "bottom: auto"]


def _allowed_values(expected: dict | None) -> list[float]:
    if not expected:
        return []
    if expected.get("kind") == "one-of":
        return [float(v) for v in expected.get("values", [])]
    if "value" in expected:
        return [float(expected["value"])]
    return []


def _off_token_size(s: float, allowed: list[float], tol: float, factor: float, sign: int) -> float | None:
    """An integer px size about s·(1 ± factor), off every allowed value by more than 0.5 px."""
    for sg in (sign, -sign):
        cand = round(s * (1.0 + sg * factor))
        for _ in range(12):
            if cand > 4 and cand != round(s) and all(abs(cand - a) > max(0.5, tol) for a in allowed):
                return float(cand)
            cand += sg
    return None


def _measured_members(ctx: Context, rule_id: str) -> int:
    return len({f["elements"][0] for f in ctx.findings.get("findings", [])
                if f["rule"] == rule_id and status(f) in ("pass", "violation")})


def _off_allowed(value: float, site: dict, tol: float) -> bool:
    """The plant breaks the rule by construction: `value` is farther than the tolerance from every
    allowed value of the site's finding (PREREGISTRATION §5.2)."""
    allowed = _allowed_values(site["finding"]["expected"])
    return all(abs(value - a) > tol for a in allowed)


def _breaks(site: dict, mag: float, tol: float) -> bool:
    """An align-edge move breaks its rule whichever way the physical move maps to the logical
    coordinate (left is inline-start in LTR and inline-end in RTL): both measured ± mag must be off
    every allowed line."""
    m = (site["finding"].get("measured") or {}).get("value")
    if m is None:
        return False
    return _off_allowed(float(m) + mag, site, tol) and _off_allowed(float(m) - mag, site, tol)


def _norm_family(f: str) -> str:
    return f.strip().strip("\"'").lower()


def _spacing(ctx: Context, site: dict, base: dict, mag: float, sign: int) -> dict | None:
    later, earlier = site["subject"], site["other"]
    axis = site["finding"]["axis"]
    rl, re_ = ctx.idx.layout(later), ctx.idx.layout(earlier)
    if axis == "block":
        side = "top" if rl["y0"] >= re_["y1"] - 0.5 else "bottom"
    else:
        side = "left" if rl["x0"] >= re_["x1"] - 0.5 else "right"
    prop = f"margin-{side}"
    m_later = px(ctx.computed(later, prop))
    if m_later is None:
        return None
    parent = (ctx.frag.get(later) or {}).get("parent")
    pdisp = ctx.computed(parent, "display") if parent else None
    flow = not (pdisp and ("flex" in pdisp or "grid" in pdisp))
    if axis == "block" and flow:
        # margins of block siblings collapse: the gap is max(previous bottom, own top); only an
        # increase is realisable from the later member alone.
        opposite = {"top": "margin-bottom", "bottom": "margin-top"}[side]
        m_earlier = px(ctx.computed(earlier, opposite)) or 0.0
        delta = mag
        gap = float(site["finding"]["measured"]["value"])
        if not _off_allowed(gap + delta, site, tolerance_px(ctx.rules[site["rule"]])):
            return None
        new = max(m_later, m_earlier) + delta
    else:
        gap = float(site["finding"]["measured"]["value"])
        delta = None
        for s_ in (sign, -sign):
            if gap + s_ * mag >= 1.0 and _off_allowed(gap + s_ * mag, site, tolerance_px(ctx.rules[site["rule"]])):
                delta = s_ * mag
                break
        if delta is None:
            return None
        new = m_later + delta
    return {
        **base,
        "operator": "margin",
        "axis": axis,
        "side": side,
        "magnitude_px": mag,
        "delta_px": delta,
        "css": _css(later, [f"{prop}: {_num(new)}px"]),
        "expect": {"kind": "gap-change", "axis": axis, "side": side, "delta_px": delta},
    }


def _geometry_rect(idx: SceneIndex, el: str, geometry: str | None) -> dict | None:
    e = idx.get(el) or {}
    g = (e.get("geometry") or {}).get(geometry or "layout") or {}
    r = g.get("rect")
    if isinstance(r, dict) and "x0" in r:
        return r
    return idx.layout(el)


def _push_out(ctx: Context, site: dict, base: dict, mag: float, seed: str, plant_id: str) -> dict | None:
    s, c = site["subject"], site["other"]
    sr = _geometry_rect(ctx.idx, s, site["finding"]["geometry"])
    cr = ctx.idx.layout(c)
    if sr is None or cr is None:
        return None
    dist = {
        "left": sr["x0"] - cr["x0"],
        "right": cr["x1"] - sr["x1"],
        "top": sr["y0"] - cr["y0"],
        "bottom": cr["y1"] - sr["y1"],
    }
    if min(dist.values()) < -0.5:
        return None
    side = min(dist, key=lambda k: (round(dist[k], 3), h(seed, plant_id, k)))
    d = max(dist[side], 0.0) + mag
    if side == "left":
        axis, delta = "inline", -d
    elif side == "right":
        axis, delta = "inline", d
    elif side == "top":
        axis, delta = "block", -d
    else:
        axis, delta = "block", d
    return {
        **base,
        "operator": "push-out",
        "axis": axis,
        "side": side,
        "magnitude_px": mag,
        "delta_px": delta,
        "css": _css(s, _shift_decl(axis, delta)),
        "expect": {"kind": "overflow", "axis": axis, "side": side, "delta_px": delta, "beyond_px": mag},
    }


# ---------------------------------------------------------------------------------------------
# The mutant page


_HEAD = re.compile(r"<head\b[^>]*>", re.I)
_HTML = re.compile(r"<html\b[^>]*>", re.I)
_BASE = re.compile(r"<base\b[^>]*\bhref\s*=\s*([\"'])(.*?)\1[^>]*>", re.I | re.S)
_HEAD_END = re.compile(r"</head\s*>", re.I)
_CHARSET = re.compile(r"<meta\b[^>]*charset[^>]*>", re.I)


def mutant_html(original_html: str, original_path: Path, plant_css: str, plant_id: str) -> str:
    """The original page with a <base> pointing at its own folder (so relative URLs still resolve
    from wherever the mutant is written) and the plant's style block at the end of <head>. The
    <body> is untouched, so every element keeps its anchor."""
    folder = original_path.resolve().parent.as_uri() + "/"
    text = original_html
    m = _BASE.search(text)
    if m:
        from urllib.parse import urljoin

        absolute = urljoin(original_path.resolve().as_uri(), htmlmod.unescape(m.group(2)))
        text = text[: m.start(2)] + htmlmod.escape(absolute, quote=True) + text[m.end(2) :]
        base_tag = ""
    else:
        base_tag = f'<base href="{htmlmod.escape(folder, quote=True)}">'
    style = f'<style data-tastir-v0-plant="{plant_id}">\n{plant_css}\n</style>'
    hm = _HEAD.search(text)
    if hm:
        # after a <meta charset> in the head, if any, so that it stays within the first 1024 bytes
        he0 = _HEAD_END.search(text, hm.end())
        cm = _CHARSET.search(text, hm.end(), he0.start() if he0 else len(text))
        at = cm.end() if cm else hm.end()
        text = text[:at] + base_tag + text[at:]
        he = _HEAD_END.search(text, at)
        if he:
            return text[: he.start()] + style + text[he.start() :]
        at += len(base_tag)
        return text[:at] + style + text[at:]
    mm = _HTML.search(text)
    if mm:
        return text[: mm.end()] + "<head>" + base_tag + style + "</head>" + text[mm.end() :]
    return "<head>" + base_tag + style + "</head>" + text


# ---------------------------------------------------------------------------------------------
# Verification on the mutant's scene


def _disp(a: dict, b: dict) -> float:
    return max(abs(a[k] - b[k]) for k in ("x0", "y0", "x1", "y1"))


def verify(plant: dict, before: SceneIndex, after: SceneIndex) -> dict:
    """Did the mutant realise the plant, and what else changed? Returns
    {"valid": bool, "reason": str|None, "observed": ..., "moved_elsewhere": int}."""
    s = plant["subject"]
    b, a = before.layout(s), after.layout(s)
    if b is None or a is None:
        return {"valid": False, "reason": "subject-missing", "observed": None, "moved_elsewhere": None}
    keep = {s} | before.descendants(s)
    moved = []
    for el in before.by_id:
        if el in keep:
            continue
        rb, ra = before.layout(el), after.layout(el)
        if rb is None or ra is None:
            continue
        if _disp(rb, ra) > EPS_MOVE:
            moved.append(el)
    kind = plant["expect"]["kind"]
    out = {"moved_elsewhere": len(moved)}
    if kind in ("displacement", "overflow"):
        axis, delta = plant["expect"]["axis"], plant["expect"]["delta_px"]
        obs = (a["x0"] - b["x0"]) if axis == "inline" else (a["y0"] - b["y0"])
        cross = (a["y0"] - b["y0"]) if axis == "inline" else (a["x0"] - b["x0"])
        ok = abs(obs - delta) <= EPS_CHANGE and abs(cross) <= EPS_MOVE and not moved
        return {**out, "valid": ok, "observed": {"delta_px": obs, "cross_px": cross},
                "reason": None if ok else ("others-moved" if moved else "not-realised")}
    if kind == "content-shift":
        axis, delta = plant["expect"]["axis"], plant["expect"]["delta_px"]
        lb, la = _first_line(before, s), _first_line(after, s)
        if lb is None or la is None:
            return {**out, "valid": False, "reason": "no-content-line", "observed": None}
        obs = (la["y0"] - lb["y0"]) if axis == "block" else (la["x0"] - lb["x0"])
        box = _disp(b, a)
        ok = abs(obs - delta) <= EPS_CHANGE and box <= EPS_MOVE and not moved
        return {**out, "valid": ok, "observed": {"delta_px": obs, "box_moved_px": box},
                "reason": None if ok else ("others-moved" if moved else "not-realised")}
    if kind == "font-size":
        sizes = [r.get("font_size") for r in ((after.get(s).get("text") or {}).get("runs") or [])]
        sizes = [x for x in sizes if isinstance(x, (int, float))]
        ok = bool(sizes) and all(abs(x - plant["expect"]["to_px"]) <= 0.02 for x in sizes)
        return {**out, "valid": ok, "observed": {"font_sizes": sizes}, "reason": None if ok else "not-realised"}
    if kind == "font-family":
        fams = _run_families(after, s)
        ok = _norm_family(plant["expect"]["family"]) in {_norm_family(f) for f in fams}
        return {**out, "valid": ok, "observed": {"families": sorted(fams)}, "reason": None if ok else "not-realised"}
    if kind == "gap-change":
        o = plant["other"]
        gb, ga = _gap(before, s, o, plant["expect"]), _gap(after, s, o, plant["expect"])
        if gb is None or ga is None:
            return {**out, "valid": False, "reason": "pair-missing", "observed": None}
        obs = ga - gb
        ok = abs(obs - plant["expect"]["delta_px"]) <= EPS_CHANGE
        return {**out, "valid": ok, "observed": {"gap_change_px": obs}, "reason": None if ok else "not-realised"}
    return {**out, "valid": False, "reason": f"unknown-expectation:{kind}", "observed": None}


def _first_line(idx: SceneIndex, el: str) -> dict | None:
    e = idx.get(el) or {}
    lines = (e.get("text") or {}).get("lines") or []
    if lines and isinstance(lines[0].get("layout"), dict):
        return lines[0]["layout"]
    for c in idx.children.get(el, []):
        r = _first_line(idx, c) or idx.layout(c)
        if r:
            return r
    return None


def _run_families(idx: SceneIndex, el: str) -> set[str]:
    fonts = {f["id"]: f for f in idx.scene.get("fonts", [])}
    out = set()
    for r in ((idx.get(el).get("text") or {}).get("runs")) or []:
        f = fonts.get(r.get("font"))
        if f and isinstance(f.get("family"), str):
            out.add(f["family"])
    return out


def _gap(idx: SceneIndex, later: str, earlier: str, expect: dict) -> float | None:
    a, b = idx.layout(later), idx.layout(earlier)
    if a is None or b is None:
        return None
    side = expect["side"]
    if side == "top":
        return a["y0"] - b["y1"]
    if side == "bottom":
        return b["y0"] - a["y1"]
    if side == "left":
        return a["x0"] - b["x1"]
    return b["x0"] - a["x1"]


# ---------------------------------------------------------------------------------------------
# Detection on the mutant's findings


def detection(plant: dict, mutant_findings: dict) -> dict:
    """The outcome of the planted site's finding on the mutant: detected (violation), missed
    (pass), abstain (with reason), or absent. Also whether any violation of the same rule type
    names the subject (secondary)."""
    key = tuple([plant["site"]["key"][0], tuple(plant["site"]["key"][1])])
    same = [f for f in mutant_findings.get("findings", []) if finding_key(f) == key]
    any_type = any(
        status(f) == "violation" and f["rule_type"] == plant["rule_type"] and plant["subject"] in f["elements"]
        for f in mutant_findings.get("findings", [])
    )
    if not same:
        return {"outcome": "absent", "reason": None, "any_rule_of_type": any_type}
    f = same[0]
    st = status(f)
    out = {
        "outcome": {"violation": "detected", "pass": "missed", "abstain": "abstain"}[st],
        "reason": f["outcome"].get("reason") if st == "abstain" else None,
        "any_rule_of_type": any_type,
    }
    if st in ("violation", "pass"):
        out["measured"] = f["outcome"].get("measured", {}).get("value")
        if st == "violation":
            out["delta"] = f["outcome"].get("delta", {}).get("value")
    return out


def manipulation_check(seed: str, plant_id: str, rate: float) -> bool:
    """Whether a plant goes to the raters as a manipulation check (PREREGISTRATION §6.3)."""
    return h_unit(seed, "manipulation-check", plant_id) < rate


def ordered_sites(ctx: Context, rule_type: str, seed: str) -> list[dict]:
    return seeded_order(sites(ctx, rule_type), f"{seed}:{ctx.template}:{rule_type}", key=lambda s: s["id"])
