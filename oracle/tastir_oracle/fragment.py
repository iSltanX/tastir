"""fragment-scene: a probe fragment (tastir.probe-fragment/0.1) converted into a scene, projected.

Written from the definition of the conversion (crates/tastir-core/src/fragment.rs, its module
documentation, and probe/README.md), never from or with the Rust code. HarfBuzz shapes, fontTools
draws the outlines, as in the other text kinds of the oracle.

The conversion, as the oracle reads it:
- A face of the fragment takes the bytes of the case's font when the probe found a single-face file
  for it (a web font or a system font that is not inside a collection) and recorded the SHA-256 of
  that file, and that SHA-256 is the font's. Every other face is unavailable
  (`font-file-unavailable`). A variable face is drawn at its `variations`, plus `wght` = its
  computed weight (clamped to the axis) when the page did not set `wght`; a location the font
  cannot take leaves the face unavailable as `not-computed`.
- A piece is shaped with the text of its node around it as context, extended over the neighbouring
  nodes the probe says it joins (`joins_previous`: only comments between them, so the browser shapes
  across). `content` merges the element's direct text nodes, and what lies between two of them on
  the page (a `<br>`, an element) is not in it: never shape across that. A line outside its node is
  not set (`unsupported-by-adapter`).
- For each line of each text node: the line's rendered clusters (those with a rectangle) on that
  line and inside its range, grouped into pieces where the face drawing them changes (by the node's
  `segments`, or its one `font`) or the code points stop being contiguous. Each piece is set from
  its leftmost cluster's left edge on the line's baseline, in the element's font size and language.
- The ink and the control box of the element are the unions of its runs'. The first reason a line
  or a piece could not be set (no line box or lines: `unsupported-by-adapter`; no baseline: the
  probe's reason, or `unsupported-by-adapter`; a font size not in px, a cluster drawn by no single
  face, a face the fragment does not list: `not-computed`; an unavailable face: its reason) makes
  both unknown for the whole element.

What the oracle does not do: it does not resolve bidi or itemise scripts. Each piece is shaped as
one run whose script is that of its letters (Arabic letters: `Arab`, right to left; Latin:
`Latn`, left to right); a piece with letters of both, or with none, is refused (`Unsupported`).
The suite's cases are single-script pieces, where that equals the core's itemised shaping.

Output (the projection of tastir_conformance::fragment_scene_output):
  {"faces": [[id, loaded]], "elements": [[id, ink, control, runs]]}
with every box [x0, y0, x1, y1] in CSS px (y down), {"unknown": reason} or None, and each run
[start, end, script, direction, face, line, origin_x, origin_y, ink, glyph ids].
"""
import hashlib
from pathlib import Path

import uharfbuzz as hb

from .check import Unsupported
from .text import _union, load_font

FRAGMENT_FORMAT = "tastir.probe-fragment/0.1"
REASONS = {"not-computed", "font-file-unavailable", "glyph-outline-missing", "unsupported-by-adapter",
           "not-applicable", "adapter-perturbed"}


def _uint(v):
    return v if isinstance(v, int) and not isinstance(v, bool) and v >= 0 else None


def _number(v):
    return v if isinstance(v, (int, float)) and not isinstance(v, bool) else None


def _rect(v):
    """[x0, y0, x1, y1] of a fragment rectangle; None when null, unknown or incomplete."""
    if not isinstance(v, dict) or "unknown" in v:
        return None
    r = [_number(v.get(k)) for k in ("x0", "y0", "x1", "y1")]
    return None if None in r else [float(x) for x in r]


def _px(v):
    if not isinstance(v, str) or not v.endswith("px"):
        return None
    try:
        return float(v[:-2].strip())
    except ValueError:
        return None


