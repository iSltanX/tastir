"""fragment-scene: a probe fragment (tastir.probe-fragment/0.1) converted into a scene, projected.

Written from the definition of the conversion (crates/tastir-core/src/fragment.rs, its module
documentation, and probe/README.md), never from or with the Rust code. HarfBuzz shapes, fontTools
draws the outlines, as in the other text kinds of the oracle.

The conversion, as the oracle reads it:
- A face of the fragment takes the bytes of the case's font when the probe found a single-face file
  for it (a web font or a system font that is not inside a collection) and recorded the SHA-256 of
  that file, and that SHA-256 is the font's. Every other face is unavailable
  (`font-file-unavailable`). A variable face is drawn at its `variations`, plus `wght` = its
  computed weight (held to the weights its @font-face rule declares, then to the axis) when the page
  did not set `wght`; a location the font cannot take leaves the face unavailable as `not-computed`.
- White space (space, tab, line feed, form feed, carriage return) that `white-space` collapses is a
  space to the shaper.
- A piece is shaped with the text of its node around it as context, extended over the neighbouring
  nodes the probe says it joins (`joins_previous`: only comments between them, so the browser shapes
  across). `content` merges the element's direct text nodes, and what lies between two of them on
  the page (a `<br>`, an element) is not in it: never shape across that. A line outside its node is
  not set (`unsupported-by-adapter`).
- For each line of each text node: the line's rendered clusters (those with a rectangle, white space
  only when the rectangle has a width) on that line and inside its range, grouped into pieces where
  the face drawing them changes (by the node's `segments`, or its one `font`) or the code points stop
  being contiguous, white space at the ends of a piece left out. Each piece is set from its leftmost
  cluster's left edge on the line's baseline, in the element's font size (times its `zoom`) and
  language. A line of white space alone sets nothing and needs no baseline.
- A piece is believed only where the browser put it: each cluster that starts where a glyph cluster
  does has its leading edge (left in a left-to-right run, right in a right-to-left one) within 0.5 px
  of the pen's, and the run its far edge too, unless the node's text goes on, unbroken by white space,
  in a node it joins. A piece that is not is set word by word (the stretches between its white space),
  each from its own leftmost cluster, under the same test. If a word fails it, the piece's ink is
  `not-computed`, and its run is given without a place, ink or glyphs.
- So is the ink of a piece drawn by a face the browser synthesised a bold or an italic of, of an
  element that asks for font features other than the default ones, and of a line that is longer than
  its box when the element that holds it (its own, or the nearest ancestor that is not inline) ends
  such lines with an ellipsis (`text-overflow` other than `clip`, `overflow-x` other than `visible`).
- The ink and the control box of the element are the unions of its runs'. The first reason a line
  or a piece could not be set (no line box or lines: `unsupported-by-adapter`; no baseline: the
  probe's reason, or `unsupported-by-adapter`; a font size not in px, a cluster drawn by no single
  face, a face the fragment does not list, and what the two points above refuse: `not-computed`; an
  unavailable face: its reason) makes both unknown for the whole element.

What the oracle does not do: it does not resolve bidi or itemise scripts. Each piece is shaped as
one run whose script is that of its letters (Arabic letters: `Arab`, right to left; Latin:
`Latn`, left to right); a piece with letters of both, or with none, is refused (`Unsupported`).
The suite's cases are single-script pieces, where that equals the core's itemised shaping.

Output (the projection of tastir_conformance::fragment_scene_output):
  {"faces": [[id, loaded]], "elements": [[id, ink, control, runs]]}
with every box [x0, y0, x1, y1] in CSS px (y down), {"unknown": reason} or None, and each run
[start, end, script, direction, face, line, origin_x, origin_y, ink, glyph ids]; a run whose place is
unknown has null origins and no glyphs.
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


WHITE = " \t\n\r\f"
# The browser's rectangles are in 1/64 px, and a line adds a few of them up.
PLACED_WITHIN = 0.5
# OpenType's features for running text, on unless asked off.
ON_BY_DEFAULT = {"calt", "ccmp", "clig", "curs", "fina", "init", "isol", "kern", "liga", "locl", "mark", "medi", "mkmk", "rlig"}


def _weights(face):
    """(least, greatest) weight the face's @font-face rule declares, or None."""
    said = (face.get("font_face") or {}).get("weight")
    if not isinstance(said, str):
        return None
    try:
        w = [{"normal": 400.0, "bold": 700.0}.get(t) or float(t) for t in said.split()]
    except ValueError:
        return None
    return (w[0], w[min(1, len(w) - 1)]) if w and w[0] <= w[min(1, len(w) - 1)] else None


