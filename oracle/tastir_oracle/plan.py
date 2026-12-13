"""plan: the typographic methods of phase PP.2 (ADR-0017) and the geometric ones of phase PP.3
(ADR-0018), written again from their definitions.

An intent is planned under a profile, and the case's output is projected as the protocol says
(conformance/README.md, kind `plan`): the font size, harmonized size and line height tokens, the harmonization
factor, the measured facts of each derivation, the feasibility items of the PP.2 and PP.3 methods,
the values left unplanned, and the planned grids, spacing scale and rhythm. It never calls the Rust
code: shaping is HarfBuzz (uharfbuzz), outlines and areas are fontTools, the script of a character
comes from its Unicode block, the grid equation is solved with exact fractions, and the methods are
read from ADR-0017 and ADR-0018:

  type-scale.role-size/1           the scale's value at the role's step, computed and rounded as
                                   `check` does, the steps beside it kept distinct; `opsz` facts.
  line-height.ink-collision-free/1 highest ink + deepest ink over the script corpora and the role's
                                   samples, plus the clearance, rounded up to whole rhythm steps.
  harmonization.ink-match/1        primary measure / secondary measure, both in em.
  harmonization.secondary-size/1   each sized role's size times the factor, not rounded, as the
                                   token `font.harmonized-size.<role>` (ADR-0017 §8).
  min-font-size.harmonized/1       that size against a `min-font-size` constraint of the role.
  line-length.estimate/1           the advance per character of each sample, and the narrowest
                                   measure of the space.
  line-count.estimate/1            greedy filling at the breaks after spaces and U+200B.
  grid.integer-solve/1             the one part a grid leaves out, from margins + columns × width +
                                   gutters = container, accepted only as a whole number in range.
  rhythm.from-base-unit/1          the step is the base unit, the origin 0.
  spacing.from-base-unit/1         every whole multiple of the base unit up to the widest container.

A content sample over MAX_SAMPLE_CHARS code points is not measured (MR, PR.1): every method that
would measure it abstains with `sample-too-long`, or leaves its value unplanned for that reason.
"""
import hashlib
import json
import math
import unicodedata
from fractions import Fraction
from pathlib import Path

import uharfbuzz as hb
from .coverage import Coverage
from .text import load_font

ROOT = Path(__file__).resolve().parents[2]
CORPORA = json.loads((ROOT / "conformance/corpus/typeset.json").read_text(encoding="utf-8"))["ink_corpora"]

TYPE_SCALE_ROLE_SIZE = "type-scale.role-size/1"
LINE_HEIGHT_SAFE = "line-height.ink-collision-free/1"
HARMONIZATION_INK = "harmonization.ink-match/1"
HARMONIZED_SIZE = "harmonization.secondary-size/1"
MIN_FONT_SIZE_HARMONIZED = "min-font-size.harmonized/1"
LINE_LENGTH = "line-length.estimate/1"
LINE_COUNT = "line-count.estimate/1"
GRID_SOLVE = "grid.integer-solve/1"
RHYTHM_FROM_BASE = "rhythm.from-base-unit/1"
SPACING_FROM_BASE = "spacing.from-base-unit/1"
PASSTHROUGH = "declared.passthrough/1"

GRID_PARTS = ("columns", "column_width", "gutter", "margin_inline_start", "margin_inline_end")
MOST_MULTIPLES = 4096
MOST_COLUMNS = 4096
MAX_SAMPLE_CHARS = 4096
INK_AREA_TOLERANCE_PER_EM = 1e-5  # crates/tastir-core/src/plan/typography.rs, INK_AREA_TOLERANCE_PER_EM
LARGEST_LENGTH = 2 ** 53

PER_INCH = {"css-px": 96.0, "pt": 72.0, "mm": 25.4}
TOKEN_TO_UNIT = {"px": "css-px", "pt": "pt", "mm": "mm"}
UNIT_TO_TOKEN = {v: k for k, v in TOKEN_TO_UNIT.items()}


def convert(value, src, dst):
    if src == dst:
        return value
    if src not in PER_INCH or dst not in PER_INCH:
        return None
    return value * PER_INCH[dst] / PER_INCH[src]


def same(a, b):
    return abs(a - b) <= 1e-9 * max(abs(a), abs(b), 1.0)


# ---------------------------------------------------------------- scripts, by Unicode block

ARABIC_COMMON = {0x060C, 0x061B, 0x061C, 0x061F, 0x0640, 0x06DD, 0x08E2}


def char_script(ch):
    """'Arab', 'Latn', or None for a character with no script of its own (Common, Inherited)."""
    cp = ord(ch)
    if 0x064B <= cp <= 0x0655 or cp == 0x0670 or cp in ARABIC_COMMON:
        return None
    if 0x0600 <= cp <= 0x06FF or 0x0750 <= cp <= 0x077F or 0x0870 <= cp <= 0x08FF \
            or 0xFB50 <= cp <= 0xFDFF or 0xFE70 <= cp <= 0xFEFF:
        return "Arab"
    if (ch.isascii() and ch.isalpha()) or cp in (0xAA, 0xBA) or 0xC0 <= cp <= 0x24F and cp not in (0xD7, 0xF7) \
            or 0x1E00 <= cp <= 0x1EFF or 0x2C60 <= cp <= 0x2C7F or 0xA720 <= cp <= 0xA7FF or 0xFB00 <= cp <= 0xFB06:
        return "Latn"
    return None