def _script(text):
    """`Arab` or `Latn` for a run of one script's letters; anything else is not the oracle's."""
    scripts = set()
    for ch in text:
        cp = ord(ch)
        if 0x0600 <= cp <= 0x06FF or 0x0750 <= cp <= 0x077F or 0x08A0 <= cp <= 0x08FF \
                or 0xFB50 <= cp <= 0xFDFF or 0xFE70 <= cp <= 0xFEFF:
            if ch.isalpha() or 0x064B <= cp <= 0x065F or cp == 0x0670:
                scripts.add("Arab")
        elif ch.isascii() and ch.isalpha() or 0x00C0 <= cp <= 0x024F:
            scripts.add("Latn")
    if len(scripts) != 1:
        raise Unsupported(f"a piece of {sorted(scripts) or 'no'} script letters: the oracle shapes one script per piece")
    return scripts.pop()


class Face:
    def __init__(self, font):
        self.font = font


def _faces(fragment, font_path):
    """Face id -> Face (loaded) or the reason it is unavailable; and the faces in order."""
    given = None
    if font_path is not None:
        given = hashlib.sha256(Path(font_path).read_bytes()).hexdigest()
    faces, order = {}, []
    for face in fragment.get("fonts") or []:
        fid = face["id"]
        order.append(fid)
        file = face.get("file") or {}
        sha = face.get("sha256")
        if file.get("kind") not in ("web", "system") or file.get("collection") is True \
                or not isinstance(sha, str) or sha != given:
            faces[fid] = "font-file-unavailable"
            continue
        location = {k: v for k, v in (face.get("variations") or {}).items() if _number(v) is not None}
        base = load_font(font_path)
        axes = {a.axisTag: a for a in base.tt["fvar"].axes} if "fvar" in base.tt else {}
        weight = _number(face.get("weight"))
        if weight is not None and "wght" not in location and "wght" in axes:
            location["wght"] = min(max(weight, axes["wght"].minValue), axes["wght"].maxValue)
        try:
            faces[fid] = Face(load_font(font_path, location or None))
        except Exception:  # noqa: BLE001 - any location the font cannot take, as the core says not-computed
            faces[fid] = "not-computed"
    return faces, order


def _pieces(node, local, line_range):
    segments = node.get("segments")
    if isinstance(segments, list) and segments:
        segs = []
        for s in segments:
            r = s.get("range") or {}
            a, b = _uint(r.get("start")), _uint(r.get("end"))
            if a is None or b is None:
                continue
            segs.append((a, b, s.get("font") if isinstance(s.get("font"), str) else None))
    else:
        f = node.get("font")
        segs = [(line_range[0], line_range[1], f if isinstance(f, str) else None)]

    def face_at(cp):
        for a, b, f in segs:
            if a <= cp < b:
                return f
        return None

    out = []  # [start, end, face, left]
    for c in node.get("clusters") or []:
        if _uint(c.get("line")) != local:
            continue
        rect = _rect(c.get("rect"))
        if rect is None:
            continue
        r = c.get("range") or {}
        a, b = _uint(r.get("start")), _uint(r.get("end"))
        if a is None or b is None or a < line_range[0] or b > line_range[1]:
            continue
        face = face_at(a)
        if out and out[-1][2] == face and out[-1][1] == a:
            out[-1][1] = b
            out[-1][3] = min(out[-1][3], rect[0])
        else:
            out.append([a, b, face, rect[0]])
    return out