def _other_features(computed):
    """True when the element asks the shaper for anything but the default features."""
    for p in ("caps", "ligatures", "numeric", "east-asian"):
        if computed.get(f"font-variant-{p}", "normal") not in ("normal", ""):
            return True
    if computed.get("font-language-override", "normal") not in ("normal", ""):
        return True
    asked = computed.get("font-feature-settings", "normal")
    if asked in ("normal", ""):
        return False
    for item in asked.split(","):
        words = item.split()
        on = len(words) < 2 or words[1] not in ("0", "off")
        if on != (words[0].strip("\"'") in ON_BY_DEFAULT if words else False):
            return True
    return False


def _elided(e, box):
    computed = e.get("computed") or {}
    if computed.get("text-overflow", "clip") == "clip" or computed.get("overflow-x", "visible") == "visible":
        return False
    own = _rect(((e.get("geometry") or {}).get("layout") or {}).get("rect"))
    return own is not None and (box[0] < own[0] - PLACED_WITHIN or box[2] > own[2] + PLACED_WITHIN)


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
    def __init__(self, font, faked):
        self.font = font
        self.faked = faked  # the browser drew outlines the file does not have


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
        declared = _weights(face)
        if weight is not None and declared:
            weight = min(max(weight, declared[0]), declared[1])
        if weight is not None and "wght" not in location and "wght" in axes:
            location["wght"] = min(max(weight, axes["wght"].minValue), axes["wght"].maxValue)
        try:
            synthesis = face.get("synthesis") or {}
            faces[fid] = Face(load_font(font_path, location or None), True in (synthesis.get("bold"), synthesis.get("italic")))
        except Exception:  # noqa: BLE001 - any location the font cannot take, as the core says not-computed
            faces[fid] = "not-computed"
    return faces, order


def _pieces(node, local, line_range, text):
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

    out = []  # (face, [(start, end, left, right)])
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
        if rect[2] <= rect[0] and not text[a:b].strip(WHITE):
            continue
        face = face_at(a)
        if not (out and out[-1][0] == face and out[-1][1][-1][1] == a):
            out.append((face, []))
        out[-1][1].append((a, b, rect[0], rect[2]))
    trimmed = []
    for face, clusters in out:
        while clusters and not text[clusters[0][0]:clusters[0][1]].strip(WHITE):
            clusters = clusters[1:]
        while clusters and not text[clusters[-1][0]:clusters[-1][1]].strip(WHITE):
            clusters = clusters[:-1]
        if clusters:
            trimmed.append((face, clusters))
    return trimmed


def _words(clusters, text):
    """The stretches of a piece between its white space."""
    words = [[]]
    for c in clusters:
        if text[c[0]:c[1]].strip(WHITE):
            words[-1].append(c)
        elif words[-1]:
            words.append([])
    return [w for w in words if w]