def resolved_scripts(text):
    """script-resolution/v1: a character without a script takes the preceding real script, else the
    following one, else Zyyy."""
    raw = [char_script(c) for c in text]
    out, last = list(raw), None
    for i, s in enumerate(raw):
        if s is not None:
            last = s
        elif last is not None:
            out[i] = last
    first = next((s for s in raw if s is not None), None)
    for i, s in enumerate(raw):
        if s is not None:
            break
        out[i] = first or "Zyyy"
    return out


def runs(text, start, end):
    """Maximal runs of one resolved script within [start, end), scripts resolved over the whole text."""
    scripts = resolved_scripts(text)
    out, i = [], start
    while i < end:
        j = i
        while j < end and scripts[j] == scripts[i]:
            j += 1
        out.append((i, j, scripts[i]))
        i = j
    return out


PARAGRAPH_SEPARATORS = "\n\r\x1c\x1d\x1e\x85\u2029"


def paragraphs(text):
    """Code point ranges between paragraph separators (bidi class B), empty ones left out."""
    out, start = [], 0
    for i, ch in enumerate(text):
        if ch in PARAGRAPH_SEPARATORS:
            if i > start:
                out.append((start, i))
            start = i + 1
    if len(text) > start:
        out.append((start, len(text)))
    return out


# ---------------------------------------------------------------- shaping and ink

def shape(font, text, start, end, script, lang):
    buf = hb.Buffer()
    buf.add_str(text, start, end - start)
    buf.direction = "rtl" if script == "Arab" else "ltr"
    if script != "Zyyy":
        buf.script = script
    if lang:
        buf.language = lang
    buf.guess_segment_properties()
    hb.shape(font.hb, buf)
    return list(zip(buf.glyph_infos, buf.glyph_positions))


# The least share of the measured advance a font must set itself for an ink measure of planning
# (the ink targets of a harmonization, a safe line height) to measure it (ADR-0024).
MIN_COVERAGE = 0.5


def coverage_ratio(advance, missing):
    """The share of the advance a font sets itself (ADR-0024): 1 when it lacks nothing."""
    if missing == 0:
        return 1.0
    if advance <= 0:
        return 0.0
    return (advance - missing) / advance


def ink_extremes(font, glyphs):
    """(top, bottom) of every glyph's ink, at its y offset, in font units; None without ink.
    Glyph 0 (.notdef) is left out (ADR-0024)."""
    top = bottom = None
    for info, pos in glyphs:
        if info.codepoint == 0:
            continue
        t, _c = font.glyph_bounds(info.codepoint, 0, pos.y_offset)
        if t:
            top = t[3] if top is None else max(top, t[3])
            bottom = t[1] if bottom is None else min(bottom, t[1])
    return top, bottom


# ---------------------------------------------------------------- the grid equation (ADR-0018)

class NoGrid(Exception):
    """No whole-number solution: a reason, the value at fault and what it was compared with."""

    def __init__(self, reason, value, limit=None):
        super().__init__(reason)
        self.reason, self.value, self.limit = reason, value, limit


def solve_grid(container, unit, parts):
    """The five parts with the missing one solved, or None when every value of it would do (the gutter
    of one column). Raises NoGrid. `parts` leaves out exactly one of GRID_PARTS."""
    length = lambda v: [float(v), unit]  # noqa: E731
    number = lambda v: [float(v), "ratio"]  # noqa: E731
    declared = [container] + [parts.get(k) for k in GRID_PARTS[1:]]
    for v in declared:
        if v is None:
            continue
        if Fraction(v).denominator != 1:
            raise NoGrid("not-an-integer", length(v))
        if v > LARGEST_LENGTH:
            raise NoGrid("above-maximum", length(v), length(LARGEST_LENGTH))
    if parts.get("column_width") is not None and parts["column_width"] < 1:
        raise NoGrid("below-minimum", length(parts["column_width"]), length(1))
    c = Fraction(container)
    n, w, g, a, b = (None if parts.get(k) is None else Fraction(parts[k]) for k in GRID_PARTS)
    unknown = next(k for k in GRID_PARTS if parts.get(k) is None)
    if unknown == "gutter" and n == 1:
        if a + b + w == c:
            return None
        raise NoGrid("does-not-add-up", length(a + b + w), length(c))
    if unknown == "columns":
        x, least, show = (c - a - b + g) / (w + g), 1, number
    elif unknown == "column_width":
        x, least, show = (c - a - b - (n - 1) * g) / n, 1, length
    elif unknown == "gutter":
        x, least, show = (c - a - b - n * w) / (n - 1), 0, length
    else:
        other = b if unknown == "margin_inline_start" else a
        x, least, show = c - other - n * w - (n - 1) * g, 0, length
    if x < least:
        raise NoGrid("below-minimum", show(x), show(least))
    if x.denominator != 1:
        raise NoGrid("not-an-integer", show(x))
    if unknown == "columns" and x > MOST_COLUMNS:
        raise NoGrid("above-maximum", show(x), show(MOST_COLUMNS))
    return dict(parts, **{unknown: int(x)})


# ---------------------------------------------------------------- the documents

def without_nulls(v):
    """A field written `null` is a field left out, as the format reads it."""
    if isinstance(v, dict):
        return {k: without_nulls(x) for k, x in v.items() if x is not None}
    if isinstance(v, list):
        return [without_nulls(x) for x in v]
    return v