def _run(font, content, context, start, end, language, size, origin):
    """One piece shaped as one run, within the text it is shaped in (`context`: its code point
    range), placed with its pen at `origin` (CSS px, y down)."""
    script = _script(content[start:end])
    buf = hb.Buffer()
    ns, ne = context
    buf.add_codepoints([ord(ch) for ch in content[ns:ne]], start - ns, end - start)
    buf.direction = "rtl" if script == "Arab" else "ltr"
    buf.script = script
    if language:
        buf.language = language
    buf.guess_segment_properties()
    hb.shape(font.hb, buf)
    pen, tight, control, glyphs = 0, None, None, []
    for info, pos in zip(buf.glyph_infos, buf.glyph_positions):
        t, c = font.glyph_bounds(info.codepoint, pen + pos.x_offset, pos.y_offset)
        tight, control = _union(tight, t), _union(control, c)
        glyphs.append(info.codepoint)
        pen += pos.x_advance
    s = size / font.units_per_em
    ox, oy = origin

    def px_box(b):
        return None if b is None else [ox + b[0] * s, oy - b[3] * s, ox + b[2] * s, oy - b[1] * s]
    # A run without ink (white space only) has none to report: `not-applicable`.
    run_ink = px_box(tight) if tight is not None else {"unknown": "not-applicable"}
    return {
        "row": [start, end, script, "rtl" if script == "Arab" else "ltr", None, None, ox, oy, run_ink, glyphs],
        "ink": px_box(tight), "control": px_box(control),
    }


def _element(e, faces):
    text = e["text"]
    content = text["content"]
    size = _px((e.get("computed") or {}).get("font-size"))
    language = e.get("language") if isinstance(e.get("language"), str) else None
    unknown, ink, control, runs, lines = None, None, None, [], 0

    def fail(reason):
        nonlocal unknown
        if unknown is None:
            unknown = reason

    nodes = text.get("nodes") or []
    ranges = []
    for node in nodes:
        r = node.get("range") or {}
        ns, ne = _uint(r.get("start")), _uint(r.get("end"))
        if ns is None or ne is None or ns > ne or ne > len(content):
            ns, ne = 0, len(content)
        ranges.append((ns, ne))
    # Contexts: runs of nodes, each joining the one before it (and adjacent to it in `content`).
    contexts, k = [], 0
    while k < len(nodes):
        end = k + 1
        while end < len(nodes) and nodes[end].get("joins_previous") is True and ranges[end - 1][1] == ranges[end][0]:
            end += 1
        contexts += [(ranges[k][0], ranges[end - 1][1])] * (end - k)
        k = end
    for node, (ns, ne), context in zip(nodes, ranges, contexts):
        node_lines = node.get("lines")
        if not isinstance(node_lines, list):
            fail("unsupported-by-adapter")
            continue
        for local, line in enumerate(node_lines):
            r = line.get("range") or {}
            a, b = _uint(r.get("start")), _uint(r.get("end"))
            if a is None or b is None:
                continue
            if _rect(line.get("box")) is None:
                fail("unsupported-by-adapter")
                continue
            index, lines = lines, lines + 1
            baseline = _number(line.get("baseline"))
            if baseline is None:
                said = line.get("baseline")
                said = said.get("unknown") if isinstance(said, dict) else None
                fail(said if said in REASONS else "unsupported-by-adapter")
                continue
            if size is None:
                fail("not-computed")
                continue
            if a < ns or b > ne:
                fail("unsupported-by-adapter")
                continue
            for start, end, face, left in _pieces(node, local, (a, b)):
                loaded = faces.get(face) if face is not None else None
                if face is None or loaded is None:
                    fail("not-computed")
                    continue
                if isinstance(loaded, str):
                    fail(loaded)
                    continue
                run = _run(loaded.font, content, context, start, end, language, size, (left, float(baseline)))
                run["row"][4], run["row"][5] = face, index
                runs.append(run["row"])
                ink, control = _union(ink, run["ink"]), _union(control, run["control"])

    def box(b):
        if unknown is not None:
            return {"unknown": unknown}
        return None if b is None else list(b)
    return [e["id"], box(ink), box(control), runs]


def fragment_scene(inp):
    fragment = inp["fragment"]
    if fragment.get("format") != FRAGMENT_FORMAT:
        raise ValueError(f"not a {FRAGMENT_FORMAT} document")
    faces, order = _faces(fragment, inp.get("font"))
    return {
        "faces": [[fid, not isinstance(faces[fid], str)] for fid in order],
        "elements": [_element(e, faces) for e in fragment.get("elements") or []
                     if isinstance(e.get("text"), dict)],
    }