def _run(font, text, context, clusters, language, size, baseline, goes_on_at, script):
    """Contiguous clusters shaped as one run, within the text they are shaped in (`context`: its code
    point range), from the left edge of the leftmost; and how far the browser put any of them from
    where that puts it."""
    start, end = clusters[0][0], clusters[-1][1]
    rtl = script == "Arab"
    buf = hb.Buffer()
    ns, ne = context
    buf.add_codepoints([ord(ch) for ch in text[ns:ne]], start - ns, end - start)
    buf.direction = "rtl" if rtl else "ltr"
    buf.script = script
    if language:
        buf.language = language
    buf.guess_segment_properties()
    hb.shape(font.hb, buf)
    pen, tight, control, glyphs, edges = 0, None, None, [], {}
    for info, pos in zip(buf.glyph_infos, buf.glyph_positions):
        t, c = font.glyph_bounds(info.codepoint, pen + pos.x_offset, pos.y_offset)
        tight, control = _union(tight, t), _union(control, c)
        glyphs.append(info.codepoint)
        edges.setdefault(ns + info.cluster, []).extend((pen, pen + pos.x_advance))
        pen += pos.x_advance
    s = size / font.units_per_em
    ox, oy = min(c[2] for c in clusters), baseline

    # Where the pen starts each cluster, against where the browser's rectangle does.
    off = 0.0
    for a, b, left, right in clusters:
        if right <= left:
            continue
        if a in edges:
            off = max(off, abs(ox + (max(edges[a]) if rtl else min(edges[a])) * s - (right if rtl else left)))
        if b == end and goes_on_at != end:
            off = max(off, abs(ox - left if rtl else ox + pen * s - right))

    def px_box(b):
        return None if b is None else [ox + b[0] * s, oy - b[3] * s, ox + b[2] * s, oy - b[1] * s]
    # A run without ink (white space only) has none to report: `not-applicable`.
    run_ink = px_box(tight) if tight is not None else {"unknown": "not-applicable"}
    return {
        "row": [start, end, script, "rtl" if rtl else "ltr", None, None, ox, oy, run_ink, glyphs],
        "ink": px_box(tight), "control": px_box(control),
    }, off


def _set(font, text, context, clusters, language, size, baseline, goes_on_at):
    """The runs of a piece, and whether the browser put it where they say."""
    piece = text[clusters[0][0]:clusters[-1][1]]
    script = _script(piece)

    def run(cs):
        return _run(font, text, context, cs, language, size, baseline, goes_on_at, script)
    whole, off = run(clusters)
    if off <= PLACED_WITHIN:
        return [whole], True
    words = [run(w) for w in _words(clusters, text)]
    if script == "Arab" and any(ch.isdigit() for ch in piece):
        raise Unsupported("numbers in an Arabic piece set word by word: the oracle does not resolve bidi")
    if all(off <= PLACED_WITHIN for _, off in words):
        return [r for r, _ in words], True
    return [whole], False


def _line_holder(e, by_id):
    """The element whose box holds the lines of `e`: an inline one's are in its nearest block ancestor's."""
    for _ in by_id:
        if (e.get("computed") or {}).get("display") not in ("inline", "contents") or e.get("parent") not in by_id:
            break
        e = by_id[e["parent"]]
    return e


def _element(e, faces, by_id):
    text = e["text"]
    content = text["content"]
    computed = e.get("computed") or {}
    size = _px(computed.get("font-size"))
    zoom = _number(e.get("zoom"))
    if size is not None and zoom is not None and zoom > 0:
        size *= zoom
    mode = computed.get("white-space", "normal")
    keeps_feeds = "pre" in mode or mode == "break-spaces"
    keeps_tabs = keeps_feeds and mode != "pre-line"
    shaped = "".join(" " if ch in WHITE and not (keeps_feeds if ch in "\n\r" else keeps_tabs) else ch for ch in content)
    features = _other_features(computed)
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
            if b <= len(content) and not content[a:b].strip(WHITE):
                continue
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
            if _elided(_line_holder(e, by_id), _rect(line.get("box"))):
                fail("not-computed")
            goes_on_at = ne if ne < context[1] and shaped[ne] not in WHITE else None
            for face, clusters in _pieces(node, local, (a, b), shaped):
                loaded = faces.get(face) if face is not None else None
                if face is None or loaded is None:
                    fail("not-computed")
                    continue
                if isinstance(loaded, str):
                    fail(loaded)
                    continue
                pieces, placed = _set(loaded.font, shaped, context, clusters, language, size, float(baseline), goes_on_at)
                placed = placed and not loaded.faked and not features
                if not placed:
                    fail("not-computed")
                for run in pieces:
                    row = run["row"]
                    row[4], row[5] = face, index
                    if not placed:
                        row[6:] = [None, None, {"unknown": "not-computed"}, []]
                    runs.append(row)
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
    by_id = {e["id"]: e for e in fragment.get("elements") or []}
    return {
        "faces": [[fid, not isinstance(faces[fid], str)] for fid in order],
        "elements": [_element(e, faces, by_id) for e in fragment.get("elements") or []
                     if isinstance(e.get("text"), dict)],
    }