class Plan:
    def __init__(self, intent, profile):
        intent, profile = without_nulls(intent), without_nulls(profile)
        self.intent, self.profile = intent, profile
        self.choices = intent.get("choices", {})
        self.pchoices = profile.get("planning", {}).get("choices", {})
        self.fonts = {}  # font id -> (path, variations, Font)
        for f in intent["fonts"]:
            if "file" not in f:
                continue
            data = Path(f["file"]).read_bytes()
            if "sha256" in f and hashlib.sha256(data).hexdigest() != f["sha256"]:
                raise ValueError(f"font {f['id']}: the file's SHA-256 differs from the intent's")
            variations = f.get("variations", {})
            self.fonts[f["id"]] = (f["file"], variations, load_font(f["file"], variations or None))
        self.tokens = {}  # path -> (value, token unit, kind)
        self.facts = {}
        self.feasibility = []
        self.unplanned = []
        self.scale = None
        self.harmonization = None  # (primary, secondary, factor)
        self.rhythm = None
        self.rhythm_method = None
        self.spacing = None  # [unit, base, multiples, method]
        self.grids = {}  # entry id -> [unit, container, columns, width, gutter, start, end, method]
        self.entries = self.space()

    # -- choices
    def group(self, name):
        if name in self.choices:
            return self.choices[name]
        return self.pchoices.get(name)

    def space(self):
        out = []
        sizes = {s["id"]: s for s in self.profile.get("planning", {}).get("sizes", [])}
        for e in self.intent["space"]["entries"]:
            inline = e.get("inline_size")
            if inline is None and "preset" in e:
                inline = sizes[e["preset"]]["inline_size"]
            out.append({"id": e["id"], "container": e.get("container_inline_size", inline)})
        return out

    def script_of_lang(self, lang):
        for s in self.intent["scripts"]:
            if lang in s["languages"]:
                return s["script"]
        return None

    def too_long(self, indices):
        """The first sample among `indices` of `content` over MAX_SAMPLE_CHARS code points, or None."""
        content = self.intent.get("content", [])
        return next((k for k in indices if len(content[k]["text"]) > MAX_SAMPLE_CHARS), None)

    def samples(self, role):
        return [(k, c["text"], self.script_of_lang(c["lang"]), c["lang"])
                for k, c in enumerate(self.intent.get("content", []))
                if c["role"] == role and self.script_of_lang(c["lang"])]

    def role_scripts(self, role):
        declared = [s["script"] for s in self.intent["scripts"]]
        samples = self.samples(role)
        if not samples:
            return declared
        used = set()
        for _k, text, script, _lang in samples:
            used.add(script)
            used.update(s for s in resolved_scripts(text) if s in declared)
        return [s for s in declared if s in used]

    def font_for(self, script):
        for i, f in enumerate(self.intent["fonts"]):
            if script in f["scripts"]:
                return i, f
        return None

    def corpora(self, script):
        langs = {l for s in self.intent["scripts"] if s["script"] == script for l in s["languages"]}
        if script == "Arab":
            return ["ar-stacking"] + (["fa"] if "fa" in langs else []) + (["ur"] if "ur" in langs else [])
        if script == "Latn":
            return ["la"]
        return []

    def medium_unit(self):
        return "pt" if self.intent["medium"] == "pdf" else "css-px"

    def setting(self, scripts, size, unit, factors):
        """{script: (font id, Font, size)} and the opsz facts, or the list of what is missing."""
        faces, facts, missing = {}, {}, []
        for s in scripts:
            found = self.font_for(s)
            if found is None:
                missing.append("/fonts")
                continue
            i, f = found
            if f["id"] not in self.fonts:
                missing.append(f"/fonts/{i}/file")
                continue
            path, variations, font = self.fonts[f["id"]]
            sz = size * factors.get(s, 1.0)
            axes = {a.axisTag: a for a in font.tt["fvar"].axes} if "fvar" in font.tt else {}
            if "opsz" in axes and "opsz" not in variations:
                v = convert(sz, unit, self.medium_unit())
                if v is not None:
                    v = min(max(v, axes["opsz"].minValue), axes["opsz"].maxValue)
                    font = load_font(path, {**variations, "opsz": v})
                    facts.setdefault(f"opsz.{f['id']}", v)
            faces[s] = (f["id"], font, sz)
        if missing:
            return None, missing
        return (faces, facts), None

    # -- measures
    def ink(self, faces, texts):
        """Highest ink and deepest ink (in the size unit), and per font id (top, bottom, upem)."""
        asc = desc = None
        per = {}
        self.ink_coverage = {}
        for text, base, lang in texts:
            for a, b, script in runs(text, 0, len(text)):
                face = faces.get(script) or faces.get(base)
                if face is None:
                    continue
                fid, font, size = face
                glyphs = shape(font, text, a, b, script, lang)
                adv, miss, count = self.ink_coverage.get(fid, (0, 0, 0))
                self.ink_coverage[fid] = (adv + sum(p.x_advance for _i, p in glyphs),
                                          miss + sum(p.x_advance for i, p in glyphs if i.codepoint == 0),
                                          count + sum(1 for i, _p in glyphs if i.codepoint == 0))
                top, bottom = ink_extremes(font, glyphs)
                if top is None:
                    continue
                s = size / font.units_per_em
                t0, b0, _ = per.get(fid, (top, bottom, font.units_per_em))
                per[fid] = (max(t0, top), min(b0, bottom), font.units_per_em)
                asc = top * s if asc is None else max(asc, top * s)
                desc = -bottom * s if desc is None else max(desc, -bottom * s)
        return asc, desc, per

    def advance(self, faces, text, base, lang, start, end):
        total = 0.0
        for a, b, script in runs(text, start, end):
            face = faces.get(script) or faces.get(base)
            if face is None:
                continue
            _fid, font, size = face
            total += sum(p.x_advance for _i, p in shape(font, text, a, b, script, lang)) * size / font.units_per_em
        return total

    # -- the stages
    def run(self):
        self.type_scale()
        self.plan_harmonization()
        for i, role in enumerate(self.intent.get("roles", [])):
            self.role_size(i, role)
        for role in self.intent.get("roles", []):
            self.harmonized_size(role)
        self.plan_spacing()
        self.plan_rhythm()
        for entry in self.entries:
            self.plan_grid(entry)
        for i, role in enumerate(self.intent.get("roles", [])):
            self.role_line_height(i, role)
        self.constraints()
        return self.output()

    def type_scale(self):
        g = self.group("type_scale")
        if g is None:
            return
        if "unit" in g and "definition" in g:
            self.scale = g
        else:
            self.unplanned.append(["scale", "type", "input-missing", None])

    def scale_steps(self):
        d, r = self.scale["definition"], self.scale.get("rounding")
        if d["method"] == "explicit":
            raw = list(enumerate(d["values"]))
        else:
            raw = []
            for k in range(d["min_step"], d["max_step"] + 1):
                v = d["base"]
                for _ in range(abs(k)):
                    v = v * d["ratio"] if k >= 0 else v / d["ratio"]
                raw.append((k, v))
        out = []
        for k, v in raw:
            if r and r["step"] > 0 and math.isfinite(v):
                q = v / r["step"]
                n = {"nearest": math.floor(q + 0.5), "floor": math.floor(q), "ceil": math.ceil(q)}[r["mode"]]
                out.append((k, n * r["step"]))
            else:
                out.append((k, v))
        return out

    def role_size(self, i, role):
        path = f"font.size.{role['id']}"
        if "font_size" in role:
            d = role["font_size"]
            self.tokens[path] = (d["value"], d["unit"])
            return
        if "type_step" not in role:
            return
        step = role["type_step"]
        if self.scale is None:
            reason = "depends-on-unplanned" if any(u[0] == "scale" for u in self.unplanned) else "input-missing"
            self.unplanned.append(["token", path, reason, None])
            return
        unit = self.scale["unit"]
        if unit not in UNIT_TO_TOKEN:
            self.unplanned.append(["token", path, "unit-mismatch", None])
            return
        steps = self.scale_steps()
        ks = [k for k, _ in steps]
        if step not in ks:
            if step < ks[0]:
                reason, limit = "below-minimum", ks[0]
            else:
                reason, limit = "above-maximum", ks[-1]
            self.feasibility.append(["scale.type", role["id"], "infeasible", reason,
                                     [float(step), "ratio"], [float(limit), "ratio"]])
            self.unplanned.append(["token", path, "infeasible", None])
            return
        at = ks.index(step)
        value = steps[at][1]
        if not (math.isfinite(value) and value > 0):
            self.feasibility.append(["scale.type", role["id"], "infeasible",
                                     "below-minimum" if math.isfinite(value) else "above-maximum",
                                     [value, unit] if math.isfinite(value) else None, None])
            self.unplanned.append(["token", path, "infeasible", None])
            return
        for j in (at - 1, at + 1):
            if 0 <= j < len(steps) and same(steps[j][1], value):
                self.feasibility.append(["scale.type", role["id"], "infeasible", "not-distinct",
                                         [value, unit], [steps[j][1], unit]])
                self.unplanned.append(["token", path, "infeasible", None])
                return
        self.tokens[path] = (value, UNIT_TO_TOKEN[unit])
        scripts = self.role_scripts(role["id"])
        factors, _err = self.factors(scripts)
        found, _missing = self.setting(scripts, value, unit, factors or {})
        if found and found[1]:
            self.facts[f"token.{path}"] = dict(found[1])

    def harmonized_size(self, role):
        """The secondary script's size of a sized role: its size times the factor, not rounded."""
        if "font_size" not in role and "type_step" not in role:
            return
        path = f"font.harmonized-size.{role['id']}"
        if self.harmonization is None:
            if self.group("harmonization") is not None:
                self.unplanned.append(["token", path, "depends-on-unplanned", None])
            return
        size = self.role_size_of(role)
        if size is None:
            self.unplanned.append(["token", path, "depends-on-unplanned", None])
            return
        value = size[0] * self.harmonization[2]
        if not (math.isfinite(value) and value > 0):
            self.unplanned.append(["token", path, "infeasible", None])
            return
        self.tokens[path] = (value, size[1])

    def plan_harmonization(self):
        g = self.group("harmonization")
        if g is None:
            return
        if not all(k in g for k in ("primary_script", "secondary_script", "target")):
            self.unplanned.append(["harmonization", "harmonization", "input-missing", None])
            return
        p, s, target = g["primary_script"], g["secondary_script"], g["target"]
        if "factor" in g:
            self.harmonization = (p, s, g["factor"])
            return
        fonts = []
        for script in (p, s):
            found = self.font_for(script)
            if found is None or found[1]["id"] not in self.fonts:
                self.unplanned.append(["harmonization", "harmonization", "input-missing", None])
                return
            fonts.append((script, self.fonts[found[1]["id"]][2]))
        if target in ("ink-height", "ink-area") and self.too_long(
                k for k, c in enumerate(self.intent.get("content", [])) if self.script_of_lang(c["lang"]) in (p, s)) is not None:
            self.unplanned.append(["harmonization", "harmonization", "sample-too-long", None])
            return
        values, facts = [], {}
        for script, font in fonts:
            m = self.ink_measure(script, font, target, facts)
            if not m or m <= 0:
                self.unplanned.append(["harmonization", "harmonization", "input-missing", None])
                return
            values.append(m / font.units_per_em)
        self.harmonization = (p, s, values[0] / values[1])
        self.facts["harmonization.harmonization"] = facts

    def harmonization_texts(self, script):
        corpus = (self.group("harmonization") or {}).get("corpus", "corpus-and-samples")
        texts = [] if corpus == "samples" else [
            (t, script, None) for name in self.corpora(script) for t in CORPORA[name]]
        texts += [(c["text"], script, c["lang"]) for c in self.intent.get("content", [])
                  if self.script_of_lang(c["lang"]) == script]
        return texts

    def ink_measure(self, script, font, target, facts):
        upem = font.units_per_em
        if target == "x-height-to-arabic-body":
            if script == "Latn":
                x = font.ink_top_of("x")
                if x is None:
                    return None
                facts[f"x_height.{script}"], facts[f"units_per_em.{script}"] = x, upem
                return x
            if script == "Arab":
                band = font.arabic_body()
                if band is None:
                    return None
                facts[f"arabic_body.{script}"], facts[f"units_per_em.{script}"] = band[1] - band[0], upem
                return band[1] - band[0]
            return None
        texts = self.harmonization_texts(script)
        if not texts:
            return None  # `corpus: samples` and no sample in the script's languages
        shaped = []
        for text, _base, lang in texts:
            for a, b, rs in runs(text, 0, len(text)):
                shaped.append(shape(font, text, a, b, rs, lang))
        # Glyph 0 (.notdef) is left out of the measure; the font must set at least half of the
        # measured advance itself, and says how much when it lacks a character (ADR-0024).
        total = sum(p.x_advance for glyphs in shaped for _i, p in glyphs)
        missing = sum(p.x_advance for glyphs in shaped for i, p in glyphs if i.codepoint == 0)
        lacking = any(i.codepoint == 0 for glyphs in shaped for i, _p in glyphs)
        ratio = coverage_ratio(total, missing)
        if ratio < MIN_COVERAGE:
            return None
        if lacking:
            facts[f"coverage.{script}"] = ratio
        if target == "ink-height":
            top = bottom = None
            for glyphs in shaped:
                t, b = ink_extremes(font, glyphs)
                if t is not None:
                    top = t if top is None else max(top, t)
                    bottom = b if bottom is None else min(bottom, b)
            if top is None:
                return None
            facts[f"ink_ascent.{script}"], facts[f"ink_descent.{script}"] = top, bottom
            facts[f"units_per_em.{script}"] = upem
            return top - bottom
        # ink-area/v2 (ADR-0024): the area a nonzero fill paints of every run, overlaps counted
        # once; the oriented areas summed glyph by glyph, each run's excesses subtracted after it.
        coverage = Coverage(font, upem * INK_AREA_TOLERANCE_PER_EM)
        area = advance = 0.0
        for glyphs in shaped:
            for info, pos in glyphs:
                if info.codepoint != 0:
                    advance += pos.x_advance
            areas, excesses = coverage.run(glyphs)
            for a in areas:
                area += a
            for e in excesses:
                area -= e
        if advance <= 0 or area <= 0:
            return None
        facts[f"ink_area_per_advance.{script}"], facts[f"units_per_em.{script}"] = area / advance, upem
        return area / advance

    # -- the geometry (ADR-0018)
    def plan_spacing(self):
        g = self.group("spacing")
        if g is not None:
            if all(k in g for k in ("unit", "base", "multiples")):
                self.spacing = [g["unit"], g["base"], g["multiples"], PASSTHROUGH]
            else:
                self.unplanned.append(["spacing", "space", "input-missing", None])
            return
        b = self.group("base_unit")
        if b is None or not self.entries:
            return
        width = convert(max(e["container"] for e in self.entries), self.intent["space"]["unit"], b["unit"])
        if width is None or not math.isfinite(width):
            self.unplanned.append(["spacing", "space", "unit-mismatch", SPACING_FROM_BASE])
            return
        q = width / b["value"]
        count = math.floor(q + 0.5) if abs(q - math.floor(q + 0.5)) <= 1e-9 * max(abs(q), 1.0) else math.floor(q)
        if count < 1 or count > MOST_MULTIPLES:
            reason, limit = ("above-maximum", width) if count < 1 else ("below-minimum", width / MOST_MULTIPLES)
            self.feasibility.append(["spacing.space", None, "infeasible", reason,
                                     [b["value"], b["unit"]], [limit, b["unit"]]])
            self.unplanned.append(["spacing", "space", "infeasible", SPACING_FROM_BASE])
            return
        self.spacing = [b["unit"], b["value"], list(range(1, count + 1)), SPACING_FROM_BASE]

    def plan_rhythm(self):
        g = self.group("rhythm")
        if g is not None:
            if all(k in g for k in ("unit", "step", "origin")):
                self.rhythm, self.rhythm_method = g, PASSTHROUGH
            else:
                self.unplanned.append(["rhythm", "rhythm", "input-missing", None])
            return
        b = self.group("base_unit")
        if b is not None:
            self.rhythm = {"unit": b["unit"], "step": b["value"], "origin": 0}
            self.rhythm_method = RHYTHM_FROM_BASE

    def plan_grid(self, entry):
        eid, container = entry["id"], entry["container"]
        own = self.choices.get("grids", {})
        g = own[eid] if eid in own else self.group("grid")  # an entry's own grid, even `{}`
        if g is None:
            return
        if "unit" not in g:
            self.unplanned.append(["grid", eid, "input-missing", None])
            return
        unit = g["unit"]
        if unit != self.intent["space"]["unit"]:
            self.unplanned.append(["grid", eid, "unit-mismatch", None])
            return
        parts = {k: g[k] for k in GRID_PARTS if k in g}
        total = lambda p: p["margin_inline_start"] + p["margin_inline_end"] + p["columns"] * p["column_width"] \
            + max(p["columns"] - 1, 0) * p["gutter"]  # noqa: E731
        if len(parts) == len(GRID_PARTS):
            t = total(parts)
            ok = parts["columns"] > 0 and abs(t - container) <= 1e-6
            self.feasibility.append([f"grid.{eid}", eid, "feasible" if ok else "infeasible",
                                     None if ok else "does-not-add-up",
                                     [t, unit] if math.isfinite(t) else None, [container, unit]])
            if not ok:
                self.unplanned.append(["grid", eid, "infeasible", "grid.adds-up/1"])
                return
            self.grids[eid] = [unit, container] + [parts[k] for k in GRID_PARTS] + [PASSTHROUGH]
            return
        if len(parts) < len(GRID_PARTS) - 1:
            self.unplanned.append(["grid", eid, "input-missing", GRID_SOLVE])
            return
        try:
            solved = solve_grid(container, unit, parts)
        except NoGrid as e:
            self.feasibility.append([f"grid.{eid}", eid, "infeasible", e.reason, e.value, e.limit])
            self.unplanned.append(["grid", eid, "infeasible", GRID_SOLVE])
            return
        if solved is None:
            self.unplanned.append(["grid", eid, "input-missing", GRID_SOLVE])
            return
        self.feasibility.append([f"grid.{eid}", eid, "feasible", None, [total(solved), unit], [container, unit]])
        self.grids[eid] = [unit, container] + [solved[k] for k in GRID_PARTS] + [GRID_SOLVE]

    def factors(self, scripts):
        if self.harmonization:
            p, s, f = self.harmonization
            return ({s: f} if s in scripts else {}), None
        g = self.group("harmonization")
        if g and g.get("secondary_script") in scripts:
            return None, ("depends-on-unplanned", "not-planned")
        return {}, None

    def role_size_of(self, role):
        t = self.tokens.get(f"font.size.{role['id']}")
        return t

    def safe_minimum(self, role):
        """(minimum, size unit, facts) or (None, (unplanned reason, abstain reason))."""
        size = self.role_size_of(role)
        if size is None:
            return None, ("depends-on-unplanned", "not-planned")
        unit = TOKEN_TO_UNIT.get(size[1])
        if unit is None:
            return None, ("unit-mismatch", "unit-not-convertible")
        g = self.group("line_height")
        if g is None or "clearance" not in g:
            return None, ("input-missing", "input-missing")
        clear = convert(g["clearance"]["value"], g["clearance"]["unit"], unit)
        if clear is None:
            return None, ("unit-mismatch", "unit-not-convertible")
        scripts = self.role_scripts(role["id"])
        factors, err = self.factors(scripts)
        if err:
            return None, err
        found, missing = self.setting(scripts, size[0], unit, factors)
        if found is None:
            return None, ("input-missing", "input-missing")
        if self.too_long(k for k, *_ in self.samples(role["id"])) is not None:
            return None, ("sample-too-long", "sample-too-long")
        faces, facts = found
        texts = [(t, s, None) for s in scripts for name in self.corpora(s) for t in CORPORA[name]]
        texts += [(text, script, lang) for _k, text, script, lang in self.samples(role["id"])]
        asc, desc, per = self.ink(faces, texts)
        # A face that sets less than half of the role's texts is not measured (ADR-0024).
        for adv, miss, count in self.ink_coverage.values():
            if count and coverage_ratio(adv, miss) < MIN_COVERAGE:
                return None, ("input-missing", "input-missing")
        if asc is None or desc is None:
            return None, ("input-missing", "input-missing")
        facts = dict(facts)
        for fid, (top, bottom, upem) in per.items():
            facts[f"ink_ascent.{fid}"] = top
            facts[f"ink_descent.{fid}"] = bottom
            facts[f"units_per_em.{fid}"] = upem
            adv, miss, count = self.ink_coverage.get(fid, (0, 0, 0))
            if count:
                facts[f"coverage.{fid}"] = coverage_ratio(adv, miss)
        return (max(asc, 0.0) + max(desc, 0.0) + clear, unit, facts), None

    def role_line_height(self, i, role):
        path = f"line-height.{role['id']}"
        if "line_height" in role:
            d = role["line_height"]
            self.tokens[path] = (d["value"], d["unit"])
            return
        if "font_size" not in role and "type_step" not in role:
            return
        safe, err = self.safe_minimum(role)
        if safe is None:
            self.unplanned.append(["token", path, err[0], None])
            return
        minimum, unit, facts = safe
        r = self.rhythm
        m = convert(minimum, unit, r["unit"]) if r and r["step"] > 0 and r["unit"] in UNIT_TO_TOKEN else None
        if m is not None:
            if not math.isfinite(m / r["step"]):  # more steps than a number holds
                self.unplanned.append(["token", path, "infeasible", None])
                return
            n = math.floor(m / r["step"] + 0.5)
            steps = max(n if same(m, n * r["step"]) else math.ceil(m / r["step"]), 1)
            self.tokens[path] = (steps * r["step"], UNIT_TO_TOKEN[r["unit"]])
        else:
            self.tokens[path] = (minimum, UNIT_TO_TOKEN[unit])
        if facts:
            self.facts[f"token.{path}"] = facts

    # -- feasibility
    def constraint_list(self):
        mine = self.intent.get("constraints", [])
        ids = {c["id"] for c in mine}
        out = []
        for c in self.profile.get("planning", {}).get("constraints", []):
            replaced = next((m for m in mine if m["id"] == c["id"]), None)
            out.append(replaced or c)
        pids = {c["id"] for c in self.profile.get("planning", {}).get("constraints", [])}
        out += [c for c in mine if c["id"] not in pids]
        del ids
        return out

    def item(self, c, role, status, reason, value=None, limit=None):
        self.feasibility.append([c["id"], role, status, reason, value, limit])

    def constraints(self):
        roles = {r["id"]: r for r in self.intent.get("roles", [])}
        for c in self.constraint_list():
            kind = c["kind"]
            t = kind["type"]
            if t == "integer-grid":
                for e in self.entries:
                    self.integer_grid(c, e["id"])
                continue
            for rid in kind.get("roles", []):
                role = roles.get(rid)
                if t == "min-font-size":
                    if role is not None and self.role_size_of(role) is not None:
                        self.min_harmonized(c, rid, kind["min"])
                    continue
                if t == "rhythm-multiple":
                    self.rhythm_multiple(c, rid, role)
                    continue
                if t not in ("line-length", "max-lines", "no-ink-collision"):
                    continue
                if role is None:
                    self.item(c, rid, "abstain", "input-missing")
                elif t == "no-ink-collision":
                    self.no_ink_collision(c, role)
                elif t == "line-length":
                    self.line_length(c, role, kind.get("min_chars"), kind.get("max_chars"))
                else:
                    self.max_lines(c, role, kind["lines"], kind["inline_size"])

    def min_harmonized(self, c, rid, mn):
        """min-font-size.harmonized/1: the role's harmonized size against the minimum, when it has one."""
        path = f"font.harmonized-size.{rid}"
        limit = [mn["value"], TOKEN_TO_UNIT[mn["unit"]]] if mn["unit"] in TOKEN_TO_UNIT else None
        if path not in self.tokens:
            if any(u[0] == "token" and u[1] == path for u in self.unplanned):
                self.item(c, rid, "abstain", "not-planned", None, limit)
            return
        v, vu = self.tokens[path]
        value = [v, TOKEN_TO_UNIT[vu]] if vu in TOKEN_TO_UNIT else None
        if vu == mn["unit"]:
            m = mn["value"]
        elif value is None or limit is None:
            self.item(c, rid, "abstain", "unit-not-convertible", value, limit)
            return
        else:
            m = mn["value"] * PER_INCH[value[1]] / PER_INCH[limit[1]]
        ok = v >= m or same(v, m)
        self.item(c, rid, "feasible" if ok else "infeasible", None if ok else "below-minimum", value, limit)

    def integer_grid(self, c, eid):
        g = self.grids.get(eid)
        if g is not None:
            unit = g[0]
            lengths = [g[1], g[3], g[4], g[5], g[6]]
            bad = next((v for v in lengths if Fraction(v).denominator != 1), None)
            if bad is None:
                self.item(c, eid, "feasible", None)
            else:
                self.item(c, eid, "infeasible", "not-an-integer", [bad, unit])
            return
        unsolved = next((f for f in self.feasibility if f[0] == f"grid.{eid}" and f[3] == "not-an-integer"), None)
        if unsolved:
            self.item(c, eid, "infeasible", "not-an-integer", unsolved[4])
            return
        unplanned = any(u[0] == "grid" and u[1] == eid for u in self.unplanned)
        self.item(c, eid, "abstain", "not-planned" if unplanned else "input-missing")

    def rhythm_multiple(self, c, rid, role):
        if self.rhythm is None:
            unplanned = any(u[0] == "rhythm" for u in self.unplanned)
            self.item(c, rid, "abstain", "not-planned" if unplanned else "input-missing")
            return
        unit, step = self.rhythm["unit"], self.rhythm["step"]
        limit = [step, unit]
        if role is None:
            self.item(c, rid, "abstain", "input-missing", None, limit)
            return
        lh = self.tokens.get(f"line-height.{rid}")
        if lh is None:
            sized = "font_size" in role or "type_step" in role
            self.item(c, rid, "abstain", "not-planned" if sized else "input-missing", None, limit)
            return
        lh_unit = TOKEN_TO_UNIT.get(lh[1])
        value = [lh[0], lh_unit] if lh_unit else None
        if lh_unit != unit:
            self.item(c, rid, "abstain", "unit-not-convertible", value, limit)
            return
        whole = math.floor(lh[0] / step + 0.5)
        ok = whole >= 1 and same(lh[0], whole * step)
        self.item(c, rid, "feasible" if ok else "infeasible", None if ok else "not-a-multiple", value, limit)

    def measured(self, c, role):
        size = self.role_size_of(role)
        if size is None:
            self.item(c, role["id"], "abstain", "not-planned" if "type_step" in role else "input-missing")
            return None
        unit = TOKEN_TO_UNIT.get(size[1])
        if unit is None:
            self.item(c, role["id"], "abstain", "unit-not-convertible")
            return None
        samples = self.samples(role["id"])
        if self.too_long(k for k, *_ in samples) is not None:
            self.item(c, role["id"], "abstain", "sample-too-long")
            return None
        if not samples:
            self.item(c, role["id"], "abstain", "input-missing")
            return None
        scripts = self.role_scripts(role["id"])
        factors, err = self.factors(scripts)
        if err:
            self.item(c, role["id"], "abstain", err[1])
            return None
        found, _missing = self.setting(scripts, size[0], unit, factors)
        if found is None:
            self.item(c, role["id"], "abstain", "input-missing")
            return None
        return unit, found[0], samples

    def line_length(self, c, role, min_chars, max_chars):
        m = self.measured(c, role)
        if m is None:
            return
        unit, faces, samples = m
        space = self.intent["space"]["unit"]
        per = []
        for _k, text, script, lang in samples:
            n = sum(1 for ch in text if unicodedata.category(ch) not in ("Mn", "Me", "Cf", "Cc"))
            if n == 0:
                continue
            adv = sum(self.advance(faces, text, script, lang, a, b) for a, b in paragraphs(text))
            a = convert(adv / n, unit, space)
            if a is not None:
                per.append(a)
        if not per:
            self.item(c, role["id"], "abstain", "input-missing")
            return
        lo = min_chars * max(per) if min_chars is not None else None
        hi = max_chars * min(per) if max_chars is not None else None
        if lo is not None and hi is not None and hi < lo and not same(hi, lo):
            self.item(c, role["id"], "infeasible", "below-minimum", [hi, space], [lo, space])
            return
        if lo is not None:
            widths = []
            for e in self.entries:
                g = self.grids.get(e["id"])
                widths.append(e["container"] if g is None else g[1] - g[5] - g[6])
            if not widths:
                self.item(c, role["id"], "abstain", "input-missing", None, [lo, space])
                return
            avail = min(widths)
            ok = avail >= lo or same(avail, lo)
            self.item(c, role["id"], "feasible" if ok else "infeasible", None if ok else "below-minimum",
                      [avail, space], [lo, space])
        else:
            self.item(c, role["id"], "feasible", None, None, [hi, space] if hi is not None else None)

    def line_count(self, faces, text, script, lang, width):
        return sum(self.paragraph_lines(faces, text, script, lang, width, a, b) for a, b in paragraphs(text))

    def paragraph_lines(self, faces, text, script, lang, width, first, n):
        brk = [i + 1 for i in range(first, n)
               if text[i] in (" ", "\u200b") and i + 1 < n and not (text[i] == " " and text[i + 1] == " ")] + [n]
        start = first
        while start < n and text[start] in (" ", "\u200b"):
            start += 1
        lines = 0
        while start < n:
            end = None
            for b in (b for b in brk if b > start):
                e = b
                while e > start and text[e - 1] in (" ", "\u200b"):
                    e -= 1
                w = self.advance(faces, text, script, lang, start, e)
                if w <= width or same(w, width):
                    end = b
                else:
                    break
            if end is None:
                end = next(b for b in brk if b > start)
            lines += 1
            start = end
        return lines

    def max_lines(self, c, role, lines, inline):
        m = self.measured(c, role)
        if m is None:
            return
        unit, faces, samples = m
        src = TOKEN_TO_UNIT.get(inline["unit"])
        width = convert(inline["value"], src, unit) if src else None
        if width is None:
            self.item(c, role["id"], "abstain", "unit-not-convertible")
            return
        worst = max(self.line_count(faces, text, script, lang, width) for _k, text, script, lang in samples)
        ok = worst <= lines
        self.item(c, role["id"], "feasible" if ok else "infeasible", None if ok else "above-maximum",
                  [float(worst), "ratio"], [float(lines), "ratio"])

    def no_ink_collision(self, c, role):
        safe, err = self.safe_minimum(role)
        if safe is None:
            self.item(c, role["id"], "abstain", err[1])
            return
        minimum, unit, _facts = safe
        lh = self.tokens.get(f"line-height.{role['id']}")
        if lh is None:
            self.item(c, role["id"], "abstain", "not-planned")
            return
        lu = TOKEN_TO_UNIT.get(lh[1])
        mn = convert(minimum, unit, lu) if lu else None
        if mn is None:
            self.item(c, role["id"], "abstain", "unit-not-convertible")
            return
        ok = lh[0] >= mn or same(lh[0], mn)
        self.item(c, role["id"], "feasible" if ok else "infeasible", None if ok else "below-minimum",
                  [lh[0], lu], [mn, lu])

    def output(self):
        tokens = {}
        for path in sorted(self.tokens):
            v, u = self.tokens[path]
            tokens[path] = [v, u]
        return {
            "tokens": tokens,
            "harmonization": self.harmonization[2] if self.harmonization else None,
            "facts": self.facts,
            "feasibility": self.feasibility,
            "unplanned": self.unplanned,
            "grids": self.grids,
            "spacing": self.spacing,
            "rhythm": None if self.rhythm is None else
            [self.rhythm["unit"], self.rhythm["step"], self.rhythm["origin"], self.rhythm_method],
        }


def plan(inp):
    return Plan(inp["intent"], inp["profile"]).run()
