"""Generate the conformance suite (cases, documents, fonts) from the read-only research archive.

Deterministic and re-runnable: the same archive gives byte-identical output, with no absolute
paths and no timestamps. It needs the oracle's dependencies plus numpy and pillow (the D2 raster
measurement), so run it with the research environment:

    research/.venv/bin/python conformance/generate.py           # rewrite cases/, documents/, fonts/
    research/.venv/bin/python conformance/generate.py --check   # generate to a temp dir and diff

The research archive is read from `research/` (`archive/` and `decisive/`), or from the directory
named by the environment variable `TASTIR_RESEARCH_ROOT` (a git worktree has no archive of its own).

The expected values of the text kinds (measure-text, glyph-bounds, mark-split, script-ink) come from
the oracle, and every one is compared with the Rust implementation (`tastir conformance-impl`, built
with cargo, or the command in `TASTIR_RUST_IMPL`): the generator fails on any difference above the
case's tolerance, and on glyphs or advances that are not identical. The D1 cases are also compared
with D1's own Rust output. The expected values of `ink-prediction` are measured on the Chromium
raster. The expected statuses of `check` come from the research labels, never from the oracle.
The expected values of `outline-moments` come from the oracle and are checked against exact rational
arithmetic (and, for the hand-made paths, against closed forms worked out on paper); that kind reads only
the fonts under conformance/fonts, not the research archive.
The expected values of `fragment-scene` come from the oracle and are compared with Rust like the text
kinds. Their fragments are the probe's, kept under conformance/corpus/fragments (captured once, in
Chromium, by `--capture-fragments`, which needs Node, probe/node_modules and the browser), and fragments
built here for the edges of the conversion.
"""
import argparse
import hashlib
import json
import os
import re
import shutil
import subprocess
import sys
import tempfile
from fractions import Fraction
from math import hypot, pi
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "oracle"))
sys.path.insert(0, str(ROOT / "conformance"))

import numpy as np  # noqa: E402
from fontTools.ttLib import TTFont  # noqa: E402
from PIL import Image  # noqa: E402

from fontTools.pens.basePen import BasePen  # noqa: E402
from fontTools.pens.recordingPen import DecomposingRecordingPen  # noqa: E402
from fontTools.pens.transformPen import TransformPen  # noqa: E402

from tastir_oracle.moments import DEGENERATE_AREA, outline_moments  # noqa: E402
from tastir_oracle.plan import plan as oracle_plan  # noqa: E402
from tastir_oracle.text import glyph_bounds, load_font, mark_split, measure_text, script_ink  # noqa: E402
from run import Impl  # noqa: E402

RESEARCH = Path(os.environ.get("TASTIR_RESEARCH_ROOT") or ROOT / "research").resolve()
VG = RESEARCH / "archive/visual-geometry"
D1 = RESEARCH / "decisive/d1-kernel-parity"
D2 = RESEARCH / "decisive/d2-arabic-ink-in-browser"
FONT_SRC = VG / "type/fonts"
RESVG_FONTS = VG / "sources/resvg/crates/resvg/tests/fonts"
CORPUS = ROOT / "conformance/corpus/typeset.json"
FONT_FILES = ["IBMPlexSansArabic-Regular.otf", "NotoSansArabic.ttf", "IBMPlexSans-Regular.otf"]
GENERATED = ("cases", "documents", "fonts")

# key: (file, source directory, license file written next to it, license source; None = composed
# from the font's own copyright line and the local OFL text, see gen_fonts)
FONTS = {
    "plex_ar": ("IBMPlexSansArabic-Regular.otf", FONT_SRC, "Plex-OFL.txt", FONT_SRC / "Plex-OFL.txt"),
    "noto_ar": ("NotoSansArabic.ttf", FONT_SRC, "Noto-OFL.txt", FONT_SRC / "Noto-OFL.txt"),
    "plex_la": ("IBMPlexSans-Regular.otf", FONT_SRC, "Plex-OFL.txt", FONT_SRC / "Plex-OFL.txt"),
    "amiri": ("Amiri-Regular.ttf", RESVG_FONTS, "Amiri-OFL.txt", RESVG_FONTS / "Amiri-LICENSE-OFL.txt"),
    "noto_sans": ("NotoSans-Regular.ttf", RESVG_FONTS, "NotoSans-NotoSerif-OFL.txt", None),
    "noto_serif": ("NotoSerif-Regular.ttf", RESVG_FONTS, "NotoSans-NotoSerif-OFL.txt", None),
    "source_sans": ("SourceSansPro-Regular.ttf", RESVG_FONTS, "SourceSansPro-OFL.md",
                    RESVG_FONTS / "SourceSansPro-LICENSE-OFL.md"),
    "roboto_flex": ("RobotoFlex.subset.ttf", RESVG_FONTS, "RobotoFlex-OFL.txt", RESVG_FONTS / "RobotoFlex-LICENSE-OFL.txt"),
}
NOTO_OFL_TEXT = RESVG_FONTS / "Noto-LICENSE-OFL.txt"  # the OFL text without a copyright line

# Font instances: (font key, variation location in user space)
INSTANCES = {
    "plex_ar": ("plex_ar", {}),
    "noto_ar": ("noto_ar", {}),
    "noto_ar_w700": ("noto_ar", {"wght": 700}),
    "noto_ar_w900_wd62": ("noto_ar", {"wght": 900, "wdth": 62.5}),
    "amiri": ("amiri", {}),
    "plex_la": ("plex_la", {}),
    "noto_sans": ("noto_sans", {}),
    "noto_serif": ("noto_serif", {}),
    "source_sans": ("source_sans", {}),
    "roboto_flex": ("roboto_flex", {}),
    "roboto_flex_w700": ("roboto_flex", {"wght": 700}),
    "roboto_flex_o144_w1000": ("roboto_flex", {"opsz": 144, "wght": 1000}),
}
AR_INSTANCES = ["plex_ar", "noto_ar", "noto_ar_w700", "noto_ar_w900_wd62", "amiri"]
LA_INSTANCES = ["plex_la", "noto_sans", "noto_serif", "source_sans", "roboto_flex", "roboto_flex_w700",
                "roboto_flex_o144_w1000", "amiri"]


def rel(path):
    return path.relative_to(ROOT).as_posix()


def research_ref(path):
    """A research path as the cases name it: `research/...`, wherever the archive was read from."""
    return "research/" + path.relative_to(RESEARCH).as_posix()


def dump(obj):
    return json.dumps(obj, indent=2, ensure_ascii=False) + "\n"


def dump_compact(obj, indent=0):
    """JSON with indent=2, except that arrays of scalars (and arrays of such arrays) take one line each."""
    pad = "  " * indent
    scalar = lambda v: not isinstance(v, (dict, list))  # noqa: E731
    if isinstance(obj, dict):
        if not obj:
            return "{}"
        rows = [f"{pad}  {json.dumps(k, ensure_ascii=False)}: {dump_compact(v, indent + 1)}" for k, v in obj.items()]
        return "{\n" + ",\n".join(rows) + f"\n{pad}}}"
    if isinstance(obj, list):
        if all(scalar(v) for v in obj):
            return json.dumps(obj, ensure_ascii=False)
        rows = [f"{pad}  " + (json.dumps(v, ensure_ascii=False) if isinstance(v, list) and all(scalar(x) for x in v)
                              else dump_compact(v, indent + 1)) for v in obj]
        return "[\n" + ",\n".join(rows) + f"\n{pad}]"
    return json.dumps(obj, ensure_ascii=False)


class Writer:
    def __init__(self, out):
        self.out = out
        for d in GENERATED:
            shutil.rmtree(out / d, ignore_errors=True)

    def json(self, relpath, obj):
        self.bytes(relpath, dump(obj).encode("utf-8"))

    def compact(self, relpath, obj):
        """Like `json`, but every array of numbers (a path segment, a point) stays on one line."""
        self.bytes(relpath, (dump_compact(obj) + "\n").encode("utf-8"))

    def bytes(self, relpath, data):
        path = self.out / relpath
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_bytes(data)


# ---------------------------------------------------------------- scripts

def scripts_of(text):
    """ISO 15924 scripts of a text by Unicode block: Arabic blocks -> Arab, Latin letters and ASCII
    digits -> Latn. Punctuation and spaces count for neither; Arabic-Indic digits are Arab."""
    found = set()
    for ch in text:
        cp = ord(ch)
        if 0x0600 <= cp <= 0x06FF or 0x0750 <= cp <= 0x077F or 0x0870 <= cp <= 0x08FF \
                or 0xFB50 <= cp <= 0xFDFF or 0xFE70 <= cp <= 0xFEFF:
            found.add("Arab")
        elif ch.isascii() and ch.isalnum() or 0x00C0 <= cp <= 0x024F or 0x1E00 <= cp <= 0x1EFF:
            found.add("Latn")
    return sorted(found)


# ---------------------------------------------------------------- fonts

def font_source(key):
    name, src, _lic, _lic_src = FONTS[key]
    return src / name


def font_ref(key):
    return f"conformance/fonts/{FONTS[key][0]}"


def copyright_line(path):
    return TTFont(path)["name"].getDebugName(0).splitlines()[0].strip()


def gen_fonts(w):
    rows, licenses = [], {}
    for key, (name, src, lic, lic_src) in FONTS.items():
        data = (src / name).read_bytes()
        w.bytes(f"fonts/{name}", data)
        tt = TTFont(src / name)
        axes = ", ".join(f"`{a.axisTag}` {a.minValue:g}–{a.maxValue:g} ({a.defaultValue:g})" for a in tt["fvar"].axes) \
            if "fvar" in tt else "—"
        rows.append((key, name, hashlib.sha256(data).hexdigest(), lic, research_ref(src / name),
                     copyright_line(src / name), axes))
        if lic_src is not None:
            licenses[lic] = lic_src.read_bytes()
        else:
            # No local license file carries these fonts' copyright line: the OFL text of the same
            # directory, after the copyright lines read from the fonts' own `name` table (ID 0).
            owners = [k for k, v in FONTS.items() if v[2] == lic]
            head = "".join(f"{copyright_line(font_source(k))} ({FONTS[k][0]}, name ID 0)\n" for k in owners)
            licenses[lic] = (head + "\n").encode("utf-8") + NOTO_OFL_TEXT.read_bytes()
    for lic in sorted(licenses):
        w.bytes(f"fonts/{lic}", licenses[lic])
    lines = [
        "# خطوط اختبارات المطابقة",
        "",
        "نسخ حرفية من الأرشيف البحثي المحلي (للقراءة فقط)، بلا تنزيل. كل الخطوط مرخَّصة بترخيص SIL Open Font "
        "License 1.1، ونصوص الترخيص بجوارها. تحقق منها بـ`shasum -a 256 *.otf *.ttf`. ويولّد هذا الملف "
        "`conformance/generate.py`.",
        "",
        "| المفتاح | الملف | SHA-256 | المحاور (الافتراضي) | نص الترخيص | المصدر | حقوق النشر (`name` ID 0) |",
        "|---|---|---|---|---|---|---|",
    ]
    for key, name, digest, lic, src, owner, axes in rows:
        lines.append(f"| `{key}` | `{name}` | `{digest}` | {axes} | `{lic}` | `{src}` | {owner} |")
    lines += [
        "",
        "- `NotoSans-NotoSerif-OFL.txt`: الملف المحلي `Noto-LICENSE-OFL.txt` في مصدرهما لا يحمل سطر حقوق النشر، "
        "فكُتب قبله سطر حقوق النشر من جدول `name` في الخطين.",
        "- `research/archive/visual-geometry/sources/hyperglot/tests/Noto_Sans_Arabic/NotoSansArabic[wdth,wght].ttf` "
        "مطابق بايتًا ببايت لـ`NotoSansArabic.ttf` (البصمة نفسها)، فهو الخط المتغير نفسه ولم يُنسخ مرتين.",
        "- `RobotoFlex.subset.ttf` مجموعة جزئية (U+0020–U+007E) بكل محاورها، كما أعدّها مشروع resvg "
        "(`README.md` في مصدره)؛ فما خرج عنها من حروف يُرسم بـ`.notdef`.",
        "- **لا خط نستعليق محليًّا:** الأردية والفارسية في الحزمة بخط النسخ (Amiri وNoto وPlex العربي).",
        "",
    ]
    w.bytes("fonts/README.md", "\n".join(lines).encode("utf-8"))


# ---------------------------------------------------------------- Rust cross-check

class RustCheck:
    """The Rust implementation over the protocol, and the worst difference seen per tolerance class."""

    def __init__(self):
        cmd = os.environ.get("TASTIR_RUST_IMPL")
        if not cmd:
            subprocess.run(["cargo", "build", "-q", "--release", "--locked", "-p", "tastir-cli"], cwd=ROOT, check=True)
            cmd = str(ROOT / "target/release/tastir") + " conformance-impl"
        self.impl = Impl(cmd)
        self.worst = {}
        self.problems = []
        self.n = 0

    def compare(self, case_id, kind, inp, expected, tolerance):
        self.n += 1
        self.last = None
        resp = self.impl.ask({"id": case_id, "kind": kind, "input": inp}, 120)
        if "output" not in resp:
            self.problems.append((case_id, f"no output: {resp}"))
            return
        out = resp["output"]
        self.last = out
        for field, exp in expected.items():
            tol = tolerance.get(field, {}).get("value", 0)
            d = maxdiff(exp, out.get(field))
            key = (kind, tol)
            self.worst[key] = max(self.worst.get(key, 0.0), d)
            if d > tol:
                self.problems.append((case_id, f"{field}: oracle {exp!r}, Rust {out.get(field)!r} (difference {d:.3g} > {tol:g})"))

    def finish(self):
        self.impl.close()
        if self.problems:
            sys.exit(f"Rust cross-check FAILED for {len(self.problems)} comparisons, first: {self.problems[:5]}")
        rows = ", ".join(f"{k} (tolerance {t:g}): {d:.3g}" for (k, t), d in sorted(self.worst.items()))
        print(f"oracle vs Rust (tastir conformance-impl): {self.n} cases agree; worst difference per kind and tolerance: {rows}")


def maxdiff(a, b):
    """Largest numeric difference between two JSON values; inf when their shapes differ."""
    if a is None or b is None:
        return 0.0 if a is None and b is None else float("inf")
    if isinstance(a, (int, float)) and isinstance(b, (int, float)):
        return abs(a - b)
    if isinstance(a, list) and isinstance(b, list):
        if len(a) != len(b):
            return float("inf")
        return max((maxdiff(x, y) for x, y in zip(a, b)), default=0.0)
    if isinstance(a, dict) and isinstance(b, dict):
        if set(a) != set(b):
            return float("inf")
        return max((maxdiff(a[k], b[k]) for k in a), default=0.0)
    return 0.0 if a == b else float("inf")


# ---------------------------------------------------------------- measure-text (D1 + extended corpus)

TOL_MEASURE = {
    "value": 1e-6, "unit": "font-unit",
    "reason": "D1 measured a maximum difference of 4.5e-13 font units between Rust and HarfBuzz+fontTools; "
    "1e-6 leaves room for float noise and none for a real geometry difference",
}
TOL_VARIED = {
    "value": 1e-3, "unit": "font-unit",
    "reason": "at a non-default variation location the outline deltas are summed in f32 by the core (skrifa, "
    "drawing as HarfBuzz does, without FreeType's rounding to whole units) and in f64 by fontTools; the generator "
    "measured at most 3.4e-4 font units on this suite (5.4e-4 at wght 550 and wdth 80 while the tolerance was chosen, "
    "0 at the axis extremes). 1e-3 font units is 1.6e-5 px at 16 px",
}


def tol_for(variations):
    return TOL_VARIED if variations else TOL_MEASURE


def utf8_to_codepoint(text):
    """harfrust reports clusters as UTF-8 byte offsets; the scene and the oracle count code points."""
    m, off = {}, 0
    for i, ch in enumerate(text):
        m[off] = i
        off += len(ch.encode("utf-8"))
    return m


def text_input(key, text, absolute=False):
    """Case input for an instance: the repo-relative font, or the source font for the generator's own runs."""
    font, variations = INSTANCES[key]
    inp = {"font": str(font_source(font)) if absolute else font_ref(font), "text": text}
    if variations:
        inp["variations"] = variations
    return inp


def gen_measure_text(w, rust):
    corpus = json.loads((D1 / "corpus.json").read_text(encoding="utf-8"))
    native = {c["id"]: c for c in json.loads((D1 / "results/native.json").read_text(encoding="utf-8"))["cases"]}
    problems, worst, n = [], 0.0, 0
    for c in corpus["cases"]:
        abs_inp = {"font": str(FONT_SRC / c["font"]), "text": c["text"]}
        out = measure_text(abs_inp)
        d1 = native[c["id"]]
        m = utf8_to_codepoint(c["text"])
        d1_glyphs = [[g[0], m[g[1]], *g[2:]] for g in d1["glyphs"]]
        d_ink, d_ctl = maxdiff(out["ink"], d1["tight"]), maxdiff(out["control"], d1["control"])
        worst = max(worst, d_ink, d_ctl)
        if d1_glyphs != out["glyphs"] or d1["advance"] != out["advance"] or max(d_ink, d_ctl) > 1e-6:
            problems.append((c["id"], c["text"], c["font"]))
        case_id = f"mt-{c['id']}"
        tolerance = {"ink": TOL_MEASURE, "control": TOL_MEASURE}
        rust.compare(case_id, "measure-text", abs_inp, out, tolerance)
        w.json(f"cases/measure-text/{case_id}.json", {
            "id": case_id,
            "kind": "measure-text",
            "scripts": scripts_of(c["text"]),
            "source": f"research/decisive/d1-kernel-parity/corpus.json#{c['id']}",
            "input": {"font": f"conformance/fonts/{c['font']}", "text": c["text"]},
            "expected": out,
            "tolerance": tolerance,
            "annotations": {"cross_checked_against": "research/decisive/d1-kernel-parity/results/native.json (harfrust 0.16.2 + skrifa)"},
        })
        n += 1
    if problems:
        sys.exit(f"D1 cross-check FAILED for {len(problems)} cases, first: {problems[:5]}")
    print(f"measure-text (D1): {n} cases; oracle vs D1 Rust: glyphs and advance identical, worst ink/control difference {worst:.3g} font units")

    texts = json.loads(CORPUS.read_text(encoding="utf-8"))["texts"]
    n = 0
    for t in texts:
        keys = LA_INSTANCES if t["group"] == "la" else AR_INSTANCES
        for key in keys:
            out = measure_text(text_input(key, t["text"], absolute=True))
            tolerance = {"ink": tol_for(INSTANCES[key][1]), "control": tol_for(INSTANCES[key][1])}
            case_id = f"mt-{t['id']}-{key}"
            rust.compare(case_id, "measure-text", text_input(key, t["text"], absolute=True), out, tolerance)
            w.json(f"cases/measure-text/{case_id}.json", {
                "id": case_id,
                "kind": "measure-text",
                "scripts": scripts_of(t["text"]),
                "source": f"conformance/corpus/typeset.json#{t['id']}",
                "input": text_input(key, t["text"]),
                "expected": out,
                "tolerance": tolerance,
                "annotations": {"note": t["note"], "cross_checked_against": "tastir conformance-impl (Rust)"},
            })
            n += 1
    print(f"measure-text (extended corpus): {n} cases over {len(INSTANCES)} font instances")


# ---------------------------------------------------------------- glyph-bounds (D1 glyph_bounds)

GLYPH_EXCESS = 0.5  # font units: D1's threshold for "the control box exceeds the ink"
ARABIC_GLYPH_NAME = re.compile(r"^(uni(06|07|08|FB|FC|FD|FE)[0-9A-F]{2}|[A-Za-z]+ar)(\.|$)")


def gen_glyph_bounds(w, rust):
    """Single glyphs whose control box exceeds the ink by more than 0.5 font unit on some edge, from
    D1's glyph_bounds: the cases where a confusion of `control` with `ink` shows."""
    native = json.loads((D1 / "results/native.json").read_text(encoding="utf-8"))["glyph_bounds"]
    tol = {"ink": TOL_MEASURE, "control": TOL_MEASURE}
    counts = {}
    for key in ("plex_ar", "noto_ar"):
        name = FONTS[key][0]
        tt = TTFont(font_source(key))
        order = tt.getGlyphOrder()
        reverse = {}
        for cp, g in tt.getBestCmap().items():
            reverse.setdefault(g, []).append(cp)
        rows = [r for r in native[name] if r[1] is not None
                and max(abs(a - b) for a, b in zip(r[1], r[2])) > GLYPH_EXCESS]
        counts[key] = len(rows)
        for gid, d1_ink, d1_control in rows:
            gname = order[gid]
            cps = reverse.get(gname, [])
            scripts = scripts_of("".join(chr(c) for c in cps)) if cps else (["Arab"] if ARABIC_GLYPH_NAME.match(gname) else [])
            if scripts != ["Arab"]:
                sys.exit(f"glyph-bounds: cannot tell the script of glyph {gid} ({gname}) in {name}")
            abs_inp = {"font": str(font_source(key)), "glyph_id": gid}
            out = glyph_bounds(abs_inp)
            if maxdiff(out["ink"], d1_ink) > 1e-6 or maxdiff(out["control"], d1_control) > 1e-6:
                sys.exit(f"glyph-bounds: oracle and D1 Rust differ on glyph {gid} of {name}")
            case_id = f"gb-{key}-g{gid:04d}"
            rust.compare(case_id, "glyph-bounds", abs_inp, out, tol)
            w.json(f"cases/glyph-bounds/{case_id}.json", {
                "id": case_id,
                "kind": "glyph-bounds",
                "scripts": scripts,
                "source": f"research/decisive/d1-kernel-parity/results/native.json#glyph_bounds.{name}[{gid}]",
                "input": {"font": font_ref(key), "glyph_id": gid},
                "expected": out,
                "tolerance": tol,
                "annotations": {
                    "glyph_name": gname,
                    "codepoints": [f"U+{c:04X}" for c in sorted(cps)],
                    "control_exceeds_ink_by": round(max(abs(a - b) for a, b in zip(out["ink"], out["control"])), 6),
                    "cross_checked_against": "D1 native.json glyph_bounds and tastir conformance-impl (Rust)",
                },
            })
    if counts != {"plex_ar": 27, "noto_ar": 52}:
        sys.exit(f"glyph-bounds: expected 27 and 52 glyphs (D1), found {counts}")
    print(f"glyph-bounds: {sum(counts.values())} cases ({counts['plex_ar']} IBM Plex Sans Arabic, {counts['noto_ar']} Noto Sans Arabic)")


# ---------------------------------------------------------------- mark-split

MARK_AR_INSTANCES = ["plex_ar", "noto_ar", "noto_ar_w700", "amiri"]
MARK_LA_INSTANCES = ["plex_la", "noto_sans", "noto_serif", "source_sans", "amiri"]
MARK_LA_TEXTS = ["x024", "x027", "x028"]


def gen_mark_split(w, rust):
    corpus = json.loads(CORPUS.read_text(encoding="utf-8"))
    by_id = {t["id"]: t for t in corpus["texts"]}
    jobs = [(f"ar{k}", text, f"conformance/corpus/typeset.json#ink_corpora.ar-stacking[{k}]", MARK_AR_INSTANCES)
            for k, text in enumerate(corpus["ink_corpora"]["ar-stacking"])]
    jobs += [(tid, by_id[tid]["text"], f"conformance/corpus/typeset.json#{tid}", MARK_LA_INSTANCES) for tid in MARK_LA_TEXTS]
    n = 0
    for tag, text, source, keys in jobs:
        for key in keys:
            tol = {"base_ink": tol_for(INSTANCES[key][1]), "marks_ink": tol_for(INSTANCES[key][1])}
            abs_inp = text_input(key, text, absolute=True)
            out = mark_split(abs_inp)
            case_id = f"ms-{tag}-{key}"
            rust.compare(case_id, "mark-split", abs_inp, out, tol)
            w.json(f"cases/mark-split/{case_id}.json", {
                "id": case_id,
                "kind": "mark-split",
                "scripts": scripts_of(text),
                "source": source,
                "input": text_input(key, text),
                "expected": out,
                "tolerance": tol,
                "annotations": {"cross_checked_against": "tastir conformance-impl (Rust)"},
            })
            n += 1
    print(f"mark-split: {n} cases")


# ---------------------------------------------------------------- script-ink

INK_CORPUS_INSTANCES = {
    "ar-stacking": AR_INSTANCES,
    "fa": AR_INSTANCES,
    "ur": AR_INSTANCES,
    "la": LA_INSTANCES,
}
SCRIPT_INK_FIELDS = ("ink_ascent", "ink_descent", "arabic_body", "x_height", "cap_height")


def gen_script_ink(w, rust):
    corpora = json.loads(CORPUS.read_text(encoding="utf-8"))["ink_corpora"]
    n = 0
    for name, keys in INK_CORPUS_INSTANCES.items():
        texts = corpora[name]
        scripts = sorted({s for t in texts for s in scripts_of(t)})
        for key in keys:
            font, variations = INSTANCES[key]
            inp = {"font": font_ref(font), "texts": texts}
            abs_inp = {"font": str(font_source(font)), "texts": texts}
            if variations:
                inp["variations"] = abs_inp["variations"] = variations
            out = script_ink(abs_inp)
            tol = {f: tol_for(variations) for f in SCRIPT_INK_FIELDS}
            case_id = f"si-{name}-{key}"
            rust.compare(case_id, "script-ink", abs_inp, out, tol)
            w.json(f"cases/script-ink/{case_id}.json", {
                "id": case_id,
                "kind": "script-ink",
                "scripts": scripts,
                "source": f"conformance/corpus/typeset.json#ink_corpora.{name}",
                "input": inp,
                "expected": out,
                "tolerance": tol,
                "annotations": {
                    "methods": "corpus-ink/v1, arabic-body/v1, x-height/v1, cap-height/v1 "
                               "(crates/tastir-core/src/typeset/metrics.rs)",
                    "cross_checked_against": "tastir conformance-impl (Rust)",
                },
            })
            n += 1
    print(f"script-ink: {n} cases")


# ---------------------------------------------------------------- plan (PP.2, ADR-0017; PP.3, ADR-0018)

PLAN_CORPUS = ROOT / "conformance/corpus/plan.json"
TOL_PLAN = {
    "tokens": {
        "value": 1e-6, "unit": "token unit",
        "reason": "a planned size is a rounded scale step and a planned line height a whole number of rhythm steps, "
        "both exact; without a rhythm the line height is the unrounded sum of two ink extremes scaled to the size and "
        "the clearance, where the oracle (HarfBuzz + fontTools) and Rust differ by float noise (measured below 1e-10)",
    },
    "harmonization": {
        "value": 1e-9, "unit": "ratio",
        "reason": "a ratio of two ink measures in em; the measures agree to 1e-12 em between the oracle and Rust, "
        "the painted areas of ink-area/v2 included (exact areas by fontTools AreaPen and by Green's theorem on kurbo "
        "paths, less the overlaps, which both flatten by the same chord rule of ADR-0024)",
    },
    "facts": {
        "value": 1e-3, "unit": "font-unit",
        "reason": "the measured facts are ink extremes and areas in font units, and optical sizes in CSS px; at a "
        "non-default variation location (wght 700, an opsz the size gives) outline deltas are summed in f32 by the "
        "core and in f64 by fontTools, as for measure-text (1e-3 font units)",
    },
    "feasibility": {
        "value": 1e-6, "unit": "unit of each value",
        "reason": "line counts and steps are exact; the measures of line-length are character counts times shaped "
        "advances, and the safe minimum a sum of scaled ink extremes, where the two implementations differ by float noise",
    },
}

PLAN_FONT_KEYS = {name: key for key, (name, _src, _lic, _ls) in FONTS.items()}
PLAN_SCALE = {"unit": "css-px", "definition": {"method": "modular", "base": 16, "ratio": 1.25, "min_step": -2, "max_step": 4},
              "rounding": {"step": 1, "mode": "nearest"}}
PLAN_RHYTHM = {"unit": "css-px", "step": 4, "origin": 0}


def plan_font(fid, key, scripts, absolute):
    """An intent font for an instance: the repo-relative file (or the source file, for the generator's own
    runs), its fingerprint and its variation location."""
    font, variations = INSTANCES[key]
    path = font_source(font)
    f = {"id": fid, "family": key, "scripts": scripts, "file": str(path) if absolute else font_ref(font),
         "sha256": hashlib.sha256(path.read_bytes()).hexdigest()}
    if variations:
        f["variations"] = variations
    return f


def plan_intent(name, direction, scripts, fonts, roles, content, choices, constraints, absolute, profile="ui"):
    return {
        "format": "tastir.intent/0.1", "id": name, "profile": {"id": profile, "version": "0"}, "medium": "html",
        "direction": direction,
        "space": {"kind": "breakpoints", "unit": "css-px",
                  "entries": [{"id": "narrow", "inline_size": 320}, {"id": "wide", "inline_size": 1024}]},
        "scripts": scripts,
        "fonts": [plan_font(fid, key, sc, absolute) for fid, key, sc in fonts],
        "roles": roles, "content": content, "choices": choices, "constraints": constraints,
    }


def plan_text_intent(key, script, langs, paragraphs, heading_lines, rhythm, clearance, absolute, direction):
    """A one-script intent of the extended D1 corpus: a body set at step 0 of the scale with the paragraphs
    as its samples, and a heading at step 2 with short texts of the corpus."""
    role_samples = [{"role": "body", "lang": p["lang"], "text": p["text"]} for p in paragraphs]
    role_samples += [{"role": "heading", "lang": langs[0], "text": t} for t in heading_lines]
    choices = {"type_scale": PLAN_SCALE, "line_height": {"clearance": {"value": clearance, "unit": "css-px"}}}
    if rhythm:
        choices["rhythm"] = PLAN_RHYTHM
    return plan_intent(
        f"plan-{key}", direction, [{"script": script, "languages": langs}], [("text", key, [script])],
        [{"id": "body", "select": {"css": ["#body"]}, "type_step": 0},
         {"id": "heading", "select": {"css": ["#heading"]}, "type_step": 2}],
        role_samples, choices,
        [{"id": "text.no-collision", "kind": {"type": "no-ink-collision", "roles": ["body", "heading"]}},
         {"id": "body.three-lines", "kind": {"type": "max-lines", "roles": ["body"], "lines": 3,
                                             "inline_size": {"value": 320, "unit": "px"}}},
         {"id": "body.line-length", "kind": {"type": "line-length", "roles": ["body"], "min_chars": 30, "max_chars": 70}}],
        absolute)


def plan_cases(absolute, direction):
    """(name, scripts of the case, source, intent) of every plan case in one direction."""
    corpus = json.loads(PLAN_CORPUS.read_text(encoding="utf-8"))
    paras = corpus["paragraphs"]
    of = lambda *langs: [p for p in paras if p["lang"] in langs]  # noqa: E731
    out = []
    # The PP.1 examples, their fonts read from the suite.
    for name in ("ui-bilingual", "slides-bilingual", "editorial-bilingual", "slides-infeasible"):
        intent = json.loads((ROOT / f"examples/intent/{name}.intent.json").read_text(encoding="utf-8"))
        intent["direction"] = direction
        for f in intent["fonts"]:
            key = PLAN_FONT_KEYS[Path(f["file"]).name]
            f["file"] = str(font_source(key)) if absolute else font_ref(key)
        out.append((name, ["Arab", "Latn"], f"examples/intent/{name}.intent.json", intent))
    # One script, the extended D1 corpus, a font each.
    src = "conformance/corpus/plan.json"
    for key, rhythm, clearance in (("plex_ar", True, 1), ("noto_ar", True, 1), ("noto_ar_w700", True, 0.5), ("amiri", False, 0.5)):
        out.append((key, ["Arab"], src, plan_text_intent(key, "Arab", ["ar", "fa", "ur"], of("ar", "fa", "ur"),
                                                         corpus["lines"]["ar"][:3], rhythm, clearance, absolute, direction)))
    for key, rhythm, clearance in (("plex_la", True, 1), ("noto_sans", True, 1), ("noto_serif", False, 0.5), ("roboto_flex", True, 1)):
        out.append((key, ["Latn"], src, plan_text_intent(key, "Latn", ["en"], [dict(p, lang="en") for p in of("la")],
                                                         corpus["lines"]["la"][:3], rhythm, clearance, absolute, direction)))
    # The scale's aware rounding: steps that round to one size, steps outside the scale, and no clearance.
    out.append(("scale-edges", ["Arab"], src, plan_intent(
        "plan-scale-edges", direction, [{"script": "Arab", "languages": ["ar"]}], [("text", "plex_ar", ["Arab"])],
        [{"id": "body", "select": {"css": ["#body"]}, "type_step": 0},
         {"id": "note", "select": {"css": ["#note"]}, "type_step": 1},
         {"id": "big", "type_step": 7}, {"id": "tiny", "type_step": -4}],
        [{"role": "body", "lang": "ar", "text": p["text"]} for p in of("ar")[:2]]
        + [{"role": "body", "lang": "ar", "text": "حفظ\nإلغاء\u2029تسجيل الدخول"}],
        {"type_scale": {"unit": "css-px", "definition": {"method": "modular", "base": 12, "ratio": 1.05, "min_step": -2, "max_step": 3},
                        "rounding": {"step": 1, "mode": "nearest"}}, "rhythm": PLAN_RHYTHM},
        [{"id": "text.no-collision", "kind": {"type": "no-ink-collision", "roles": ["body", "note"]}},
         {"id": "body.three-lines", "kind": {"type": "max-lines", "roles": ["body"], "lines": 3,
                                             "inline_size": {"value": 240, "unit": "px"}}},
         {"id": "body.line-length", "kind": {"type": "line-length", "roles": ["body"], "min_chars": 10, "max_chars": 60}},
         {"id": "text.min-size", "kind": {"type": "min-font-size", "roles": ["note", "body"], "min": {"value": 11, "unit": "px"}}},
         {"id": "text.rhythm", "kind": {"type": "rhythm-multiple", "roles": ["body", "note"]}}],
        absolute)))
    # A bilingual harmonization on the ink height, the Latin text sized by its factor.
    out.append(("ink-height", ["Arab", "Latn"], src, plan_intent(
        "plan-ink-height", direction, [{"script": "Arab", "languages": ["ar"]}, {"script": "Latn", "languages": ["en"]}],
        [("arabic", "noto_ar", ["Arab"]), ("latin", "noto_sans", ["Latn"])],
        [{"id": "body", "select": {"css": ["#body"]}, "type_step": 0}],
        [{"role": "body", "lang": "ar", "text": of("ar")[5]["text"]}, {"role": "body", "lang": "en", "text": of("la")[2]["text"]}],
        {"type_scale": PLAN_SCALE, "rhythm": PLAN_RHYTHM, "line_height": {"clearance": {"value": 1, "unit": "css-px"}},
         "harmonization": {"primary_script": "Arab", "secondary_script": "Latn", "target": "ink-height"}},
        [{"id": "text.no-collision", "kind": {"type": "no-ink-collision", "roles": ["body"]}},
         {"id": "body.two-lines", "kind": {"type": "max-lines", "roles": ["body"], "lines": 2,
                                           "inline_size": {"value": 240, "unit": "px"}}}],
        absolute)))
    # The harmonized size of each role (ADR-0017 §8): the role's size times the factor, not rounded, and the
    # minimum font size held against it; Arabic first with Latin, Latin first with Arabic, a declared factor with
    # sizes in pt and rem, and a harmonization that is not planned.
    for name, primary, choices_h, mins, extra in PLAN_HARMONIZED:
        intent = plan_harmonized_intent(name, primary, choices_h, mins, extra, corpus, absolute, direction)
        out.append((name, [primary, "Latn" if primary == "Arab" else "Arab"], "conformance/generate.py (PLAN_HARMONIZED)",
                    intent))
    # The glyphs a font lacks and the texts the ink targets measure (ADR-0024).
    for name, fonts, choices_h, scripts_with_samples in PLAN_COVERAGE:
        intent = plan_coverage_intent(name, fonts, choices_h, scripts_with_samples, corpus, absolute, direction)
        out.append((name, ["Arab", "Latn"], "conformance/generate.py (PLAN_COVERAGE)", intent))
    # A safe line height in a font that sets less than half of the role's texts (ADR-0024): Noto Sans,
    # declared for Arabic, sets only the spaces, and the line height is not planned (no harmonization here,
    # so nothing else stops it first).
    out.append(("line-height-no-coverage", ["Arab"], "conformance/generate.py (PLAN_COVERAGE)", plan_intent(
        "plan-line-height-no-coverage", direction, [{"script": "Arab", "languages": ["ar"]}],
        [("text", "noto_sans", ["Arab"])],
        [{"id": "body", "select": {"css": ["#body"]}, "type_step": 0}],
        [{"role": "body", "lang": "ar", "text": of("ar")[0]["text"]}],
        {"type_scale": PLAN_SCALE, "rhythm": PLAN_RHYTHM, "line_height": {"clearance": {"value": 1, "unit": "css-px"}}},
        [{"id": "text.no-collision", "kind": {"type": "no-ink-collision", "roles": ["body"]}}],
        absolute)))
    # The limit on a sample's length (MR, PR.1): a label sample at MAX_SAMPLE_CHARS code points is measured, one
    # code point more is not, and what would measure it abstains with `sample-too-long` (its safe line height, the
    # ink-area harmonization over the samples, its line length), in Arabic and in Latin.
    for lang in ("ar", "la"):
        # `over-lh`: no harmonization, so the label's safe line height reaches the sample and abstains on it.
        for name, chars, harmonize in (("at", PLAN_SAMPLE_LIMIT, True), ("over", PLAN_SAMPLE_LIMIT + 1, True),
                                       ("over-lh", PLAN_SAMPLE_LIMIT + 1, False)):
            out.append((f"sample-{name}-{lang}", ["Arab", "Latn"], "conformance/generate.py (sample limit, MR PR.1)",
                        plan_sample_limit_intent(f"sample-{name}-{lang}", lang, chars, harmonize, corpus, absolute,
                                                 direction)))
    for name, key, grids, choices in PLAN_GEOMETRY:
        intent = plan_geometry_intent(name, key, grids, choices, absolute, direction)
        scripts = [intent["scripts"][0]["script"]]
        out.append((name, scripts, "conformance/generate.py (PLAN_GEOMETRY)", intent))
    return out


PLAN_SAMPLE_LIMIT = 4096  # tastir_core::plan::MAX_SAMPLE_CHARS, in code points


def plan_sample_limit_intent(name, lang, chars, harmonize, corpus, absolute, direction):
    """A bilingual intent whose `label` sample in `lang` is `chars` code points long, from the corpus paragraphs."""
    of = "ar" if lang == "ar" else "la"
    words = " ".join(p["text"] for p in corpus["paragraphs"] if p["lang"] == of)
    long = (words + " ") * (chars // len(words) + 2)
    long = long[:chars - 1] + ("ق" if lang == "ar" else "q")
    assert len(long) == chars
    para = {"ar": next(p for p in corpus["paragraphs"] if p["lang"] == "ar")["text"],
            "en": next(p for p in corpus["paragraphs"] if p["lang"] == "la")["text"]}
    long_lang = "ar" if lang == "ar" else "en"
    short = {"ar": "حفظ", "en": "Save"}
    content = [{"role": "body", "lang": "ar", "text": para["ar"]}, {"role": "body", "lang": "en", "text": para["en"]},
               {"role": "label", "lang": long_lang, "text": long},
               {"role": "label", "lang": "en" if long_lang == "ar" else "ar", "text": short["en" if long_lang == "ar" else "ar"]}]
    return plan_intent(
        f"plan-{name}", direction, [{"script": "Arab", "languages": ["ar"]}, {"script": "Latn", "languages": ["en"]}],
        [("arabic", "noto_ar", ["Arab"]), ("latin", "noto_sans", ["Latn"])],
        [{"id": "body", "select": {"css": ["#body"]}, "type_step": 0},
         {"id": "label", "select": {"css": ["#label"]}, "type_step": -1}],
        content,
        {"type_scale": PLAN_SCALE, "rhythm": PLAN_RHYTHM, "line_height": {"clearance": {"value": 1, "unit": "css-px"}},
         **({"harmonization": {"primary_script": "Arab", "secondary_script": "Latn", "target": "ink-area"}}
            if harmonize else {})},
        [{"id": "text.no-collision", "kind": {"type": "no-ink-collision", "roles": ["body", "label"]}},
         {"id": "label.line-length", "kind": {"type": "line-length", "roles": ["label"], "max_chars": 40}}],
        absolute)


# The harmonized-size cases: (name, primary script, the harmonization's choices, the min-font-size limit in px,
# roles beside body (16 px), label (13 px) and heading (25 px), all at steps of PLAN_SCALE).
PLAN_HARMONIZED = [
    # Latin at the ink-area factor of Noto Sans against Noto Sans Arabic (0.939, ink-area/v2): the label's 13 px
    # meets the minimum, its Latin text (12.20 px) does not.
    ("harmonized-min", "Arab", {"target": "ink-area"}, 13, []),
    # The mirror pairing: Arabic set at the factor of a Latin-first page (1.065); the label's Arabic (13.85 px)
    # is below 15 px.
    ("harmonized-min-la", "Latn", {"target": "ink-area"}, 15, []),
    # A declared factor; a size declared in pt (the minimum in px converts) and one in rem (it does not), and a
    # step outside the scale (no size, so no harmonized size).
    ("harmonized-declared", "Arab", {"target": "ink-area", "factor": 0.6}, 9,
     [{"id": "caption", "select": {"css": ["#caption"]}, "font_size": {"value": 12, "unit": "pt"}},
      {"id": "badge", "select": {"css": ["#badge"]}, "font_size": {"value": 1, "unit": "rem"}},
      {"id": "huge", "type_step": 9}]),
    # A harmonization without its target is not planned: no harmonized size, and its minimum abstains.
    ("harmonized-unplanned", "Arab", {}, 12, []),
]


def plan_harmonized_intent(name, primary, choices_h, mins, extra, corpus, absolute, direction):
    secondary = "Latn" if primary == "Arab" else "Arab"
    lang = {"Arab": "ar", "Latn": "en"}
    para = {"Arab": next(p for p in corpus["paragraphs"] if p["lang"] == "ar")["text"],
            "Latn": next(p for p in corpus["paragraphs"] if p["lang"] == "la")["text"]}
    words = {"Arab": ("حفظ", "إعدادات الحساب"), "Latn": ("Save", "Account settings")}
    roles = [{"id": "body", "select": {"css": ["#body"]}, "type_step": 0},
             {"id": "label", "select": {"css": ["#label"]}, "type_step": -1},
             {"id": "heading", "select": {"css": ["#heading"]}, "type_step": 2}] + extra
    content = []
    for sc in (primary, secondary):
        content += [{"role": "body", "lang": lang[sc], "text": para[sc]},
                    {"role": "label", "lang": lang[sc], "text": words[sc][0]},
                    {"role": "heading", "lang": lang[sc], "text": words[sc][1]}]
    sized = [r["id"] for r in roles]
    return plan_intent(
        f"plan-{name}", direction,
        [{"script": primary, "languages": [lang[primary]]}, {"script": secondary, "languages": [lang[secondary]]}],
        [("first", "noto_ar" if primary == "Arab" else "noto_sans", [primary]),
         ("second", "noto_sans" if primary == "Arab" else "noto_ar", [secondary])],
        roles, content,
        {"type_scale": PLAN_SCALE, "rhythm": PLAN_RHYTHM, "line_height": {"clearance": {"value": 1, "unit": "css-px"}},
         "harmonization": {"primary_script": primary, "secondary_script": secondary, **choices_h}},
        [{"id": "text.min-size", "kind": {"type": "min-font-size", "roles": sized, "min": {"value": mins, "unit": "px"}}},
         {"id": "text.no-collision", "kind": {"type": "no-ink-collision", "roles": ["body"]}}],
        absolute)


# The coverage cases (ADR-0024): (name, the Arabic and the Latin font instance, the harmonization's choices
# beside its scripts, the scripts that have samples). Glyph 0 (.notdef) is left out of every planning measure;
# the ink targets need the font to set at least half of the measured advance, and the plan says how much it
# sets when it lacks a character.
PLAN_COVERAGE = [
    # The Roboto Flex subset lacks 16 characters of the Latin corpus (13 % of its advance): planned, with
    # `coverage.Latn`; and on the ink height.
    ("harmonized-coverage", ("noto_ar", "roboto_flex"), {"target": "ink-area"}, ("Arab", "Latn")),
    ("ink-height-coverage", ("noto_ar", "roboto_flex"), {"target": "ink-height"}, ("Arab", "Latn")),
    # Noto Sans has no Arabic letter: declared for Arabic, it sets 3 % of the Arabic advance (its spaces), and
    # the harmonization is not planned.
    ("harmonized-no-coverage", ("noto_sans", "noto_sans"), {"target": "ink-area"}, ("Arab", "Latn")),
    # `corpus: samples`: the samples alone; and with no Latin sample, nothing to measure in Latin.
    ("harmonized-samples", ("noto_ar", "noto_sans"), {"target": "ink-area", "corpus": "samples"}, ("Arab", "Latn")),
    ("harmonized-samples-none", ("noto_ar", "noto_sans"), {"target": "ink-area", "corpus": "samples"}, ("Arab",)),
    # The declared default, written out.
    ("harmonized-corpus-declared", ("noto_ar", "noto_sans"), {"target": "ink-area", "corpus": "corpus-and-samples"},
     ("Arab", "Latn")),
]


def plan_coverage_intent(name, fonts, choices_h, scripts_with_samples, corpus, absolute, direction):
    lang = {"Arab": "ar", "Latn": "en"}
    para = {"Arab": next(p for p in corpus["paragraphs"] if p["lang"] == "ar")["text"],
            "Latn": next(p for p in corpus["paragraphs"] if p["lang"] == "la")["text"]}
    words = {"Arab": ("حفظ", "إعدادات الحساب"), "Latn": ("Save", "Account settings")}
    roles = [{"id": "body", "select": {"css": ["#body"]}, "type_step": 0},
             {"id": "heading", "select": {"css": ["#heading"]}, "type_step": 2}]
    content = []
    for sc in scripts_with_samples:
        content += [{"role": "body", "lang": lang[sc], "text": para[sc]},
                    {"role": "heading", "lang": lang[sc], "text": words[sc][1]}]
    return plan_intent(
        f"plan-{name}", direction,
        [{"script": "Arab", "languages": ["ar"]}, {"script": "Latn", "languages": ["en"]}],
        [("arabic", fonts[0], ["Arab"]), ("latin", fonts[1], ["Latn"])],
        roles, content,
        {"type_scale": PLAN_SCALE, "rhythm": PLAN_RHYTHM, "line_height": {"clearance": {"value": 1, "unit": "css-px"}},
         "harmonization": {"primary_script": "Arab", "secondary_script": "Latn", **choices_h}},
        [{"id": "text.no-collision", "kind": {"type": "no-ink-collision", "roles": ["body", "heading"]}}],
        absolute)


# The geometry cases (PP.3, ADR-0018): per case, the grid of each breakpoint (320 and 1024 px) with
# the parts it leaves out, and the choices beside the base unit it starts from. `None` removes it.
PLAN_GEOMETRY = [
    # (name, font instance, grids {entry: parts}, other choices)
    # The column width left out; the rhythm and the spacing scale from the base unit.
    ("grid-width", "plex_ar", {"narrow": {"columns": 4, "gutter": 16, "margin_inline_start": 16, "margin_inline_end": 16},
                               "wide": {"columns": 12, "gutter": 24, "margin_inline_start": 44, "margin_inline_end": 44}}, {}),
    # A margin left out, each side in turn, so the margins differ.
    ("grid-margins", "noto_ar", {"narrow": {"columns": 4, "column_width": 60, "gutter": 16, "margin_inline_start": 24},
                                 "wide": {"columns": 12, "column_width": 60, "gutter": 20, "margin_inline_end": 40}}, {}),
    # The number of columns left out, and the gutter.
    ("grid-columns-gutter", "amiri", {"narrow": {"column_width": 60, "gutter": 16, "margin_inline_start": 16, "margin_inline_end": 16},
                                      "wide": {"columns": 12, "column_width": 56, "margin_inline_start": 44, "margin_inline_end": 44}},
     {"base_unit": {"value": 8, "unit": "css-px"}}),
    # No whole number of pixels, and no whole number of columns.
    ("grid-not-integer", "plex_ar", {"narrow": {"columns": 5, "gutter": 16, "margin_inline_start": 16, "margin_inline_end": 16},
                                     "wide": {"column_width": 70, "gutter": 24, "margin_inline_start": 48, "margin_inline_end": 48}}, {}),
    # The declared parts do not fit: gutters wider than the page, and a negative margin.
    ("grid-no-fit", "noto_ar", {"narrow": {"columns": 12, "gutter": 40, "margin_inline_start": 16, "margin_inline_end": 16},
                                "wide": {"columns": 4, "column_width": 300, "gutter": 24, "margin_inline_start": 48}}, {}),
    # Two parts left out, the gutter of one column, and a rhythm and spacing declared in part,
    # which the base unit does not complete.
    ("grid-missing", "amiri", {"narrow": {"columns": 4, "gutter": 16},
                               "wide": {"columns": 1, "column_width": 928, "margin_inline_start": 48, "margin_inline_end": 48}},
     {"rhythm": {"unit": "css-px", "origin": 0}, "spacing": {"unit": "css-px", "multiples": [1, 2]}}),
    # A declared fraction in a grid to solve, and in a grid that adds up.
    ("grid-fraction", "plex_ar", {"narrow": {"columns": 4, "gutter": 6.5, "margin_inline_start": 16, "margin_inline_end": 16},
                                  "wide": {"columns": 2, "column_width": 460.5, "gutter": 7, "margin_inline_start": 48,
                                           "margin_inline_end": 48}}, {}),
    # An entry's own grid counts even when it declares nothing (the default grid does not fill it
    # in), and a part written `null` is a part left out.
    ("grid-empty-and-null", "amiri", {}, {
        "grid": {"unit": "css-px", "columns": 4, "gutter": 16, "margin_inline_start": 16, "margin_inline_end": 16},
        "grids": {"narrow": {},
                  "wide": {"unit": "css-px", "columns": 12, "column_width": None, "gutter": 24,
                           "margin_inline_start": 44, "margin_inline_end": 44}}}),
    # A base unit wider than every container: no spacing scale.
    ("base-too-wide", "noto_ar", {}, {"base_unit": {"value": 1100, "unit": "css-px"}}),
    ("grid-width-la", "plex_la", {"narrow": {"columns": 4, "gutter": 16, "margin_inline_start": 16, "margin_inline_end": 16},
                                  "wide": {"columns": 12, "gutter": 24, "margin_inline_start": 44, "margin_inline_end": 44}}, {}),
    ("grid-columns-gutter-la", "noto_sans", {"narrow": {"column_width": 60, "gutter": 16, "margin_inline_start": 16, "margin_inline_end": 16},
                                             "wide": {"columns": 12, "column_width": 56, "margin_inline_start": 44, "margin_inline_end": 44}}, {}),
    ("grid-not-integer-la", "noto_serif", {"narrow": {"columns": 5, "gutter": 16, "margin_inline_start": 16, "margin_inline_end": 16},
                                           "wide": {"columns": 4, "column_width": 300, "gutter": 24, "margin_inline_start": 48}}, {}),
    # A base unit so small the scale would hold more values than the method writes.
    ("base-too-small-la", "plex_la", {}, {"base_unit": {"value": 0.2, "unit": "css-px"}}),
]


def plan_geometry_intent(name, key, grids, choices, absolute, direction):
    corpus = json.loads(PLAN_CORPUS.read_text(encoding="utf-8"))
    latin = key in ("plex_la", "noto_sans", "noto_serif", "roboto_flex")
    script, lang, of = ("Latn", "en", "la") if latin else ("Arab", "ar", "ar")
    paras = [p for p in corpus["paragraphs"] if p["lang"] == of]
    all_choices = {"type_scale": PLAN_SCALE, "base_unit": {"value": 4, "unit": "css-px"},
                   "line_height": {"clearance": {"value": 1, "unit": "css-px"}},
                   "grids": {e: {"unit": "css-px", **g} for e, g in grids.items()}, **choices}
    return plan_intent(
        f"plan-{name}", direction, [{"script": script, "languages": [lang]}], [("text", key, [script])],
        [{"id": "body", "select": {"css": ["#body"]}, "type_step": 0},
         {"id": "heading", "select": {"css": ["#heading"]}, "type_step": 2}],
        [{"role": "body", "lang": lang, "text": p["text"]} for p in paras[:2]]
        + [{"role": "heading", "lang": lang, "text": corpus["lines"][of][0]}],
        all_choices,
        [{"id": "grid.whole", "kind": {"type": "integer-grid"}},
         {"id": "text.rhythm", "kind": {"type": "rhythm-multiple", "roles": ["body", "heading"]}},
         {"id": "text.no-collision", "kind": {"type": "no-ink-collision", "roles": ["body", "heading"]}},
         {"id": "body.line-length", "kind": {"type": "line-length", "roles": ["body"], "min_chars": 30, "max_chars": 75}}],
        # The slides profile declares no spacing scale, so it comes from the base unit.
        absolute, profile="slides")


def gen_plan(w, rust):
    profiles = {}
    for pid in ("ui", "slides", "editorial"):
        doc = json.loads((ROOT / f"examples/profiles/{pid}.profile.json").read_text(encoding="utf-8"))
        profiles[pid] = doc
        w.json(f"documents/plan-{pid}.profile.json", doc)
    worst = {}
    n = 0
    for direction in ("ltr", "rtl"):
        rows = zip(plan_cases(True, direction), plan_cases(False, direction))
        for (name, scripts, source, abs_intent), (_n, _s, _src, intent) in rows:
            pid = intent["profile"]["id"]
            expected = oracle_plan({"intent": abs_intent, "profile": profiles[pid]})
            case_id = f"pl-{name}-{direction}"
            rust.compare(case_id, "plan", {"intent": abs_intent, "profile": profiles[pid]}, expected, TOL_PLAN)
            out = rust.last
            for field in TOL_PLAN:
                worst[field] = max(worst.get(field, 0.0), maxdiff(expected[field], out.get(field)) if out else 0.0)
            annotations = {
                "direction": direction,
                "methods": "type-scale.role-size/1, line-height.ink-collision-free/1, harmonization.ink-match/1, "
                           "line-length.estimate/1, line-count.estimate/1 (ADR-0017); harmonization.secondary-size/1, "
                           "min-font-size.harmonized/1 (ADR-0017 §8); grid.integer-solve/1, "
                           "rhythm.from-base-unit/1, spacing.from-base-unit/1 (ADR-0018); crates/tastir-core/src/plan",
                "cross_checked_against": "tastir conformance-impl (Rust)",
            }
            if direction == "rtl":
                annotations["mirror_of"] = f"pl-{name}-ltr"
            w.json(f"cases/plan/{case_id}.json", {
                "id": case_id,
                "kind": "plan",
                "scripts": scripts,
                "source": source,
                "input": {"intent": intent, "profile": {"$ref": f"conformance/documents/plan-{pid}.profile.json"}},
                "expected": expected,
                "tolerance": TOL_PLAN,
                "annotations": annotations,
            })
            n += 1
    print(f"plan: {n} cases; worst oracle-Rust difference per field: "
          + ", ".join(f"{k} {v:.3g}" for k, v in sorted(worst.items())))


# ---- the most columns a grid may have -------------------------------------------------------------------
#
# Columns of 1 px left to be counted, in a container of 4096 px and in one of 4097: the first is planned, and
# the second is infeasible (`above-maximum`, against 4096), since a contract may not hold it. An implementation
# without the limit plans both.

def gen_plan_column_limit(w, rust):
    profile = json.loads((ROOT / "examples/profiles/slides.profile.json").read_text(encoding="utf-8"))
    part = {"column_width": 1, "gutter": 0, "margin_inline_start": 0, "margin_inline_end": 0}

    def intent(absolute, direction):
        doc = plan_geometry_intent("grid-most-columns", "plex_ar", {"narrow": part, "wide": part},
                                   {"base_unit": {"value": 16, "unit": "css-px"}}, absolute, direction)
        doc["space"]["entries"] = [{"id": "narrow", "inline_size": 4096}, {"id": "wide", "inline_size": 4097}]
        return doc

    for direction in ("ltr", "rtl"):
        given = {"intent": intent(True, direction), "profile": profile}
        expected = oracle_plan(given)
        if sorted(expected["grids"]) != ["narrow"] or expected["grids"]["narrow"][2] != 4096:
            sys.exit(f"grid-most-columns: the oracle planned {expected['grids']}")
        case_id = f"pl-grid-most-columns-{direction}"
        rust.compare(case_id, "plan", given, expected, TOL_PLAN)
        annotations = {"direction": direction, "methods": "grid.integer-solve/1 (ADR-0018); crates/tastir-core/src/plan",
                       "cross_checked_against": "tastir conformance-impl (Rust)"}
        if direction == "rtl":
            annotations["mirror_of"] = "pl-grid-most-columns-ltr"
        w.json(f"cases/plan/{case_id}.json", {
            "id": case_id,
            "kind": "plan",
            "scripts": ["Arab"],
            "source": "conformance/generate.py#gen_plan_column_limit (constructed)",
            "input": {"intent": intent(False, direction),
                      "profile": {"$ref": "conformance/documents/plan-slides.profile.json"}},
            "expected": expected,
            "tolerance": TOL_PLAN,
            "annotations": annotations,
        })
    print("plan (the most columns of a grid): 2 cases")


# ---------------------------------------------------------------- ink-prediction (D2)

TOL_INK = {
    "value": 0.75, "unit": "css-px",
    "reason": "D2 observed a maximum edge error of 0.62 px and a 95th percentile of 0.55 px between the analytic "
    "prediction and the Chromium raster (macOS, Chromium 159, device pixel ratio 4, threshold luminance 128)",
}
THRESH = 128  # luminance < 128, as in D2 analyze.py


def measured_ink(img, box, dpr):
    """Ink edges in CSS px measured on the raster (D2 analyze.py): pixel i covers [i, i+1)."""
    l, t, r, b = box
    pad = 4
    x0, y0 = int(np.floor((l - pad) * dpr)), int(np.floor((t - pad) * dpr))
    x1, y1 = int(np.ceil((r + pad) * dpr)), int(np.ceil((b + pad) * dpr))
    ys, xs = np.nonzero(img[y0:y1, x0:x1] < THRESH)
    return [(x0 + xs.min()) / dpr, (y0 + ys.min()) / dpr, (x0 + xs.max() + 1) / dpr, (y0 + ys.max() + 1) / dpr]


def gen_ink_prediction(w):
    probe = json.loads((D2 / "results/probe.json").read_text(encoding="utf-8"))
    dpr = probe["dpr"]
    img = np.asarray(Image.open(D2 / "results/page@4x.png").convert("L"))
    files = {"plex_ar": FONT_FILES[0], "noto_ar": FONT_FILES[1], "plex_la": FONT_FILES[2]}
    for btn in probe["buttons"]:
        key, size, _ = btn["id"].rsplit("-", 2)
        font_path = f"conformance/fonts/{files[key]}"
        case_id = f"ip-{btn['id']}"
        w.json(f"cases/ink-prediction/{case_id}.json", {
            "id": case_id,
            "kind": "ink-prediction",
            "scripts": scripts_of(btn["text"]),
            "source": f"research/decisive/d2-arabic-ink-in-browser/results/probe.json#{btn['id']} + page@4x.png",
            "input": {
                "font": font_path,
                "text": btn["text"],
                "font_size": int(size),
                "units_per_em": load_font(str(FONT_SRC / files[key])).units_per_em,
                "origin": {"x": btn["run"][0], "y": btn["baseline"]},
            },
            "expected": {"ink": measured_ink(img, btn["box"], dpr)},
            "tolerance": {"ink": TOL_INK},
            "annotations": {
                "button_box": btn["box"],
                "chromium": probe["chromium"],
                "device_pixel_ratio": dpr,
                "ink_threshold_luminance": THRESH,
            },
        })
    print(f"ink-prediction: {len(probe['buttons'])} cases")


# ---------------------------------------------------------------- outline-moments (P1.3)

MOMENTS_FIELDS = {
    "area": ("em2", "the signed area"),
    "centroid": ("em", "the centre of mass"),
    "covariance": ("em2", "the second central moments divided by the area"),
}
EXACT_TOLERANCE = 1e-12  # the generator's own check of the oracle against exact rational arithmetic


def tol_moments(field):
    unit, what = MOMENTS_FIELDS[field]
    return {
        "value": 1e-9, "unit": unit,
        "reason": f"{what}, in em. The generator checks the oracle (fontTools MomentsPen, sympy closed forms) against "
        f"exact rational arithmetic on every case and requires a difference below {EXACT_TOLERANCE:g}; the Rust core "
        "integrates the same Green's-theorem integrals by a different derivation. Both are exact up to double "
        "rounding, so 1e-9 leaves three orders of magnitude of margin and still means 3e-8 px at 32 px.",
    }


class SegmentPen(BasePen):
    """Explicit segments: BasePen decomposes TrueType's implied on-curve points into plain quadratics."""

    def __init__(self):
        super().__init__(None)
        self.path = []

    @staticmethod
    def _n(v):
        v = float(v)
        return int(v) if v.is_integer() else v

    def _moveTo(self, p):
        self.path.append(["M", self._n(p[0]), self._n(p[1])])

    def _lineTo(self, p):
        self.path.append(["L", self._n(p[0]), self._n(p[1])])

    def _qCurveToOne(self, p1, p2):
        self.path.append(["Q", *(self._n(v) for v in (*p1, *p2))])

    def _curveToOne(self, p1, p2, p3):
        self.path.append(["C", *(self._n(v) for v in (*p1, *p2, *p3))])

    def _closePath(self):
        self.path.append(["Z"])

    def _endPath(self):
        pass  # an open contour: closed implicitly by the consumer, as a fill does


def shaped_path(font, text):
    """The outlines of `text` shaped by HarfBuzz, each glyph moved to its pen position (advance plus
    offset), as explicit segments in font units, y up. Also returns the glyph ids."""
    rec, x, gids = DecomposingRecordingPen(font.glyph_set), 0, []  # composite glyphs are flattened to outlines
    for gid, _cluster, x_advance, _y_advance, x_offset, y_offset in font.shape(text):
        assert gid != 0, f".notdef for {text!r}: the font does not cover it"
        font.glyph_set[font.order[gid]].draw(TransformPen(rec, (1, 0, 0, 1, x + x_offset, y_offset)))
        x += x_advance
        gids.append(gid)
    pen = SegmentPen()
    rec.replay(pen)
    return pen.path, gids


def exact_moments(path, upem):
    """The same output as the oracle, in exact rational arithmetic (Python Fractions): a third
    implementation, used only to check the oracle while generating."""
    F = Fraction

    def mul(a, b):
        out = [F(0)] * (len(a) + len(b) - 1)
        for i, x in enumerate(a):
            for j, y in enumerate(b):
                out[i + j] += x * y
        return out

    def power(ctrl):  # Bernstein control values -> power basis, degree <= 3
        p = [F(c) for c in ctrl]
        if len(p) == 2:
            return [p[0], p[1] - p[0]]
        if len(p) == 3:
            return [p[0], 2 * (p[1] - p[0]), p[0] - 2 * p[1] + p[2]]
        return [p[0], 3 * (p[1] - p[0]), 3 * (p[0] - 2 * p[1] + p[2]), -p[0] + 3 * p[1] - 3 * p[2] + p[3]]

    def deriv(a):
        return [k * c for k, c in enumerate(a)][1:] or [F(0)]

    def integral(a):
        return sum(c / (k + 1) for k, c in enumerate(a))

    acc = dict(a=F(0), mx=F(0), my=F(0), sxx=F(0), syy=F(0), sxy=F(0))

    def add(xs, ys):
        x, y = power(xs), power(ys)
        dx, dy = deriv(x), deriv(y)
        x2, y2 = mul(x, x), mul(y, y)
        acc["a"] += integral(mul(x, dy))
        acc["mx"] += integral(mul(x2, dy)) / 2
        acc["my"] -= integral(mul(y2, dx)) / 2
        acc["sxx"] += integral(mul(mul(x2, x), dy)) / 3
        acc["syy"] -= integral(mul(mul(y2, y), dx)) / 3
        acc["sxy"] += integral(mul(mul(x2, y), dy)) / 2

    start = cur = None

    def close():
        if cur is not None and cur != start:
            add([cur[0], start[0]], [cur[1], start[1]])

    for seg in path:
        tag, n = seg[0], seg[1:]
        if tag == "M":
            close()
            start = cur = (F(n[0]), F(n[1]))
        elif tag == "Z":
            close()
            cur = None
        else:
            pts = [cur] + [(F(n[i]), F(n[i + 1])) for i in range(0, len(n), 2)]
            add([p[0] for p in pts], [p[1] for p in pts])
            cur = pts[-1]
    close()
    pts = [(seg[i], seg[i + 1]) for seg in path if seg[0] != "Z" for i in range(1, len(seg), 2)]
    diagonal = hypot(max(p[0] for p in pts) - min(p[0] for p in pts), max(p[1] for p in pts) - min(p[1] for p in pts))
    a = acc["a"]
    em2 = F(upem) ** 2
    if not abs(float(a)) > DEGENERATE_AREA * diagonal * diagonal:
        return {"area": float(a / em2), "centroid": None, "covariance": None}
    mx, my = acc["mx"] / a, acc["my"] / a
    return {
        "area": float(a / em2),
        "centroid": [float(mx / upem), float(my / upem)],
        "covariance": [float((acc["sxx"] / a - mx * mx) / em2), float((acc["syy"] / a - my * my) / em2),
                       float((acc["sxy"] / a - mx * my) / em2)],
    }


def moments_difference(a, b):
    """Largest absolute difference between two outline-moments outputs (inf when one is null and not the other)."""
    worst = abs(a["area"] - b["area"])
    for k in ("centroid", "covariance"):
        if (a[k] is None) != (b[k] is None):
            return float("inf")
        if a[k] is not None:
            worst = max(worst, *(abs(x - y) for x, y in zip(a[k], b[k])))
    return worst


# Hand-made paths with values known on paper (font units, a 1000-unit em). `closed` gives the value
# the oracle must reproduce: (area, centroid, [xx, yy, xy]) in font units, None for a path of zero area.
def _poly(*pts):
    return [["M", *pts[0]], *[["L", *p] for p in pts[1:]], ["Z"]]


def _circle(cx, cy, r):
    k = 0.5522847498307936 * r  # the standard four-cubic circle
    return [["M", cx + r, cy], ["C", cx + r, cy + k, cx + k, cy + r, cx, cy + r],
            ["C", cx - k, cy + r, cx - r, cy + k, cx - r, cy], ["C", cx - r, cy - k, cx - k, cy - r, cx, cy - r],
            ["C", cx + k, cy - r, cx + r, cy - k, cx + r, cy], ["Z"]]


SYNTHETIC = [
    # name, description, path, closed form
    ("square", "an axis-aligned square, counter-clockwise: A = s², centre at the middle, xx = yy = s²/12, xy = 0",
     _poly((100, 200), (500, 200), (500, 600), (100, 600)),
     (160000, (300, 400), (160000 / 12, 160000 / 12, 0))),
    ("rectangle-clockwise", "a rectangle drawn clockwise (the TrueType winding): the area is negative, the centroid "
     "and the covariance are those of the same rectangle drawn the other way",
     _poly((100, 100), (100, 300), (700, 300), (700, 100)),
     (-120000, (400, 200), (600 ** 2 / 12, 200 ** 2 / 12, 0))),
    ("right-triangle", "a right triangle with legs b = 600 and h = 300: A = bh/2, centroid (b/3, h/3), xx = b²/18, "
     "yy = h²/18, xy = -bh/36",
     _poly((0, 0), (600, 0), (0, 300)),
     (90000, (200, 100), (600 ** 2 / 18, 300 ** 2 / 18, -600 * 300 / 36))),
    ("parabolic-segment", "one quadratic from (0,0) through the control point (500,1000) to (1000,0), closed by its "
     "chord: Archimedes gives A = 2/3 of the control triangle (clockwise, so negative); centroid (500, 400), "
     "xx = 1/5·500², yy = 12/175·500², xy = 0 (the parabola y = 500·(1 - ((x-500)/500)²))",
     [["M", 0, 0], ["Q", 500, 1000, 1000, 0], ["Z"]],
     (-(2 / 3) * 500000, (500, 200), (0.2 * 500 ** 2, 12 / 175 * 500 ** 2, 0))),
    ("square-with-hole", "a 1000 x 1000 square with a 400 x 400 hole drawn against its winding (A = 840000), as in "
     "the counter of a letter",
     _poly((0, 0), (1000, 0), (1000, 1000), (0, 1000)) + _poly((300, 300), (300, 700), (700, 700), (700, 300)),
     (840000, (500, 500), ((1000 ** 4 - 400 ** 4) / 12 / 840000, (1000 ** 4 - 400 ** 4) / 12 / 840000, 0))),
    ("circle-four-cubics", "a circle of radius 300 as four cubics (the usual 0.5523 constant): within 4e-4 of the true "
     "circle's area π r² and 1e-3 of its xx = r²/4; the centroid is its centre",
     _circle(500, 350, 300), None),
    ("open-contour-triangle", "a triangle with no closing Z: it is closed implicitly by a line back to its start, as "
     "every fill does; the same values as the closed triangle (0,0) (400,0) (400,400)",
     [["M", 0, 0], ["L", 400, 0], ["L", 400, 400]],
     (80000, (800 / 3, 400 / 3), (400 ** 2 / 18, 400 ** 2 / 18, 400 * 400 / 36))),
    ("collinear-zero-area", "three collinear points: a path of zero area has no centroid and no covariance (null), "
     "never a point at the origin",
     _poly((0, 0), (300, 150), (600, 300)), (0, None, None)),
    ("bowtie-cancelling-lobes", "two triangles of equal area and opposite winding (a bowtie): the signed areas cancel "
     "to zero, so there is no centroid (null) even though the shape is not empty",
     _poly((0, 0), (600, 600), (600, 0), (0, 600)), (0, None, None)),
]


def check_closed_form(name, out, closed, upem):
    if closed is None:
        # The circle: close to the true one.
        r = 300
        assert abs(out["area"] * upem ** 2 / (pi * r * r) - 1) < 4e-4, name
        assert abs(out["covariance"][0] * upem ** 2 / (r * r / 4) - 1) < 1e-3, name
        assert max(abs(out["centroid"][0] * upem - 500), abs(out["centroid"][1] * upem - 350)) < 1e-9, name
        return
    area, centroid, cov = closed
    assert abs(out["area"] * upem ** 2 - area) <= 1e-12 * max(1, abs(area)), (name, out["area"] * upem ** 2, area)
    if centroid is None:
        assert out["centroid"] is None and out["covariance"] is None, name
        return
    for got, want in zip(out["centroid"], centroid):
        assert abs(got * upem - want) <= 1e-7, (name, got * upem, want)
    scale = max(1, *(abs(v) for v in cov))  # a zero cross term is zero up to the size of its neighbours
    for got, want in zip(out["covariance"], cov):
        assert abs(got * upem ** 2 - want) <= 1e-12 * scale, (name, got * upem ** 2, want)


# (slug, text) per font. The Arabic list is the longer one (the Arabic Bench rule): words with vowel marks,
# a shadda with a fatha, tanween, a madda, and Persian and Urdu letters; then single isolated letters.
ARABIC_WORDS = [
    ("mizan", "ميزان"),  # the word of Evidence B: its centre of mass is not the centre of its box
    ("bismi", "بِسْمِ"),  # kasra, sukun
    ("allah", "اللَّهِ"),  # shadda with fatha on the second lam, kasra on the heh
    ("hafz", "حفظ"),  # the D1 word
    ("muhammad", "مُحَمَّدٌ"),  # damma, fatha, shadda with fatha, tanween damma
    ("kitab", "كِتَابٌ"),  # kasra, fatha, tanween damma
    ("quran", "الْقُرْآنِ"),  # sukun, damma, sukun, madda alef, kasra
    ("arabiyya", "العربية"),  # unvowelled
    ("pazhuhesh", "پژوهش"),  # Persian letters (peh, jeh)
    ("tik", "ٹھیک"),  # Urdu letters (tteh, heh doachashmee, farsi yeh)
]
ARABIC_GLYPHS = [("ayn", "ع"), ("heh", "ه"), ("yeh", "ي"), ("sad", "ص"), ("qaf", "ق"), ("lam", "ل")]
LATIN_WORDS = [("lutea", "Lutea"), ("hamburgefonts", "Hamburgefonts"), ("gypsy", "gypsy")]
LATIN_GLYPHS = [("a", "a"), ("g", "g"), ("S", "S"), ("ampersand", "&"), ("i", "i")]
MOMENTS_FONTS = [("plex_ar", FONT_FILES[0]), ("noto_ar", FONT_FILES[1]), ("plex_la", FONT_FILES[2])]


def gen_outline_moments(w):
    n, worst = 0, 0.0

    def emit(case_id, scripts, source, path, upem, annotations):
        nonlocal n, worst
        inp = {"path": path, "units_per_em": upem}
        expected = outline_moments(inp)
        diff = moments_difference(expected, exact_moments(path, upem))
        assert diff < EXACT_TOLERANCE, f"{case_id}: the oracle differs from exact arithmetic by {diff:g}"
        worst = max(worst, diff)
        w.compact(f"cases/outline-moments/{case_id}.json", {
            "id": case_id,
            "kind": "outline-moments",
            "scripts": scripts,
            "source": source,
            "input": inp,
            "expected": expected,
            "tolerance": {field: tol_moments(field) for field in MOMENTS_FIELDS},
            "annotations": annotations,
        })
        n += 1
        return expected

    # ---- paths with known closed forms (no script: Zyyy)
    for name, description, path, closed in SYNTHETIC:
        out = outline_moments({"path": path, "units_per_em": 1000})
        check_closed_form(name, out, closed, 1000)
        emit(f"om-synthetic-{name}", ["Zyyy"], "conformance/generate.py#SYNTHETIC", path, 1000,
             {"description": description, "closed_form": closed is not None})

    # ---- outlines of real glyphs: text shaped by HarfBuzz, each glyph at its pen position
    def glyph_cases(font_key, font_file, kind, items):
        font = load_font(str(w.out / "fonts" / font_file))
        for slug, text in items:
            path, gids = shaped_path(font, text)
            ink = font.measure(text)["ink"]
            upem = font.units_per_em
            cps = " ".join(f"U+{ord(c):04X}" for c in text)
            centroid = outline_moments({"path": path, "units_per_em": upem})["centroid"]
            out = emit(
                f"om-{font_key}-{kind}-{slug}", scripts_of(text) or ["Zyyy"],
                f"conformance/fonts/{font_file}#{cps}", path, upem,
                {
                    "text": text, "font": f"conformance/fonts/{font_file}", "glyph_ids": gids,
                    "derivation": "shaped with HarfBuzz (uharfbuzz); outlines recorded with fontTools DecomposingRecordingPen "
                    "and moved to each glyph's pen position (advance plus offset); TrueType implied on-curve points "
                    "made explicit by fontTools BasePen",
                    "ink_box_em": [v / upem for v in ink],
                    "centroid_minus_ink_box_center_em": [
                        centroid[0] - (ink[0] + ink[2]) / 2 / upem, centroid[1] - (ink[1] + ink[3]) / 2 / upem],
                },
            )
            assert out["centroid"] is not None, slug

    for key, file in MOMENTS_FONTS[:2]:
        glyph_cases(key, file, "word", ARABIC_WORDS)
        glyph_cases(key, file, "glyph", ARABIC_GLYPHS)
    glyph_cases(*MOMENTS_FONTS[2], "word", LATIN_WORDS)
    glyph_cases(*MOMENTS_FONTS[2], "glyph", LATIN_GLYPHS)
    print(f"outline-moments: {n} cases; oracle vs exact rational arithmetic: worst difference {worst:.2g} em")


# ---------------------------------------------------------------- check

GRID_TOLERANCE = {
    "value": 0.5, "unit": "css-px",
    "reason": "half a CSS pixel absorbs sub-pixel layout rounding; assumption ا-2, measured in gate V0",
}


def mirror_rect(r, ext):
    return {"x0": ext["x0"] + ext["x1"] - r["x1"], "y0": r["y0"], "x1": ext["x0"] + ext["x1"] - r["x0"], "y1": r["y1"]}


def mirror_scene(scene):
    """RTL mirror: every rect is reflected about the root frame's extent; each element keeps its own
    `direction`. Only what the research scenes contain is supported (known origins or shaped text are not)."""
    root = next(f for f in scene["frames"] if f["id"] == scene["root_frame"])
    ext = root["extent"]
    assert len(scene["frames"]) == 1, "mirror_scene supports a single-frame scene"
    doc = json.loads(json.dumps(scene))
    doc["frames"][0]["direction"] = "rtl"
    for el in doc["elements"]:
        assert el["frame"] == root["id"]
        if el.get("clip"):
            el["clip"] = mirror_rect(el["clip"], ext)
        for key, g in el["geometry"].items():
            if isinstance(g, dict) and "rect" in g:
                g["rect"] = mirror_rect(g["rect"], ext)
        for line in (el.get("text") or {}).get("lines", []):
            line["layout"] = mirror_rect(line["layout"], ext)
        for run in (el.get("text") or {}).get("runs", []):
            if "unknown" not in run["origin"] or run.get("shaping") or run.get("ink"):
                raise SystemExit("mirror_scene: a run with a known origin, shaping or ink is not supported")
    src = doc["source"]
    src.pop("sha256", None)
    src["uri"] = f"{src.get('uri', 'scene')} (synthetic RTL mirror)"
    adapter = doc["adapter"]
    adapter["name"] = f"conformance/generate.py mirror of: {adapter['name']}"
    adapter["version"] = "P0.2"
    return doc


def members(contract):
    """(rule, element) for every rule x role member, in contract order, without repeats."""
    roles = {r["id"]: r["select"]["elements"] for r in contract["roles"]}
    pairs = []
    for rule in contract["rules"]:
        seen = set()
        for role in rule["applies_to"]:
            for el in roles[role]:
                if el not in seen:
                    seen.add(el)
                    pairs.append((rule["id"], el))
    return pairs


def findings(contract, overrides):
    rows = [{"rule": r, "element": e, "status": overrides.get((r, e), "pass")} for r, e in members(contract)]
    return sorted(rows, key=lambda f: (f["rule"], f["element"]))


def check_pair(w, name, scripts, source, scene_ref, contract_ref, scene, contract, expected, annotations,
               mirror=mirror_scene):
    """Write the LTR case and its RTL mirror (same contract, mirrored scene, identical expected)."""
    mirror_ref = scene_ref.replace(".scene.json", ".rtl.scene.json")
    w.json(mirror_ref.removeprefix("conformance/"), mirror(scene))
    ltr_id, rtl_id = f"ck-{name}-ltr", f"ck-{name}-rtl"
    for case_id, direction, ref in ((ltr_id, "ltr", scene_ref), (rtl_id, "rtl", mirror_ref)):
        ann = dict(annotations)
        ann["direction"] = direction  # mirror bookkeeping only; the oracle reads the scene's root frame
        if direction == "rtl":
            ann["mirror_of"] = ltr_id
        w.json(f"cases/check/{case_id}.json", {
            "id": case_id,
            "kind": "check",
            "scripts": scripts,
            "source": source,
            "input": {"scene": {"$ref": ref}, "contract": {"$ref": contract_ref}},
            "expected": {"rule_types": sorted({r["kind"]["type"] for r in contract["rules"]}), "findings": expected},
            "tolerance": {},
            "annotations": ann,
        })


def gen_check(w):
    examples = ROOT / "examples/research"
    contract_ref = "conformance/documents/research-template.contract.json"
    contract_bytes = (examples / "template.contract.json").read_bytes()
    w.bytes("documents/research-template.contract.json", contract_bytes)
    contract = json.loads(contract_bytes)
    # Truth of the research fixtures (fixtures/truth.json): the drift injects exactly these three defects.
    truth = json.loads((VG / "fixtures/truth.json").read_text(encoding="utf-8"))
    assert truth["drift"] == {"panel-1.x": 4, "title.x": 8, "label-2.font-size": 2}
    drift = {("grid.panels", "panel-1"): "violation", ("grid.masthead", "title"): "violation",
             ("type.sizes", "label-2"): "violation"}
    n = 0
    for name, overrides in (("clean", {}), ("drift", drift), ("alternate", {})):
        scene_bytes = (examples / f"{name}.scene.json").read_bytes()
        ref = f"conformance/documents/research-{name}.scene.json"
        w.bytes(f"documents/research-{name}.scene.json", scene_bytes)
        check_pair(
            w, f"research-{name}", ["Arab", "Latn"],
            f"research/archive/visual-geometry/results/browser.json#scenes.{name} + fixtures/truth.json "
            "(via examples/research)",
            ref, contract_ref, json.loads(scene_bytes), contract, findings(contract, overrides),
            {"sample": name, "violations_injected": sorted(f"{r}/{e}" for r, e in overrides)},
        )
        n += 2

    # ---- the 30 challenge cases
    labels = json.loads((VG / "fixtures/challenge.json").read_text(encoding="utf-8"))
    results = json.loads((VG / "results/challenges.json").read_text(encoding="utf-8"))["scenes"]
    browser = json.loads((VG / "results/browser.json").read_text(encoding="utf-8"))
    width, height = browser["viewport"]
    grid = contract["system"]["grids"][0]
    challenge_contract = {
        "format": "tastir.contract/0.3",
        "id": "challenge-template",
        "description": "The research template reduced to what the challenge scenes measure: the four panels and "
        "the grid rule. The challenge scenes carry layout boxes only, no text.",
        "profile": contract["profile"],
        "system": {"grids": contract["system"]["grids"]},
        "roles": [{"id": "panel", "select": {"elements": [f"panel-{k}" for k in range(4)]}}],
        "rules": [{
            "id": "grid.panels", "applies_to": ["panel"],
            "kind": {"type": "align-edge", "edge": "inline-start", "geometry": "layout",
                     "target": {"kind": "grid", "grid": grid["id"], "lines": "column-start"}},
            "tolerance": GRID_TOLERANCE,
        }],
    }
    exception_contract = json.loads(json.dumps(challenge_contract))
    exception_contract["id"] = "challenge-template-with-exception"
    exception_contract["description"] += (" A declared exception covers panel-1: this is how the research's "
                                          "`override` (a designer-annotated, intended offset) is expressed.")
    exception_contract["exceptions"] = [{
        "rule": "grid.panels", "select": {"elements": ["panel-1"]},
        "reason": "the designer declared this panel's offset from the column line as intended (legal exception)",
    }]
    w.json("documents/challenge.contract.json", challenge_contract)
    w.json("documents/challenge-exception.contract.json", exception_contract)
    adapter = {
        "name": "visual-geometry research probe (experiments/challenge-render.cjs)",
        "version": "research archive 2026-12-09",
        "engine": f"Chromium {browser['engine']} via Playwright {browser['playwright']} (engine as recorded in "
                  "browser.json; challenges.json does not record its own)",
        "platform": f"{browser['platform']} {browser['arch']}",
    }
    extent = {"x0": 0, "y0": 0, "x1": width, "y1": height}
    assert len(labels) == 30 and set(results) == {c["case"] for c in labels}
    for c in labels:
        ch = c["change"]
        assert ch["id"] == "panel-1" and ch["property"] == "left"
        boxes = results[c["case"]]
        by_id = {b["id"]: b for b in boxes}
        assert by_id["panel-1"]["x"] == 208 + ch["delta"] and [by_id[f"panel-{k}"]["x"] for k in (0, 2, 3)] == [48, 368, 528]
        scene = {
            "format": "tastir.scene/0.2",
            "source": {"media": "html",
                       "uri": f"research/archive/visual-geometry/fixtures/{c['source']}.html "
                              f"(panel-1 left += {ch['delta']}px in the browser, case {c['case']})"},
            "adapter": adapter,
            "root_frame": "page",
            "frames": [{"id": "page", "unit": "css-px", "y_axis": "down", "direction": "ltr", "transform": [1, 0, 0, 1, 0, 0],
                        "device_pixel_ratio": browser["deviceScaleFactor"], "extent": extent}],
            "elements": [{
                "id": b["id"], "kind": "box", "anchor": {"kind": "css-selector", "selector": f"#{b['id']}"},
                "frame": "page", "paint_order": order, "tag": "div", "direction": "ltr",
                "geometry": {"layout": {"rect": {"x0": b["x"], "y0": b["y"], "x1": b["x"] + b["w"], "y1": b["y"] + b["h"]},
                                        "source": "adapter"},
                             "ink": {"unknown": "not-computed"}},
            } for order, b in enumerate(boxes)],
        }
        has_exception = c["override"] > 0
        # Contract semantics, from the research label alone: the offset is `delta` px against a 0.5 px tolerance.
        if has_exception:
            status = "abstain"
        else:
            status = "violation" if ch["delta"] > GRID_TOLERANCE["value"] else "pass"
        used = exception_contract if has_exception else challenge_contract
        used_ref = "conformance/documents/" + ("challenge-exception.contract.json" if has_exception else "challenge.contract.json")
        scene_ref = f"conformance/documents/challenge-{c['case']}.scene.json"
        w.json(f"documents/challenge-{c['case']}.scene.json", scene)
        check_pair(
            w, f"challenge-{c['case']}", ["Arab"] if c["lang"] == "ar" else ["Latn"],
            f"research/archive/visual-geometry/fixtures/challenge.json#{c['case']} + results/challenges.json#scenes.{c['case']}",
            scene_ref, used_ref, scene, used, findings(used, {("grid.panels", "panel-1"): status}),
            {"case": c["case"], "truth_issue": c["truth_issue"], "override": c["override"], "lang": c["lang"],
             "family": c["family"], "change": ch},
        )
        n += 2
    print(f"check: {n} cases ({n // 2} LTR + {n // 2} RTL mirrors)")


# ---------------------------------------------------------------- check: the six rules (P2.1)
#
# Constructed pages, one family per rule, each in an Arabic and a Latin version, each with its RTL
# mirror. The expected status of every finding follows from the construction and the contract's
# semantics (written next to each family), never from an implementation. The `center` family is
# measured, not constructed: the D2 buttons, whose label ink is read on the Chromium raster.

TOL_RULE = GRID_TOLERANCE  # 0.5 css-px, the same declared tolerance as the template


def R(x0, y0, x1, y1):
    return {"x0": x0, "y0": y0, "x1": x1, "y1": y1}


def crange(a, b):
    return {"start": a, "end": b, "unit": "codepoint"}


UNKNOWN_FACE = {
    "id": "f", "requested": "system-ui", "family": {"unknown": "not-computed"}, "file": {"kind": "unresolved"},
    "sha256": {"unknown": "font-file-unavailable"}, "units_per_em": {"unknown": "font-file-unavailable"},
}


def text_block(content, runs, lines=()):
    """`runs`: (start, end, script, direction, font, size); `lines`: (start, end, rect, baseline)."""
    return {
        "content": content,
        "lines": [{"range": crange(a, b), "layout": r, "baseline": bl} for a, b, r, bl in lines],
        "runs": [{"range": crange(a, b), "script": sc, "direction": d, "bidi_level": 1 if d == "rtl" else 0,
                  "font": f, "font_size": size, "origin": {"unknown": "not-computed"}}
                 for a, b, sc, d, f, size in runs],
    }


def element(eid, kind, rect, order, *, anchor=None, parent=None, tag="div", direction="ltr", ink=None,
            text=None, computed=None, clip=None):
    e = {"id": eid, "kind": kind, "anchor": {"kind": "css-selector", "selector": anchor or f"#{eid}"},
         "frame": "page"}
    if parent:
        e["parent"] = parent
    e.update({"paint_order": order, "tag": tag, "direction": direction})
    if clip:
        e["clip"] = clip
    if isinstance(ink, dict) and "x0" in ink:
        ink = {"rect": ink, "source": "core-analytic"}
    e["geometry"] = {"layout": {"rect": rect, "source": "adapter"}, "ink": ink or {"unknown": "not-computed"}}
    if computed:
        e["computed"] = computed
    if text:
        e["text"] = text
    return e


def page(name, width, height, elements, fonts=(UNKNOWN_FACE,), adapter=None):
    return {
        "format": "tastir.scene/0.2",
        "source": {"media": "html", "uri": f"conformance/generate.py: constructed page `{name}`"},
        "adapter": adapter or {"name": "conformance/generate.py (geometry constructed, not measured)", "version": "P2.1"},
        "root_frame": "page",
        "frames": [{"id": "page", "unit": "css-px", "y_axis": "down", "direction": "ltr", "transform": [1, 0, 0, 1, 0, 0],
                    "device_pixel_ratio": 1, "extent": R(0, 0, width, height)}],
        "fonts": list(fonts),
        "elements": elements,
    }


def mirror_page(scene):
    """The RTL mirror of a constructed page: rectangles reflected, and the direction of every box
    (a container that inherits the page's direction) flipped with the page. Text elements keep their
    own direction: an Arabic line is RTL in either page, a Latin one LTR."""
    doc = mirror_scene(scene)
    for el in doc["elements"]:
        if el["kind"] in ("box", "group"):
            el["direction"] = "rtl" if el["direction"] == "ltr" else "ltr"
    return doc


def contract_doc(cid, description, roles, rules, **extra):
    doc = {"format": "tastir.contract/0.3", "id": cid, "description": description, "profile": {"id": "ui", "version": "0"}}
    doc.update({k: v for k, v in extra.items() if k in ("tokens", "system")})
    doc["roles"] = roles
    doc["rules"] = rules
    if "exceptions" in extra:
        doc["exceptions"] = extra["exceptions"]
    return doc


def rows(expected):
    return [{"rule": r, "element": e, "status": s} for (r, e), s in sorted(expected.items())]


def emit(w, name, scripts, source, scene, contract, expected, annotations, mirror=mirror_page, contract_name=None):
    cname = contract_name or name
    contract_ref = f"conformance/documents/{cname}.contract.json"
    w.json(f"documents/{cname}.contract.json", contract)
    scene_ref = f"conformance/documents/{name}.scene.json"
    w.json(f"documents/{name}.scene.json", scene)
    check_pair(w, name, scripts, source, scene_ref, contract_ref, scene, contract, rows(expected), annotations,
               mirror=mirror)


def status(delta, tol=TOL_RULE["value"]):
    return "violation" if abs(delta) > tol else "pass"


WORDS = {
    "ar": {"title": "هندسة الصفحة", "lead": "قياس الحواف والمسافات على الصفحة", "footer": "صفحة ٧",
           "cards": ["الحواف", "المسافة", "الإيقاع", "القياس"], "dir": "rtl", "script": "Arab"},
    "la": {"title": "Geometry of a page", "lead": "Measuring edges and intervals", "footer": "Page 7",
           "cards": ["Edges", "Pitch", "Rhythm", "Measure"], "dir": "ltr", "script": "Latn"},
}


def line_el(eid, kind_tag, x0, y0, width, height, lang, content, order, size=16, **kw):
    wd = WORDS[lang]
    n = len(content)
    return element(eid, "text", R(x0, y0, x0 + width, y0 + height), order, tag=kind_tag, direction=wd["dir"],
                   text=text_block(content, [(0, n, wd["script"], wd["dir"], "f", size)]), **kw)


# ---- align-edge on an asymmetric grid --------------------------------------------------------------
#
# A 960 px page with six 120 px columns, 24 px gutters and margins of 96 px at inline-start and 24 px at
# inline-end: column-start lines at 96, 240, 384, 528, 672, 816; column-end lines at 216, 360, 504, 648,
# 792, 936. The grid is NOT symmetric, so in the RTL mirror a card's left edge is not on any line: an
# implementation that measures from the left whatever the direction fails every mirror (M0 hand-off §6.3).
# The cards are children of `#cards` (a full-width box, the grid container) and are selected by the CSS
# selector `#cards > div` against their anchors; the heads are top-level (the root extent is their grid
# container). Expected: each shifted element violates exactly when |shift| > 0.5 px; for the shared edge
# of the heads, the reference is the coordinate the unshifted majority shares, so the same rule holds.

ASYM_GRID = {"id": "wide", "unit": "css-px", "container_inline_size": 960, "columns": 6, "column_width": 120,
             "gutter": 24, "margin_inline_start": 96, "margin_inline_end": 24}
CARD_X = [(96, 264), (384, 120), (528, 264), (816, 120)]  # (x0, width): on lines 0, 2, 3, 5
ASYM_VARIANTS = {  # name: shifts in px (positive toward the right in the LTR page)
    "clean": {},
    "shift": {"card-2": 3, "title": -6},
    "subpixel": {"card-1": 0.25, "lead": 0.4},
    "exception": {"card-2": 3, "title": -6},
}


def gen_check_align(w):
    rule = lambda rid, role, edge, target: {  # noqa: E731
        "id": rid, "applies_to": [role],
        "kind": {"type": "align-edge", "edge": edge, "geometry": "layout", "target": target},
        "tolerance": TOL_RULE,
    }
    grid = lambda lines: {"kind": "grid", "grid": "wide", "lines": lines}  # noqa: E731
    base = contract_doc(
        "asym-template",
        "An asymmetric six-column grid (margins 96 and 24 px). Cards are selected by CSS against the scene's anchors.",
        [{"id": "heads", "select": {"elements": ["title", "lead", "footer"]}},
         {"id": "cards", "select": {"css": ["#cards > div"]}}],
        [rule("grid.cards", "cards", "inline-start", grid("column-start")),
         rule("grid.cards.end", "cards", "inline-end", grid("column-end")),
         rule("grid.heads", "heads", "inline-start", grid("column-start")),
         rule("shared.heads", "heads", "inline-start", {"kind": "shared"})],
        system={"grids": [ASYM_GRID]},
    )
    excepted = json.loads(json.dumps(base))
    excepted["id"] = "asym-template-with-exceptions"
    excepted["exceptions"] = [
        {"rule": "grid.cards", "select": {"css": ["#cards > div:nth-of-type(3)"]},
         "reason": "the third card is offset on purpose to break the row (declared by the designer)"},
        {"rule": "shared.heads", "select": {"elements": ["title"]}, "reason": "the title hangs into the margin on purpose"},
    ]
    n = 0
    for lang in ("ar", "la"):
        wd = WORDS[lang]
        for variant, dx in ASYM_VARIANTS.items():
            d = lambda k: dx.get(k, 0)  # noqa: E731
            els = [
                line_el("title", "h1", 96 + d("title"), 40, 300 if lang == "ar" else 360, 48, lang, wd["title"], 0, size=39),
                line_el("lead", "p", 96 + d("lead"), 100, 420, 24, lang, wd["lead"], 1, size=20),
                element("cards", "box", R(0, 160, 960, 420), 2),
            ]
            for k, (x0, width) in enumerate(CARD_X):
                cid = f"card-{k}"
                els.append(element(cid, "box", R(x0 + d(cid), 184, x0 + d(cid) + width, 396), 3 + k, parent="cards",
                                   anchor=f"#cards > div:nth-of-type({k + 1})"))
            els.append(line_el("footer", "p", 96, 440, 120, 20, lang, wd["footer"], 7))
            scene = page(f"asym-{lang}-{variant}", 960, 500, els)
            contract = excepted if variant == "exception" else base
            exp = {}
            for k in range(4):
                cid = f"card-{k}"
                exp[("grid.cards", cid)] = status(d(cid))
                exp[("grid.cards.end", cid)] = status(d(cid))
            for h in ("title", "lead", "footer"):
                exp[("grid.heads", h)] = status(d(h))
                exp[("shared.heads", h)] = status(d(h))
            if variant == "exception":
                exp[("grid.cards", "card-2")] = "abstain"
                exp[("shared.heads", "title")] = "abstain"
            emit(w, f"asym-{lang}-{variant}", [wd["script"]],
                 "conformance/generate.py#gen_check_align (constructed asymmetric grid)", scene, contract, exp,
                 {"rule_family": "align-edge", "lang": lang, "variant": variant, "shifts_px": dx},
                 contract_name="asym-template-with-exceptions" if variant == "exception" else "asym-template")
            n += 2
    return n


# ---- size-in-tokens ---------------------------------------------------------------------------------
#
# Allowed font sizes: the scale 16·1.25^k (k = -1..3) rounded to whole px = 13, 16, 20, 25, 31; and, for
# `type.small`, the tokens 16 px (declared) and 13 px (PROPOSED, so never a verdict on its own).
# Allowed line heights: the token 24 px, and the number token 1.5 (a ratio of the element's font size).
# Construction and expectation:
#   h1 31 px, h2 25, body 16, caption 13, p3 20 (computed, no run): on the scale -> pass
#   p2 18 px: halfway between 16 and 20, on neither -> violation; mixed: runs of 16 and 17 px -> 17 violates
#   rule-box: a box without text and without a computed font size -> abstain (nothing to measure)
#   type.small: body pass; caption meets only the proposed 13 -> abstain; p2 meets nothing -> violation
#   leading: body 24 px pass; p2 30 px (allowed 24 and 1.5·18 = 27) violation; p3 "normal" with two
#   baselines 30 px apart and 20 px text (1.5·20 = 30) pass; p4 "normal" on one line -> abstain

def gen_check_size(w):
    tokens = {
        "font.size.body": {"$type": "dimension", "$value": {"value": 16, "unit": "px"}},
        "font.size.caption": {"$type": "dimension", "$value": {"value": 13, "unit": "px"},
                              "$extensions": {"org.tastir": {"provenance": {"origin": "proposed"}}}},
        "line.height.body": {"$type": "dimension", "$value": {"value": 24, "unit": "px"}},
        "line.ratio": {"$type": "number", "$value": 1.5},
    }
    scale = {"id": "type", "unit": "css-px",
             "definition": {"method": "modular", "base": 16, "ratio": 1.25, "min_step": -1, "max_step": 3},
             "rounding": {"step": 1, "mode": "nearest"}}
    tol_size = {"value": 0.01, "unit": "css-px", "reason": "computed font sizes are reported to 1/64 px; this only absorbs float noise"}
    contract = contract_doc(
        "type-sizes", "Font sizes on a rounded modular scale, a proposed caption size, and line heights.",
        [{"id": "text", "select": {"elements": ["h1", "h2", "body", "p2", "caption", "mixed", "rule-box", "p3", "p4"]}},
         {"id": "small", "select": {"elements": ["body", "caption", "p2"]}},
         {"id": "leading", "select": {"elements": ["body", "p2", "p3", "p4"]}}],
        [{"id": "type.sizes", "applies_to": ["text"],
          "kind": {"type": "size-in-tokens", "property": "font-size", "allowed": {"scales": ["type"]}}, "tolerance": tol_size},
         {"id": "type.small", "applies_to": ["small"],
          "kind": {"type": "size-in-tokens", "property": "font-size",
                   "allowed": {"tokens": ["font.size.body", "font.size.caption"]}}, "tolerance": tol_size},
         {"id": "type.leading", "applies_to": ["leading"],
          "kind": {"type": "size-in-tokens", "property": "line-height",
                   "allowed": {"tokens": ["line.height.body", "line.ratio"]}}, "tolerance": TOL_RULE}],
        tokens=tokens, system={"scales": [scale]},
    )
    n = 0
    for lang in ("ar", "la"):
        wd = WORDS[lang]
        sc, dr = wd["script"], wd["dir"]
        word = wd["cards"][0]
        def t(eid, tag, y, size, order, lh="24px", runs=None, content=None, lines=(), computed_size=True):
            content = content or wd["lead"]
            runs = [(0, len(content), sc, dr, "f", size)] if runs is None else runs
            comp = {"line-height": lh}
            if computed_size:
                comp["font-size"] = f"{size}px"
            return element(eid, "text", R(48, y, 480, y + 40), order, tag=tag, direction=dr,
                           text=text_block(content, runs, lines), computed=comp)
        mixed_text = f"{word} 2026"
        els = [
            t("h1", "h1", 20, 31, 0, lh="38px"),
            t("h2", "h2", 70, 25, 1, lh="32px"),
            t("body", "p", 120, 16, 2),
            t("p2", "p", 170, 18, 3, lh="30px"),
            t("caption", "p", 220, 13, 4, lh="20px"),
            t("mixed", "p", 270, 16, 5, content=mixed_text,
              runs=[(0, len(word) + 1, sc, dr, "f", 16), (len(word) + 1, len(mixed_text), "Latn", "ltr", "f", 17)]),
            element("rule-box", "box", R(48, 320, 480, 322), 6),
            t("p3", "p", 340, 20, 7, lh="normal", runs=[], lines=[(0, 4, R(48, 340, 480, 370), 360), (4, 8, R(48, 370, 480, 400), 390)]),
            t("p4", "p", 420, 16, 8, lh="normal", lines=[(0, 4, R(48, 420, 480, 444), 438)]),
        ]
        scene = page(f"size-{lang}", 720, 480, els)
        exp = {("type.sizes", e): "pass" for e in ("h1", "h2", "body", "caption", "p3", "p4")}
        exp.update({("type.sizes", "p2"): "violation", ("type.sizes", "mixed"): "violation", ("type.sizes", "rule-box"): "abstain",
                    ("type.small", "body"): "pass", ("type.small", "caption"): "abstain", ("type.small", "p2"): "violation",
                    ("type.leading", "body"): "pass", ("type.leading", "p2"): "violation",
                    ("type.leading", "p3"): "pass", ("type.leading", "p4"): "abstain"})
        emit(w, f"size-{lang}", [sc] if lang == "ar" else ["Latn"], "conformance/generate.py#gen_check_size (constructed)",
             scene, contract, exp, {"rule_family": "size-in-tokens", "lang": lang}, contract_name="type-sizes")
        n += 2
    return n


# ---- spacing ----------------------------------------------------------------------------------------
#
# Allowed gaps: the spacing scale 8 px × {1, 2, 3, 4, 6} and the token 40 px. A stack of paragraphs
# (block axis), listed in the role OUT of order (the rule orders them along the axis), with gaps 16, 24,
# 13, 32.3, 40, 20: the 13 and the 20 (halfway between 16 and 24) violate, 32.3 is within 0.5 of 32.
# A row of chips (inline axis) inside `#chips`, selected by CSS, with gaps 8, 8, 11: the 11 violates.
# One finding per consecutive pair, keyed by the later member; the first member has none; an id the scene
# lacks abstains. The `exception` variant excepts p3 and the third chip: both pairs touching each abstain.

STACK = [("p0", 40, 80), ("p1", 96, 140), ("p2", 164, 200), ("p3", 213, 250), ("p4", 282.3, 320), ("p5", 360, 400),
         ("p6", 420, 450)]
CHIPS = [(48, 120), (128, 200), (208, 300), (311, 380)]


def gen_check_spacing(w):
    space = {"id": "space", "unit": "css-px", "base": 8, "multiples": [1, 2, 3, 4, 6]}
    roles = [{"id": "stack", "select": {"elements": ["p3", "p0", "p5", "p1", "p6", "p2", "p4", "p-missing"]}},
             {"id": "chips", "select": {"css": ["#chips > span"]}}]
    rules = [{"id": "stack.gaps", "applies_to": ["stack"],
              "kind": {"type": "spacing", "axis": "block", "geometry": "layout",
                       "allowed": {"tokens": ["space.section"], "scales": ["space"]}}, "tolerance": TOL_RULE},
             {"id": "chips.gaps", "applies_to": ["chips"],
              "kind": {"type": "spacing", "axis": "inline", "geometry": "layout", "allowed": {"scales": ["space"]}},
              "tolerance": TOL_RULE}]
    tokens = {"space.section": {"$type": "dimension", "$value": {"value": 40, "unit": "px"}}}
    base = contract_doc("spacing", "Declared gaps: a spacing scale of 8 px and a 40 px section token.", roles, rules,
                        tokens=tokens, system={"spacing": [space]})
    excepted = json.loads(json.dumps(base))
    excepted["id"] = "spacing-with-exceptions"
    excepted["exceptions"] = [
        {"rule": "stack.gaps", "select": {"elements": ["p3"]}, "reason": "a pull quote, set apart on purpose"},
        {"rule": "chips.gaps", "select": {"css": ["#chips > span:nth-of-type(3)"]}, "reason": "the active chip is spaced out on purpose"},
    ]
    n = 0
    for lang in ("ar", "la"):
        wd = WORDS[lang]
        for variant in ("base", "exception"):
            els = [line_el(pid, "p", 48, y0, 400, y1 - y0, lang, wd["lead"], i) for i, (pid, y0, y1) in enumerate(STACK)]
            els.append(element("chips", "box", R(48, 500, 672, 540), 10))
            for k, (x0, x1) in enumerate(CHIPS):
                word = wd["cards"][k]
                els.append(element(f"chip-{k}", "text", R(x0, 508, x1, 532), 11 + k, parent="chips", tag="span",
                                   anchor=f"#chips > span:nth-of-type({k + 1})", direction=wd["dir"],
                                   text=text_block(word, [(0, len(word), wd["script"], wd["dir"], "f", 14)])))
            scene = page(f"spacing-{lang}-{variant}", 720, 560, els)
            exp = {("stack.gaps", "p1"): "pass", ("stack.gaps", "p2"): "pass", ("stack.gaps", "p3"): "violation",
                   ("stack.gaps", "p4"): "pass", ("stack.gaps", "p5"): "pass", ("stack.gaps", "p6"): "violation",
                   ("stack.gaps", "p-missing"): "abstain",
                   ("chips.gaps", "chip-1"): "pass", ("chips.gaps", "chip-2"): "pass", ("chips.gaps", "chip-3"): "violation"}
            if variant == "exception":
                exp.update({("stack.gaps", "p3"): "abstain", ("stack.gaps", "p4"): "abstain",
                            ("chips.gaps", "chip-2"): "abstain", ("chips.gaps", "chip-3"): "abstain"})
            emit(w, f"spacing-{lang}-{variant}", [wd["script"]], "conformance/generate.py#gen_check_spacing (constructed)",
                 scene, excepted if variant == "exception" else base, exp,
                 {"rule_family": "spacing", "lang": lang, "variant": variant},
                 contract_name="spacing-with-exceptions" if variant == "exception" else "spacing")
            n += 2
    return n


# ---- spacing with a member whose geometry is unknown ---------------------------------------------------
#
# Two stacks of lines on the block axis, the rule reading their ink, the allowed gap 16 px. In `placed` the
# third member's ink is unknown and its layout box is known: it stands between its neighbours, so both pairs
# it is in abstain and the other two gaps (16 px) pass. An implementation that drops it joins `u1` to `u3`
# and reports a gap of 72 px. In `lost` the second member has no box at all: it could stand between any two,
# so its own finding and every pair abstain.

def gen_check_spacing_unknown(w):
    ids = {"placed": [f"u{i}" for i in range(5)], "lost": [f"l{i}" for i in range(3)]}
    contract = contract_doc(
        "spacing-unknown", "Declared ink gaps, with a member whose ink is unknown.",
        [{"id": role, "select": {"elements": members}} for role, members in ids.items()],
        [{"id": f"{role}.gaps", "applies_to": [role],
          "kind": {"type": "spacing", "axis": "block", "geometry": "ink", "allowed": {"tokens": ["space.line"]}},
          "tolerance": TOL_RULE} for role in ids],
        tokens={"space.line": {"$type": "dimension", "$value": {"value": 16, "unit": "px"}}})
    exp = {("placed.gaps", "u1"): "pass", ("placed.gaps", "u2"): "abstain", ("placed.gaps", "u3"): "abstain",
           ("placed.gaps", "u4"): "pass", ("lost.gaps", "l1"): "abstain", ("lost.gaps", "l2"): "abstain"}
    n = 0
    for lang in ("ar", "la"):
        wd = WORDS[lang]
        els = []
        for role, x0 in (("placed", 48), ("lost", 384)):
            for i, eid in enumerate(ids[role]):
                y0 = 40 + 56 * i
                unknown = (role, i) in (("placed", 2), ("lost", 1))
                els.append(line_el(eid, "p", x0, y0, 280, 40, lang, wd["lead"], len(els),
                                   ink={"unknown": "font-file-unavailable"} if unknown else R(x0, y0, x0 + 280, y0 + 40)))
                if (role, i) == ("lost", 1):
                    del els[-1]["geometry"]["layout"]
        emit(w, f"spacing-unknown-{lang}", [wd["script"]], "conformance/generate.py#gen_check_spacing_unknown (constructed)",
             page(f"spacing-unknown-{lang}", 720, 360, els), contract, exp,
             {"rule_family": "spacing", "lang": lang, "unknown": "a member whose ink is unknown keeps its place"},
             contract_name="spacing-unknown")
        n += 2
    return n


# ---- sizes under CSS zoom -------------------------------------------------------------------------------
#
# Under `zoom: 1.5` (which the scene carries in `computed`, as no frame does) a text of computed size 16 px on a
# line height of 24 px is drawn at 24 px on 36 px. Both properties are judged as drawn, and the ratio of the two
# is what the document wrote: `z-body` passes the tokens 24 px and 1.5; `z-box`, without a run, is judged on its
# computed size times the zoom; `z-plain`, drawn at 16 px on 24 px, passes the ratio and violates the size.

def gen_check_zoom(w):
    members = ["z-body", "z-box", "z-plain"]
    size = lambda rid, prop, token: {  # noqa: E731
        "id": rid, "applies_to": ["zoomed"], "tolerance": TOL_RULE,
        "kind": {"type": "size-in-tokens", "property": prop, "allowed": {"tokens": [token]}}}
    contract = contract_doc(
        "zoomed-sizes", "Sizes and line heights of a page with a zoomed part, judged as drawn.",
        [{"id": "zoomed", "select": {"elements": members}}],
        [size("type.size", "font-size", "size.body"), size("type.leading", "line-height", "line.ratio")],
        tokens={"size.body": {"$type": "dimension", "$value": {"value": 24, "unit": "px"}},
                "line.ratio": {"$type": "number", "$value": 1.5}})
    exp = {("type.size", "z-body"): "pass", ("type.size", "z-box"): "pass", ("type.size", "z-plain"): "violation",
           ("type.leading", "z-body"): "pass", ("type.leading", "z-box"): "pass", ("type.leading", "z-plain"): "pass"}
    n = 0
    for lang in ("ar", "la"):
        wd = WORDS[lang]
        styled = lambda zoom: {"font-size": "16px", "line-height": "24px", **({"zoom": zoom} if zoom else {})}  # noqa: E731
        els = [line_el("z-body", "p", 48, 40, 400, 36, lang, wd["lead"], 0, size=24, computed=styled("1.5")),
               element("z-box", "box", R(48, 100, 448, 136), 1, computed=styled("1.5")),
               line_el("z-plain", "p", 48, 160, 400, 24, lang, wd["lead"], 2, size=16, computed=styled(None))]
        emit(w, f"zoomed-sizes-{lang}", [wd["script"]], "conformance/generate.py#gen_check_zoom (constructed)",
             page(f"zoomed-sizes-{lang}", 720, 240, els), contract, exp,
             {"rule_family": "size-in-tokens", "lang": lang, "zoom": "sizes under CSS zoom are judged as drawn"},
             contract_name="zoomed-sizes")
        n += 2
    return n


# ---- ids that CSS escapes -------------------------------------------------------------------------------
#
# Sections whose ids a selector writes with escapes, as `CSS.escape` does (the probe's anchors): a first
# digit, a space, a full stop, a comma. Each section holds two paragraphs; the rule selects the second of
# the first section, every child of the others, and one section itself. The paragraphs that stick out of
# their section by 8 px violate. An implementation that takes the space ending the escape `\\32 ` for the
# descendant combinator selects nothing of `2024`, and has no finding to show for it.

def gen_check_escaped_ids(w):
    def css(i):
        esc = "".join(c if c.isalnum() or ord(c) > 127 else "\\" + c for c in i)
        return "#" + (f"\\3{esc[0]} {esc[1:]}" if esc[0].isdigit() else esc)

    n = 0
    for lang, ids in (("ar", ["2024", "باب أول", "فصل.1", "a,b"]), ("la", ["2024", "part one", "chapter.1", "a,b"])):
        wd = WORDS[lang]
        els, exp = [], {}
        for k, i in enumerate(ids):
            y = 24 + 96 * k
            els.append(element(f"s{k}", "box", R(48, y, 448, y + 80), len(els), anchor=css(i), tag="section"))
            for j in (1, 2):
                wide = 8 if (k + j) % 2 else 0
                els.append(line_el(f"s{k}-p{j}", "p", 48, y + 40 * (j - 1), 400 + wide, 40, lang, wd["cards"][j], len(els),
                                   parent=f"s{k}", anchor=f"{css(i)} > p:nth-of-type({j})"))
                if k or j == 2:
                    exp[("inside", f"s{k}-p{j}")] = "violation" if wide else "pass"
        exp[("inside", "s3")] = "pass"
        contract = contract_doc(
            f"escaped-ids-{lang}", "Roles selected by ids that CSS writes with escapes.",
            [{"id": "parts", "select": {"css": [f"{css(ids[0])} > p:nth-of-type(2)", f"{css(ids[1])} > p, {css(ids[2])} > *",
                                                 f"{css(ids[3])} > p", css(ids[3])]}}],
            [{"id": "inside", "applies_to": ["parts"], "kind": {"type": "no-overflow", "geometry": "layout"},
              "tolerance": TOL_RULE}])
        emit(w, f"escaped-ids-{lang}", [wd["script"]], "conformance/generate.py#gen_check_escaped_ids (constructed)",
             page(f"escaped-ids-{lang}", 720, 440, els), contract, exp,
             {"rule_family": "select", "lang": lang, "ids": "ids a selector writes with CSS escapes"})
        n += 2
    return n


# ---- a deviation equal to the declared tolerance --------------------------------------------------------
#
# `on` is the tolerance as written, on either side of the expected value; `past` is a hundredth of a pixel
# more. In binary64 some of these differences come out above the tolerance (16.1 - 16 is
# 0.10000000000000142) and some below (16 - 15.9 is 0.09999999999999964): the verdict does not depend on
# which, nor on the mirror, whose coordinates round their own way.
#   size     16.1 and 15.9 against 16, 14.4 against the modular step 10 x 1.2^2, tolerance 0.1 and 0
#   center   a box 0.3 px and 0.7 px off the centre line of its parent, tolerance as much, both axes
#   inside   a box 0.6 px out of its parent on the inline axis, tolerance 0.6

def gen_check_on_tolerance(w):
    tol = lambda v: {"value": v, "unit": "css-px", "reason": "the limit the members sit on"}  # noqa: E731
    size = lambda rid, role, allowed, t: {  # noqa: E731
        "id": rid, "applies_to": [role], "tolerance": tol(t),
        "kind": {"type": "size-in-tokens", "property": "font-size", "allowed": allowed}}
    center = lambda axis, v: {  # noqa: E731
        "id": f"center.{axis}.{v}", "applies_to": [f"off-{v}"], "tolerance": tol(v),
        "kind": {"type": "center", "axis": axis, "target": "box"}}
    sizes = {"s-above": 16.1, "s-below": 15.9, "s-past": 16.11}
    steps = {"m-on": 14.4, "m-past": 14.41}
    roles = [{"id": "sizes", "select": {"elements": list(sizes)}}, {"id": "steps", "select": {"elements": list(steps)}},
             {"id": "inside", "select": {"elements": ["out-on", "out-past"]}}]
    rules = [size("size.token", "sizes", {"tokens": ["size.body"]}, 0.1), size("size.step", "steps", {"scales": ["steps"]}, 0)]
    for v in (0.3, 0.7):
        roles.append({"id": f"off-{v}", "select": {"elements": [f"c{v}-on", f"c{v}-past"]}})
        rules += [center("block", v), center("inline", v)]
    rules.append({"id": "inside.box", "applies_to": ["inside"], "tolerance": tol(0.6),
                  "kind": {"type": "no-overflow", "geometry": "layout"}})
    contract = contract_doc(
        "on-tolerance", "Values on the declared tolerance, and a hundredth of a pixel past it.", roles, rules,
        tokens={"size.body": {"$type": "dimension", "$value": {"value": 16, "unit": "px"}}},
        system={"scales": [{"id": "steps", "unit": "css-px",
                            "definition": {"method": "modular", "base": 10, "ratio": 1.2, "min_step": 0, "max_step": 2}}]})
    exp = {("size.token", "s-above"): "pass", ("size.token", "s-below"): "pass", ("size.token", "s-past"): "violation",
           ("size.step", "m-on"): "pass", ("size.step", "m-past"): "violation",
           ("inside.box", "out-on"): "pass", ("inside.box", "out-past"): "violation"}
    for v in (0.3, 0.7):
        for axis in ("block", "inline"):
            exp[(f"center.{axis}.{v}", f"c{v}-on")] = "pass"
            exp[(f"center.{axis}.{v}", f"c{v}-past")] = "violation"
    n = 0
    for lang in ("ar", "la"):
        wd = WORDS[lang]
        els = [line_el(eid, "p", 48, 24 + 32 * i, 400, 24, lang, wd["lead"], i, size=v)
               for i, (eid, v) in enumerate({**sizes, **steps}.items())]
        y = 200
        for v in (0.3, 0.7):
            for name, off in ((f"c{v}-on", v), (f"c{v}-past", v + 0.01)):
                els.append(element(f"{name}-box", "box", R(48, y, 248, y + 40), len(els)))
                els.append(line_el(name, "span", 88 + off, y + 10 + off, 120, 20, lang, wd["cards"][0], len(els),
                                   parent=f"{name}-box"))
                y += 56
        for name, off in (("out-on", 0.6), ("out-past", 0.61)):
            els.append(element(f"{name}-box", "box", R(333, y, 533, y + 40), len(els)))
            els.append(line_el(name, "span", 413 + off, y + 10, 120, 20, lang, wd["cards"][1], len(els),
                               parent=f"{name}-box"))
            y += 56
        emit(w, f"on-tolerance-{lang}", [wd["script"]], "conformance/generate.py#gen_check_on_tolerance (constructed)",
             page(f"on-tolerance-{lang}", 720, 560, els), contract, exp,
             {"rule_family": "tolerance", "lang": lang, "tolerance": "a deviation equal to the tolerance as written"},
             contract_name="on-tolerance")
        n += 2
    return n


# ---- center: the D2 buttons (measured) ---------------------------------------------------------------
#
# Each case is one D2 group (font × size, 16 buttons) from the Chromium probe: button boxes and label runs
# as the browser laid them out, and the label INK READ ON THE RASTER (page@4x.png, threshold 128). The
# contract centres the label by its ink on the block axis (tolerance 1 px) and by its box on the inline
# axis (0.5 px), and names the three fonts. Expected: from those measurements, |ink centre − button
# centre| > 1 violates, |box centre − button centre| > 0.5 violates; every face is the loaded web font.

TOL_INK_CENTRE = {"value": 1.0, "unit": "css-px",
                  "reason": "one CSS pixel: twice D2's p95 edge error (0.55 px) between analytic and rastered ink"}
D2_FAMILIES = {"plex_ar": "IBM Plex Sans Arabic", "noto_ar": "Noto Sans Arabic", "plex_la": "IBM Plex Sans"}


def gen_check_center(w):
    probe = json.loads((D2 / "results/probe.json").read_text(encoding="utf-8"))
    dpr = probe["dpr"]
    img = np.asarray(Image.open(D2 / "results/page@4x.png").convert("L"))
    width, height = probe["page_css_px"]
    contract = contract_doc(
        "d2-buttons", "Button labels of the D2 page: centred by their ink on the block axis, by their box on the "
        "inline axis, in one of the page's fonts. Tolerances are declared; no default target for Arabic (ADR-0005).",
        [{"id": "label", "select": {"css": ["html > body > button > span"]}}],
        [{"id": "label.block.ink", "applies_to": ["label"], "kind": {"type": "center", "axis": "block", "target": "ink"},
          "tolerance": TOL_INK_CENTRE},
         {"id": "label.inline.box", "applies_to": ["label"], "kind": {"type": "center", "axis": "inline", "target": "box"},
          "tolerance": TOL_RULE},
         {"id": "label.font", "applies_to": ["label"],
          "kind": {"type": "font-identity", "families": sorted(D2_FAMILIES.values())}}],
    )
    groups = {}
    for btn in probe["buttons"]:
        groups.setdefault(btn["id"].rsplit("-", 1)[0], []).append(btn)
    n = 0
    for group, btns in sorted(groups.items()):
        key, size = group.split("-")
        face = {"id": key, "requested": D2_FAMILIES[key], "family": D2_FAMILIES[key], "weight": 400,
                "file": {"kind": "web", "uri": font_ref(key)},
                "sha256": hashlib.sha256(font_source(key).read_bytes()).hexdigest(),
                "units_per_em": load_font(str(font_source(key))).units_per_em}
        els, exp = [], {}
        for k, btn in enumerate(btns):
            bid, lid = f"b-{btn['id']}", f"l-{btn['id']}"
            box, run = R(*btn["box"]), R(*btn["run"])
            ink = R(*measured_ink(img, btn["box"], dpr))
            text = btn["text"]
            script = scripts_of(text)[0]
            d = "rtl" if script == "Arab" else "ltr"
            els.append(element(bid, "box", box, 2 * k, tag="button", anchor=f"html > body > button:nth-of-type({k + 1})"))
            els.append(element(lid, "text", run, 2 * k + 1, parent=bid, tag="span", direction=d,
                               anchor=f"html > body > button:nth-of-type({k + 1}) > span",
                               ink={"rect": ink, "source": "raster"},
                               text=text_block(text, [(0, len(text), script, d, key, int(size))],
                                               [(0, len(text), run, btn["baseline"])])))
            ink_off = (ink["y0"] + ink["y1"]) / 2 - (box["y0"] + box["y1"]) / 2
            box_off = (run["x0"] + run["x1"]) / 2 - (box["x0"] + box["x1"]) / 2
            exp[("label.block.ink", lid)] = "violation" if abs(ink_off) > TOL_INK_CENTRE["value"] else "pass"
            exp[("label.inline.box", lid)] = status(box_off)
            exp[("label.font", lid)] = "pass"
        adapter = {"name": "D2 probe (research/decisive/d2-arabic-ink-in-browser/probe.cjs); label ink read on page@4x.png; "
                   "anchors constructed by conformance/generate.py",
                   "version": "research archive 2026-12-09", "engine": f"Chromium {probe['chromium']}"}
        scene = page(f"d2-{group}", width, height, els, fonts=(face,), adapter=adapter)
        scene["source"]["uri"] = "research/decisive/d2-arabic-ink-in-browser/results/page.html"
        scene["frames"][0]["device_pixel_ratio"] = dpr
        lang = "ar" if key.endswith("_ar") else "la"
        emit(w, f"center-d2-{group}", ["Arab"] if lang == "ar" else ["Latn"],
             f"research/decisive/d2-arabic-ink-in-browser/results/probe.json#{group} + page@4x.png",
             scene, contract, exp,
             {"rule_family": "center", "lang": lang, "violations": sum(v == "violation" for v in exp.values())},
             contract_name="d2-buttons")
        n += 2
    return n


# ---- center in the member's own box (contract 0.3, ADR-0015): the D2 buttons with direct text -----------
#
# The same D2 groups, laid out as the commonest pattern of real interfaces: the label is the button's own
# text, with no inner element. The rule centres the button's ink in the button's own layout box
# (`container: self`). Button boxes as the browser laid them out, ink READ ON THE RASTER (page@4x.png):
# expected violation when |ink centre - box centre| > 1 px, from those measurements, not from the oracle.

def gen_check_center_self(w):
    probe = json.loads((D2 / "results/probe.json").read_text(encoding="utf-8"))
    dpr = probe["dpr"]
    img = np.asarray(Image.open(D2 / "results/page@4x.png").convert("L"))
    width, height = probe["page_css_px"]
    contract = contract_doc(
        "d2-own-box", "D2 buttons whose label is the button's own text: the ink centred in the button's own box "
        "on the block axis (contract 0.3, `container: self`). No default target for Arabic (ADR-0005).",
        [{"id": "button", "select": {"css": ["html > body > button"]}}],
        [{"id": "button.block.ink", "applies_to": ["button"],
          "kind": {"type": "center", "axis": "block", "target": "ink", "container": "self"},
          "tolerance": TOL_INK_CENTRE}],
    )
    groups = {}
    for btn in probe["buttons"]:
        groups.setdefault(btn["id"].rsplit("-", 1)[0], []).append(btn)
    n = 0
    for group, btns in sorted(groups.items()):
        key, size = group.split("-")
        face = {"id": key, "requested": D2_FAMILIES[key], "family": D2_FAMILIES[key], "weight": 400,
                "file": {"kind": "web", "uri": font_ref(key)},
                "sha256": hashlib.sha256(font_source(key).read_bytes()).hexdigest(),
                "units_per_em": load_font(str(font_source(key))).units_per_em}
        els, exp = [], {}
        for k, btn in enumerate(btns):
            bid = f"b-{btn['id']}"
            box, run = R(*btn["box"]), R(*btn["run"])
            ink = R(*measured_ink(img, btn["box"], dpr))
            text = btn["text"]
            script = scripts_of(text)[0]
            d = "rtl" if script == "Arab" else "ltr"
            els.append(element(bid, "text", box, k, tag="button", direction=d,
                               anchor=f"html > body > button:nth-of-type({k + 1})",
                               ink={"rect": ink, "source": "raster"},
                               text=text_block(text, [(0, len(text), script, d, key, int(size))],
                                               [(0, len(text), run, btn["baseline"])])))
            ink_off = (ink["y0"] + ink["y1"]) / 2 - (box["y0"] + box["y1"]) / 2
            exp[("button.block.ink", bid)] = "violation" if abs(ink_off) > TOL_INK_CENTRE["value"] else "pass"
        adapter = {"name": "D2 probe (research/decisive/d2-arabic-ink-in-browser/probe.cjs); button label ink read on "
                   "page@4x.png; labels as the buttons' own text and anchors constructed by conformance/generate.py",
                   "version": "research archive 2026-12-09", "engine": f"Chromium {probe['chromium']}"}
        scene = page(f"d2-own-{group}", width, height, els, fonts=(face,), adapter=adapter)
        scene["source"]["uri"] = "research/decisive/d2-arabic-ink-in-browser/results/page.html"
        scene["frames"][0]["device_pixel_ratio"] = dpr
        lang = "ar" if key.endswith("_ar") else "la"
        emit(w, f"center-self-d2-{group}", ["Arab"] if lang == "ar" else ["Latn"],
             f"research/decisive/d2-arabic-ink-in-browser/results/probe.json#{group} + page@4x.png",
             scene, contract, exp,
             {"rule_family": "center-self", "lang": lang, "violations": sum(v == "violation" for v in exp.values())},
             contract_name="d2-own-box")
        n += 2
    return n


# ---- no-overflow and centring by baseline ------------------------------------------------------------
#
# Four 120×44 buttons (centre line y = 102) with a label each, and a label id the scene lacks:
#   l0: inside, ink inside, baseline at the centre + 5 (the declared offset), centred inline -> all pass
#   l1: ink 2.5 px above the button (marks or an accent) -> ink overflow violates; baseline + 5.25 passes
#   l2: box 3 px past the inline-end of the button, clipped by it; off-centre by 1.5 px; baseline + 7.5;
#       its ink is unknown (font file unavailable) -> layout overflow, baseline and inline violate, ink abstains
#   l3: two lines -> no single baseline, abstains; everything else passes

def gen_check_buttons(w):
    labels = ["l0", "l1", "l2", "l3", "l9"]
    contract = contract_doc(
        "button-labels", "Labels stay inside their buttons, unclipped; their baseline sits 5 px below the centre line.",
        [{"id": "label", "select": {"elements": labels}}],
        [{"id": "label.ink.inside", "applies_to": ["label"], "kind": {"type": "no-overflow", "geometry": "ink"}, "tolerance": TOL_RULE},
         {"id": "label.box.inside", "applies_to": ["label"], "kind": {"type": "no-overflow", "geometry": "layout"}, "tolerance": TOL_RULE},
         {"id": "label.baseline", "applies_to": ["label"],
          "kind": {"type": "center", "axis": "block", "target": "baseline", "offset": {"value": 5, "unit": "css-px"}},
          "tolerance": TOL_RULE},
         {"id": "label.inline", "applies_to": ["label"], "kind": {"type": "center", "axis": "inline", "target": "box"},
          "tolerance": TOL_RULE}],
    )
    n = 0
    for lang in ("ar", "la"):
        wd = WORDS[lang]
        sc, dr = wd["script"], wd["dir"]
        def label(k, rect, ink, lines, clip=None):
            word = wd["cards"][k]
            return element(f"l{k}", "text", rect, 2 * k + 1, parent=f"b{k}", tag="span", direction=dr,
                           anchor=f"#b{k} > span", ink=ink, clip=clip,
                           text=text_block(word, [(0, len(word), sc, dr, "f", 16)], lines))
        bx = [24 + k * 136 for k in range(4)]
        els = []
        for k in range(4):
            els.append(element(f"b{k}", "box", R(bx[k], 80, bx[k] + 120, 124), 2 * k, tag="button"))
            if k == 0:
                els.append(label(0, R(64, 92, 104, 112), R(66, 95, 102, 111), [(0, 3, R(64, 92, 104, 112), 107)]))
            elif k == 1:
                els.append(label(1, R(200, 92, 240, 112), R(202, 77.5, 238, 111), [(0, 3, R(200, 92, 240, 112), 107.25)]))
            elif k == 2:
                els.append(label(2, R(296, 92, 419, 112), {"unknown": "font-file-unavailable"},
                                 [(0, 3, R(296, 92, 419, 112), 109.5)], clip=R(296, 80, 416, 124)))
            else:
                els.append(label(3, R(462, 84, 522, 120), R(464, 86, 520, 118),
                                 [(0, 2, R(462, 84, 522, 102), 98), (2, 4, R(462, 102, 522, 120), 116)]))
        scene = page(f"buttons-{lang}", 576, 200, els)
        exp = {}
        for rule, per in (("label.ink.inside", ["pass", "violation", "abstain", "pass"]),
                          ("label.box.inside", ["pass", "pass", "violation", "pass"]),
                          ("label.baseline", ["pass", "pass", "violation", "abstain"]),
                          ("label.inline", ["pass", "pass", "violation", "pass"])):
            for k, s_ in enumerate(per):
                exp[(rule, f"l{k}")] = s_
            exp[(rule, "l9")] = "abstain"
        emit(w, f"buttons-{lang}", [sc], "conformance/generate.py#gen_check_buttons (constructed)", scene, contract, exp,
             {"rule_family": "no-overflow + center(baseline)", "lang": lang}, contract_name="button-labels")
        n += 2
    return n


# ---- font-identity ----------------------------------------------------------------------------------
#
# Faces with the real fingerprints of the suite's font files, a system fallback whose file is unknown, and
# a face the adapter could not identify. `font.family` allows "IBM Plex Sans Arabic" and "'IBM Plex Sans'"
# (quotes and case do not matter); `font.file` allows the two Plex fingerprints only.
#   t0 Plex only -> pass, pass;  t1 Plex + a fallback family -> family violation, file abstain (unknown
#   fingerprint); t2 a Noto face -> violation, violation; t3 an unidentified face -> abstain, abstain;
#   t4 a box without text -> abstain, abstain

def gen_check_fonts(w):
    sha = {k: hashlib.sha256(font_source(k).read_bytes()).hexdigest() for k in ("plex_ar", "plex_la", "noto_ar", "noto_sans")}
    contract = contract_doc(
        "fonts", "Text set in IBM Plex, by family and by file.",
        [{"id": "text", "select": {"elements": ["t0", "t1", "t2", "t3", "t4"]}}],
        [{"id": "font.family", "applies_to": ["text"],
          "kind": {"type": "font-identity", "families": ["IBM Plex Sans Arabic", "'IBM Plex Sans'"]}},
         {"id": "font.file", "applies_to": ["text"],
          "kind": {"type": "font-identity", "sha256": [sha["plex_ar"], sha["plex_la"]]}}],
    )
    n = 0
    for lang in ("ar", "la"):
        wd = WORDS[lang]
        sc, dr = wd["script"], wd["dir"]
        plex, other = ("plex_ar", "noto_ar") if lang == "ar" else ("plex_la", "noto_sans")
        fallback = "Geeza Pro" if lang == "ar" else "Helvetica"
        faces = [
            {"id": "plex", "requested": D2_FAMILIES[plex], "family": D2_FAMILIES[plex], "weight": 400,
             "file": {"kind": "web", "uri": font_ref(plex)}, "sha256": sha[plex],
             "units_per_em": load_font(str(font_source(plex))).units_per_em},
            {"id": "other", "requested": "Noto Sans Arabic" if lang == "ar" else "Noto Sans",
             "family": "Noto Sans Arabic" if lang == "ar" else "Noto Sans", "weight": 400,
             "file": {"kind": "web", "uri": font_ref(other)}, "sha256": sha[other],
             "units_per_em": load_font(str(font_source(other))).units_per_em},
            {"id": "fallback", "requested": f"{D2_FAMILIES[plex]}, sans-serif", "family": fallback,
             "file": {"kind": "system", "path": f"/System/Library/Fonts/{fallback.replace(' ', '')}.ttc"},
             "sha256": {"unknown": "font-file-unavailable"}, "units_per_em": {"unknown": "font-file-unavailable"}},
            {"id": "unknown", "requested": "sans-serif", "family": {"unknown": "not-computed"}, "file": {"kind": "unresolved"},
             "sha256": {"unknown": "font-file-unavailable"}, "units_per_em": {"unknown": "font-file-unavailable"}},
        ]
        a, b = wd["cards"][0], wd["cards"][1]
        both = f"{a} {b}"
        def t(eid, y, content, runs, order):
            return element(eid, "text", R(48, y, 400, y + 32), order, tag="p", direction=dr, text=text_block(content, runs))
        els = [
            t("t0", 20, a, [(0, len(a), sc, dr, "plex", 20)], 0),
            t("t1", 70, both, [(0, len(a) + 1, sc, dr, "plex", 20), (len(a) + 1, len(both), sc, dr, "fallback", 20)], 1),
            t("t2", 120, b, [(0, len(b), sc, dr, "other", 20)], 2),
            t("t3", 170, b, [(0, len(b), sc, dr, "unknown", 20)], 3),
            element("t4", "box", R(48, 220, 400, 222), 4),
        ]
        scene = page(f"fonts-{lang}", 600, 260, els, fonts=faces)
        exp = {("font.family", "t0"): "pass", ("font.family", "t1"): "violation", ("font.family", "t2"): "violation",
               ("font.family", "t3"): "abstain", ("font.family", "t4"): "abstain",
               ("font.file", "t0"): "pass", ("font.file", "t1"): "abstain", ("font.file", "t2"): "violation",
               ("font.file", "t3"): "abstain", ("font.file", "t4"): "abstain"}
        emit(w, f"fonts-{lang}", [sc], "conformance/generate.py#gen_check_fonts (constructed; fingerprints of conformance/fonts)",
             scene, contract, exp, {"rule_family": "font-identity", "lang": lang}, contract_name="fonts")
        n += 2
    return n


# ---- size-in-tokens with harmonized values and descendants (contract 0.4, ADR-0017 §8) -------------------
#
# A type scale (13, 16, 20, 25, 31 px) and a harmonization whose secondary script is set at 0.84 of the role's
# size: the harmonized sizes 13.44 (body) and 26.04 (heading) px are tokens. The rule `type.harmonized` judges
# the runs in the secondary script against those tokens and every other run against the scale, the runs of the
# elements under a member included; `type.plain` is the same rule without either field (the 0.3 semantics, in a
# 0.4 contract). In the Arabic page the secondary script is Latin; in the Latin page it is Arabic, so neither
# direction of the pair is privileged. Expected, per element:
#   title         own run at 31, a child at the heading's harmonized 26.04: pass / pass (the child is not seen)
#   title-bad     own run at 31, a child at 31, a step of the scale but not a harmonized size: violation / pass
#   lead          a run at 16 and a run of the secondary script at 13.44 in the same element: pass / violation
#   note          only the secondary script, at 13.44: pass / violation
#   note-scale    only the secondary script, at 16 (a step, not its size): violation / pass
#   primary-small the primary script at 13.44 (a harmonized size, not a step): violation / violation
#   empty         no text and no computed size: abstain / abstain

def gen_check_harmonized(w):
    scale = {"id": "type", "unit": "css-px",
             "definition": {"method": "modular", "base": 16, "ratio": 1.25, "min_step": -1, "max_step": 3},
             "rounding": {"step": 1, "mode": "nearest"}}
    tol_size = {"value": 0.01, "unit": "css-px", "reason": "computed font sizes are reported to 1/64 px; this only absorbs float noise"}
    tokens = {f"font.harmonized-size.{r}": {"$type": "dimension", "$value": {"value": v, "unit": "px"}}
              for r, v in (("body", 13.44), ("heading", 26.04))}
    roles = [{"id": "heading", "select": {"elements": ["title", "title-bad"]}},
             {"id": "body", "select": {"elements": ["lead", "note", "note-scale", "primary-small", "empty"]}}]
    rules = [{"id": "type.harmonized", "applies_to": ["heading", "body"],
              "kind": {"type": "size-in-tokens", "property": "font-size", "allowed": {"scales": ["type"]},
                       "harmonized": {"tokens": ["font.harmonized-size.body", "font.harmonized-size.heading"]},
                       "descendants": True}, "tolerance": tol_size},
             {"id": "type.plain", "applies_to": ["heading", "body"],
              "kind": {"type": "size-in-tokens", "property": "font-size", "allowed": {"scales": ["type"]}},
              "tolerance": tol_size}]
    exp_h = {"title": "pass", "title-bad": "violation", "lead": "pass", "note": "pass", "note-scale": "violation",
             "primary-small": "violation", "empty": "abstain"}
    exp_p = {"title": "pass", "title-bad": "pass", "lead": "violation", "note": "violation", "note-scale": "pass",
             "primary-small": "violation", "empty": "abstain"}
    exp = {("type.harmonized", e): v for e, v in exp_h.items()}
    exp.update({("type.plain", e): v for e, v in exp_p.items()})
    n = 0
    for lang, other in (("ar", "la"), ("la", "ar")):
        p, q = WORDS[lang], WORDS[other]
        contract = contract_doc(
            f"harmonized-{lang}", f"Sizes on a scale, and the {q['script']} text of a {p['script']}-first page at its "
            "harmonized sizes (contract 0.4: the harmonized values and the descendants of a size rule).",
            roles, rules, tokens=tokens,
            system={"scales": [scale], "harmonizations": [
                {"id": "harmonization", "primary_script": p["script"], "secondary_script": q["script"],
                 "target": "ink-area", "factor": 0.84}]})
        contract["format"] = "tastir.contract/0.4"
        def own(eid, y, runs, order, parent=None, content=None):
            content = content or "".join(t for t, _ in runs)
            spans, at = [], 0
            for text, (wd, size) in runs:
                spans.append((at, at + len(text), wd["script"], wd["dir"], "f", size))
                at += len(text)
            return element(eid, "text", R(48, y, 480, y + 36), order, parent=parent, tag="p", direction=p["dir"],
                           text=text_block(content, spans))
        pt, qt = p["title"], q["title"]
        els = [
            own("title", 20, [(pt, (p, 31))], 0),
            own("title-s", 56, [(qt, (q, 26.04))], 1, parent="title"),
            own("title-bad", 100, [(pt, (p, 31))], 2),
            own("title-bad-s", 136, [(qt, (q, 31))], 3, parent="title-bad"),
            own("lead", 180, [(p["lead"] + " ", (p, 16)), (q["cards"][0], (q, 13.44))], 4),
            own("note", 230, [(q["lead"], (q, 13.44))], 5),
            own("note-scale", 280, [(q["lead"], (q, 16))], 6),
            own("primary-small", 330, [(p["lead"], (p, 13.44))], 7),
            element("empty", "box", R(48, 380, 480, 382), 8),
        ]
        scene = page(f"harmonized-{lang}", 720, 420, els)
        emit(w, f"harmonized-{lang}", [p["script"], q["script"]],
             "conformance/generate.py#gen_check_harmonized (constructed)", scene, contract, exp,
             {"rule_family": "size-in-tokens", "lang": lang, "contract": "0.4: harmonized, descendants (ADR-0017 §8)"})
        n += 2
    return n


# ---- descendants in another frame (contract 0.4, MR PR.1) ------------------------------------------------
#
# The rule `type.harmonized` of gen_check_harmonized (a scale 13, 16, 20, 25, 31 px; harmonized sizes 13.44 and
# 26.04 px for the secondary script; `descendants`), on members whose inner element lies in a frame of its own
# whose unit is the point (an inset, 1 pt = 4/3 css px, placed at (48, 200) px). The run sizes of the inner
# elements are in points: judged in the root's css px, each is converted from its own frame's unit. Expected,
# with the size each inner run has in css px (an implementation that forgets the conversion inverts each verdict
# of `type.harmonized`; `type.plain` sees the members' own runs alone, all on the scale):
#   card       own 16 px; inner secondary run 10.08 pt = 13.44 px (harmonized)       pass / pass
#   card-big   own 16 px; inner secondary run 13.44 pt = 17.92 px (not harmonized)   violation / pass
#   card-step  own 20 px; inner primary run 15 pt = 20 px (a step)                   pass / pass
#   card-off   own 16 px; inner primary run 16 pt = 21.33 px (not a step)            violation / pass

INSET = {"id": "inset", "parent": "page", "unit": "pt", "y_axis": "down", "transform": [4 / 3, 0, 0, 4 / 3, 48, 200],
         "extent": R(0, 0, 324, 120)}


def mirror_framed_page(scene):
    """The RTL mirror of a constructed page with one inset frame (a diagonal transform, no rotation): the
    root's rectangles reflected about the root extent, the inset's about its own extent, and the inset's
    translation moved so that it lands mirrored on the page. Box directions flip with the page."""
    doc = json.loads(json.dumps(scene))
    root = next(f for f in doc["frames"] if f["id"] == doc["root_frame"])
    root["direction"] = "rtl"
    width = root["extent"]["x0"] + root["extent"]["x1"]
    exts = {f["id"]: f["extent"] for f in doc["frames"]}
    for f in doc["frames"]:
        if f["id"] != doc["root_frame"]:
            a, b, c, d, e, g = f["transform"]
            assert b == 0 and c == 0 and f["parent"] == doc["root_frame"], "a diagonal inset in the root"
            ext = f["extent"]
            f["transform"] = [a, b, c, d, width - e - a * (ext["x0"] + ext["x1"]), g]
    for el in doc["elements"]:
        ext = exts[el["frame"]]
        for g in el["geometry"].values():
            if isinstance(g, dict) and "rect" in g:
                g["rect"] = mirror_rect(g["rect"], ext)
        for line in (el.get("text") or {}).get("lines", []):
            line["layout"] = mirror_rect(line["layout"], ext)
        if el["kind"] in ("box", "group"):
            el["direction"] = "rtl" if el["direction"] == "ltr" else "ltr"
    src = doc["source"]
    src["uri"] = f"{src.get('uri', 'scene')} (synthetic RTL mirror)"
    doc["adapter"]["name"] = f"conformance/generate.py mirror of: {doc['adapter']['name']}"
    return doc


def gen_check_inner_frame(w):
    scale = {"id": "type", "unit": "css-px",
             "definition": {"method": "modular", "base": 16, "ratio": 1.25, "min_step": -1, "max_step": 3},
             "rounding": {"step": 1, "mode": "nearest"}}
    tol_size = {"value": 0.01, "unit": "css-px", "reason": "computed font sizes are reported to 1/64 px; this only absorbs float noise"}
    tokens = {f"font.harmonized-size.{r}": {"$type": "dimension", "$value": {"value": v, "unit": "px"}}
              for r, v in (("body", 13.44), ("heading", 26.04))}
    members = ["card", "card-big", "card-step", "card-off"]
    roles = [{"id": "body", "select": {"elements": members}}]
    rules = [{"id": "type.harmonized", "applies_to": ["body"],
              "kind": {"type": "size-in-tokens", "property": "font-size", "allowed": {"scales": ["type"]},
                       "harmonized": {"tokens": ["font.harmonized-size.body", "font.harmonized-size.heading"]},
                       "descendants": True}, "tolerance": tol_size},
             {"id": "type.plain", "applies_to": ["body"],
              "kind": {"type": "size-in-tokens", "property": "font-size", "allowed": {"scales": ["type"]}},
              "tolerance": tol_size}]
    exp_h = {"card": "pass", "card-big": "violation", "card-step": "pass", "card-off": "violation"}
    exp = {("type.harmonized", e): v for e, v in exp_h.items()}
    exp.update({("type.plain", e): "pass" for e in members})
    n = 0
    for lang, other in (("ar", "la"), ("la", "ar")):
        p, q = WORDS[lang], WORDS[other]
        contract = contract_doc(
            f"inner-frame-{lang}", f"Sizes on a scale, the {q['script']} text of a {p['script']}-first page at its "
            "harmonized sizes, and the inner elements of the members in an inset frame measured in points "
            "(contract 0.4: descendants across frames).",
            roles, rules, tokens=tokens,
            system={"scales": [scale], "harmonizations": [
                {"id": "harmonization", "primary_script": p["script"], "secondary_script": q["script"],
                 "target": "ink-area", "factor": 0.84}]})
        contract["format"] = "tastir.contract/0.4"
        els, order = [], 0
        for i, (eid, own, (wd, inner)) in enumerate((("card", 16, (q, 10.08)), ("card-big", 16, (q, 13.44)),
                                                       ("card-step", 20, (p, 15)), ("card-off", 16, (p, 16)))):
            y = 20 + 44 * i
            text = p["cards"][i]
            els.append(element(eid, "text", R(48, y, 480, y + 36), order, tag="p", direction=p["dir"],
                               text=text_block(text, [(0, len(text), p["script"], p["dir"], "f", own)])))
            inner_text = wd["cards"][i]
            yi = 30 * i
            child = element(f"{eid}-in", "text", R(0, yi, 300, yi + 24), order + 1, parent=eid, tag="span",
                            direction=wd["dir"],
                            text=text_block(inner_text, [(0, len(inner_text), wd["script"], wd["dir"], "f", inner)]))
            child["frame"] = "inset"
            els.append(child)
            order += 2
        scene = page(f"inner-frame-{lang}", 720, 420, els)
        scene["frames"].append(json.loads(json.dumps(INSET)))
        emit(w, f"inner-frame-{lang}", [p["script"], q["script"]],
             "conformance/generate.py#gen_check_inner_frame (constructed)", scene, contract, exp,
             {"rule_family": "size-in-tokens", "lang": lang,
              "contract": "0.4: descendants in an inset frame whose unit is the point (MR, PR.1)"},
             mirror=mirror_framed_page)
        n += 2
    return n


# ---- line-height: normal, measured by the pitch of distinct baselines (MR PR.1) ----------------------------
#
# The leading rule of gen_check_size (the token 24 px and the number 1.5, a ratio of the element's font size) on
# paragraphs whose computed line-height is `normal`, so that the pitch of their lines is measured. The lines of an
# element are listed text node by text node, as the probe reports them: a line that an inline element (a span)
# splits appears once per node, at one baseline. Expected:
#   lead      20 px text; lines at 120 (two nodes), 150, 180: pitch 30 = 1.5 x 20        pass
#   lead-late 20 px text; node lines 240, 270 | 270 | 270, 300: pitch 30                  pass
#   lead-tall 16 px text; lines at 360, 390: pitch 30, allowed 24 and 1.5 x 16 = 24        violation
#   lead-one  16 px text; one line, split in two nodes at 440: no pitch                    abstain
# An implementation that takes the baselines in list order reads a pitch of 0 in `lead`, `lead-late` and
# `lead-one`, and judges it.

def gen_check_normal_leading(w):
    tokens = {"line.height.body": {"$type": "dimension", "$value": {"value": 24, "unit": "px"}},
              "line.ratio": {"$type": "number", "$value": 1.5}}
    members = ["lead", "lead-late", "lead-tall", "lead-one"]
    contract = contract_doc(
        "normal-leading", "Line heights as a token or a ratio, measured on paragraphs whose line-height is normal.",
        [{"id": "leading", "select": {"elements": members}}],
        [{"id": "type.leading", "applies_to": ["leading"],
          "kind": {"type": "size-in-tokens", "property": "line-height",
                   "allowed": {"tokens": ["line.height.body", "line.ratio"]}}, "tolerance": TOL_RULE}],
        tokens=tokens)
    exp = {("type.leading", "lead"): "pass", ("type.leading", "lead-late"): "pass",
           ("type.leading", "lead-tall"): "violation", ("type.leading", "lead-one"): "abstain"}
    n = 0
    for lang in ("ar", "la"):
        wd = WORDS[lang]
        sc, dr = wd["script"], wd["dir"]
        content = " ".join([wd["lead"]] * 3)
        k = len(content)
        c = [0, k // 5, 2 * k // 5, 3 * k // 5, 4 * k // 5, k]

        def par(eid, order, size, lines):
            """`lines`: (start, end, baseline) in the order the text nodes list them."""
            return element(eid, "text", R(48, min(b for *_, b in lines) - 20, 480, max(b for *_, b in lines) + 10),
                           order, tag="p", direction=dr,
                           text=text_block(content, [(0, k, sc, dr, "f", size)],
                                           [(a, z, R(48, b - 20, 480, b + 6), b) for a, z, b in lines]),
                           computed={"line-height": "normal", "font-size": f"{size}px"})
        els = [
            par("lead", 0, 20, [(c[0], c[1], 120), (c[1], c[2], 120), (c[2], c[3], 150), (c[3], k, 180)]),
            par("lead-late", 1, 20, [(c[0], c[1], 240), (c[1], c[2], 270), (c[2], c[3], 270), (c[3], c[4], 270),
                                     (c[4], k, 300)]),
            par("lead-tall", 2, 16, [(c[0], c[2], 360), (c[2], k, 390)]),
            par("lead-one", 3, 16, [(c[0], c[1], 440), (c[1], k, 440)]),
        ]
        scene = page(f"normal-leading-{lang}", 720, 480, els)
        emit(w, f"normal-leading-{lang}", [sc], "conformance/generate.py#gen_check_normal_leading (constructed)",
             scene, contract, exp, {"rule_family": "size-in-tokens", "lang": lang,
                                    "line_height": "normal: the pitch of distinct baselines (MR, PR.1)"},
             contract_name="normal-leading")
        n += 2
    return n


def gen_check_rules(w):
    n = gen_check_align(w) + gen_check_size(w) + gen_check_spacing(w) + gen_check_spacing_unknown(w) \
        + gen_check_on_tolerance(w) + gen_check_escaped_ids(w) + gen_check_zoom(w) + gen_check_center(w) + gen_check_center_self(w) + gen_check_buttons(w) \
        + gen_check_fonts(w) + gen_check_harmonized(w) + gen_check_inner_frame(w) + gen_check_normal_leading(w)
    print(f"check (six rules): {n} cases ({n // 2} LTR + {n // 2} RTL mirrors)")


# ---------------------------------------------------------------- fragment-scene (L1)

FRAGMENTS = ROOT / "conformance/corpus/fragments"
PROBE_PAGES = ROOT / "conformance/probe-pages/pages"
# The probe pages whose fragments the suite keeps (`--capture-fragments` writes them). Left out:
# `astral`, `bidi-line` and `nested-inline` (their lines mix scripts or directions in one piece,
# which the oracle does not itemise), `base-fonts` and `webfonts` (their fonts are not under
# conformance/fonts), `system-font` (like `base-late`: faces without a file), and
# `transform-scale.ref` (the same text as `transform-scale`).
FRAGMENT_PAGES = ["abs-span", "arabic-wrap", "base-late", "br-break", "clip-paint", "flex-direct", "letter-spacing",
                  "marker-sensitive", "rtl-page", "split-text", "transform-scale"]
# The fonts a case may give, by the faces of the fragments.
FRAGMENT_FONTS = ["plex_ar", "noto_ar", "plex_la", "roboto_flex"]
TOL_FRAGMENT = {
    "value": 1e-6, "unit": "css-px",
    "reason": "the ink and control boxes are font-unit bounds (equal to 1e-6 font units between Rust and "
    "HarfBuzz+fontTools, as in measure-text) scaled by the font size over units per em and moved to the pen: "
    "1e-6 CSS px leaves room for float noise and none for a misplaced glyph",
}
TOL_FRAGMENT_VARIED = {
    "value": 1e-4, "unit": "css-px",
    "reason": "a face at a non-default variation location: the outline deltas are summed in f32 by the core and in "
    "f64 by fontTools, at most 3.4e-4 font units on measure-text (1e-3 font units there), i.e. 1.4e-5 CSS px at 40 px; "
    "1e-4 CSS px leaves room for that and none for a misplaced glyph",
}


def capture_fragments():
    """Run the probe on FRAGMENT_PAGES and keep its fragments under conformance/corpus/fragments.

    Needs Node, probe/node_modules and Chromium (scripts/probe.sh). Done once; the fragments are
    then the generator's input, like corpus/plan.json. No path of this machine is kept: file URLs
    under the repository are written as under `file:///tastir/`, and the run's duration as 0.
    """
    FRAGMENTS.mkdir(parents=True, exist_ok=True)
    root_url = ROOT.resolve().as_uri() + "/"
    for name in FRAGMENT_PAGES:
        with tempfile.TemporaryDirectory() as tmp:
            out = Path(tmp) / "fragment.json"
            subprocess.run(["node", "probe/src/cli.ts", str(PROBE_PAGES / f"{name}.html"), "--out", str(out),
                            "--no-system-fonts", "--no-fonts"], cwd=ROOT, check=True, stderr=subprocess.DEVNULL)
            text = out.read_text(encoding="utf-8")
        text = text.replace(root_url, "file:///tastir/")
        fragment = json.loads(text)
        fragment["diagnostics"]["elapsed_ms"] = 0
        flat = json.dumps(fragment, ensure_ascii=False).replace("file:///tastir/", "")
        local = [m for m in (str(ROOT.resolve()), str(Path.home()), "file://", "/Users/", "/Volumes/", "/private/",
                             "/home/", "C:/Users", "C:\\\\Users") if m in flat]
        if local:
            sys.exit(f"{name}: the fragment still names local paths: {local[:3]}")
        (FRAGMENTS / f"{name}.json").write_text(json.dumps(fragment, indent=1, ensure_ascii=False) + "\n",
                                                 encoding="utf-8")
        print(f"captured {name}: {len(fragment['elements'])} elements, {len(fragment['fonts'])} faces")


def fragment_text_scripts(fragment):
    return scripts_of("".join(e["text"]["content"] for e in fragment["elements"] if isinstance(e.get("text"), dict)))


def varied(fragment, key):
    """Whether a face the font `key` draws is set at a non-default variation location."""
    path = font_source(key)
    sha = hashlib.sha256(path.read_bytes()).hexdigest()
    tt = TTFont(path)
    if "fvar" not in tt:
        return False
    default = {a.axisTag: a.defaultValue for a in tt["fvar"].axes}
    for face in fragment["fonts"]:
        if face.get("sha256") != sha:
            continue
        loc = dict(face.get("variations") or {})
        if "wght" not in loc and isinstance(face.get("weight"), (int, float)):
            loc["wght"] = face["weight"]
        if any(default.get(k) != v for k, v in loc.items()):
            return True
    return False


# Synthetic fragments: the edges of the conversion, which real pages rarely show. Each is one text
# element on one or more lines, every face of one font file of the suite, with the rectangle a browser
# would give each code point: the advance of its glyph cluster (HarfBuzz on the stretch of one face), shared
# evenly among the code points of a ligature, rounded to 1/64 px as layout rounds.

def advances(text, stretches, size):
    """{code point index: advance in px} of `text`, each stretch `(start, end, font, rtl)` shaped alone."""
    import uharfbuzz as hb
    out = {}
    for a, b, font, rtl in stretches:
        buf = hb.Buffer()
        buf.add_codepoints([ord(c) if c not in "\t\n" else 0x20 for c in text], a, b - a)
        buf.direction = "rtl" if rtl else "ltr"
        buf.guess_segment_properties()
        hb.shape(font.hb, buf)
        glyphs = {}
        for info, pos in zip(buf.glyph_infos, buf.glyph_positions):
            glyphs[info.cluster] = glyphs.get(info.cluster, 0) + pos.x_advance * size / font.units_per_em
        starts = sorted(glyphs) + [b]
        for k, at in enumerate(starts[:-1]):
            n = starts[k + 1] - at
            out.update({cp: glyphs[at] / n for cp in range(at, at + n)})
    return out


def synthetic_fragment(*, text, lang, direction, faces, segments, lines, size="16px", collapsed=(), drawn=None,
                       letter=0.0, word=0.0, computed=None, zoom=None):
    """`faces`: [(id, font key, weight, variations, kind)]; `segments`: [(start, end, face id)];
    `lines`: [(start, end, baseline)]; `collapsed`: code points without a rectangle; `drawn`: {face id: the
    location the browser draws it at} where that is not its weight and variations; `letter` and `word`: space
    added after every code point, and after every white space."""
    from tastir_oracle.text import load_font
    rtl = direction == "rtl"
    px = (float(size[:-2]) if size.endswith("px") else 16.0) * (zoom or 1.0)
    drawn_by = {}
    for fid, key, weight, variations, _kind in faces:
        axes = {a.axisTag for a in load_font(str(font_source(key))).tt["fvar"].axes} if "fvar" in load_font(str(font_source(key))).tt else ()
        at = (drawn or {}).get(fid) or ({**({"wght": weight} if "wght" in axes else {}), **variations})
        drawn_by[fid] = load_font(str(font_source(key)), at or None)
    any_face = next(iter(drawn_by.values()))
    clusters, x = [], 40.0
    line_boxes = []
    for li, (a, b, baseline) in enumerate(lines):
        cps = list(range(a, b))
        order = list(reversed(cps)) if rtl else cps
        left = x
        # The browser shapes a line: its stretches of one face, up to the white space collapsed at its end.
        stretches, cuts = [], sorted({a, b} | {c for s0, e0, _f in segments for c in (s0, e0) if a < c < b}
                                     | {c + d for c in collapsed for d in (0, 1) if a < c + d < b})
        for s0, e0 in zip(cuts, cuts[1:]):
            fid = next((f for p0, q0, f in segments if p0 <= s0 < q0), None)
            stretches.append((s0, e0, drawn_by.get(fid, any_face), rtl))
        width = advances(text, stretches, px)
        for cp in order:
            w = 0.0 if cp in collapsed else width[cp] + letter + (word if text[cp].isspace() else 0.0)
            at = lambda v: round(v * 64) / 64  # noqa: E731
            rect = None if cp in collapsed else {"x0": at(x), "y0": baseline - 14.0, "x1": at(x + w), "y1": baseline + 4.0}
            clusters.append((cp, {"range": {"start": cp, "end": cp + 1, "unit": "codepoint"}, "rect": rect, "line": li}))
            x += w
        line_boxes.append({"range": {"start": a, "end": b, "unit": "codepoint"},
                           "box": {"x0": left, "y0": baseline - 14.0, "x1": x, "y1": baseline + 4.0},
                           "baseline": baseline})
        x = 40.0
    clusters = [c for _cp, c in sorted(clusters, key=lambda t: t[0])]
    fonts = []
    for fid, key, weight, variations, kind in faces:
        path = font_source(key)
        data = path.read_bytes()
        file = {"kind": kind, "uri": f"file:///tastir/{font_ref(key)}"} if kind == "web" else \
            {"kind": kind, "path": f"/fonts/{FONTS[key][0]}", **({"collection": True} if kind == "system-collection" else {})}
        if kind == "system-collection":
            file["kind"] = "system"
        face = {"id": fid, "family": TTFont(path)["name"].getBestFamilyName(), "weight": weight,
                "variations": variations, "file": file, "units_per_em": TTFont(path)["head"].unitsPerEm}
        face["sha256"] = hashlib.sha256(data).hexdigest() if kind != "unresolved" else \
            {"unknown": "font-file-unavailable", "detail": "system fonts were not resolved"}
        fonts.append(face)
    n = len(text)
    return {
        "format": "tastir.probe-fragment/0.1",
        "source": {"uri": "file:///tastir/synthetic.html", "sha256": "0" * 64},
        "adapter": {"name": "@tastir/probe", "version": "0.2.0", "engine": "synthetic"},
        "page": {"viewport": {"extent": {"x0": 0, "y0": 0, "x1": 800, "y1": 600}, "unit": "css-px"},
                 "device_pixel_ratio": 1, "direction": direction},
        "frames": [{"id": "page", "parent": None, "unit": "css-px", "y_axis": "down", "direction": direction,
                    "transform": [1, 0, 0, 1, 0, 0]}],
        "fonts": fonts,
        "elements": [{
            "id": "#t", "anchor": {"kind": "css-selector", "selector": "#t", "unique": True},
            "tag": "p", "kind": "text", "parent": None, "frame": "page", "paint_order": 1,
            "direction": direction, "language": lang,
            "geometry": {"layout": {"rect": {"x0": 40, "y0": 0, "x1": 400, "y1": 200}, "source": "adapter"}},
            "clip": None, "paint": {"color": "rgb(0, 0, 0)", "background": None, "opacity": 1},
            "computed": {"font-size": size, "direction": direction, **(computed or {})},
            **({"zoom": zoom} if zoom else {}),
            "text": {"content": text, "nodes": [{
                "range": {"start": 0, "end": n, "unit": "codepoint"}, "font": segments[0][2],
                "segments": [{"range": {"start": a, "end": b, "unit": "codepoint"}, "font": f} for a, b, f in segments],
                "lines": line_boxes, "clusters": clusters,
            }]},
        }],
        "diagnostics": {"warnings": []},
    }


AR_EDGE = "حفظ الملف الآن "   # 15 code points: three words and the white space after each
LA_EDGE = "Save the file "     # 14 code points


def edge_cases():
    """(name, scripts, the font the case gives, fragment, what it pins)."""
    ar = dict(text=AR_EDGE, lang="ar", direction="rtl")
    la = dict(text=LA_EDGE, lang="en", direction="ltr")
    web = lambda fid, key, weight=400, variations=None: (fid, key, weight, variations or {}, "web")  # noqa: E731
    out = []

    def case(name, script, key, fragment, note, mutate=None):
        if mutate:
            mutate(fragment)
        out.append((name, [script], key, fragment, note))

    # Two lines (the break at a space), collapsed white space at the ends of each.
    A, L = len(AR_EDGE), len(LA_EDGE)
    for script, base, key, n in (("Arab", ar, "plex_ar", A), ("Latn", la, "plex_la", L)):
        tag = "ar" if script == "Arab" else "la"
        cut = 4 if script == "Arab" else 5
        case(f"wrap-{tag}", script, key,
             synthetic_fragment(**base, faces=[web("font-0", key)], segments=[(0, n, "font-0")],
                                lines=[(0, cut, 30.0), (cut, n, 60.0)], collapsed={cut - 1, n - 1}),
             "two lines; the white space each line ends with is collapsed (no rectangle) and left out of the shaped range")
    # One line drawn by two faces of one variable font: two pieces, each from its own leftmost cluster.
    case("two-faces-ar", "Arab", "noto_ar",
         synthetic_fragment(**ar, faces=[web("font-0", "noto_ar", 400), web("font-1", "noto_ar", 700)],
                            segments=[(0, 4, "font-0"), (4, 10, "font-1"), (10, A, "font-0")],
                            lines=[(0, A, 30.0)]),
         "one line, three pieces where the face changes (wght 400, 700, 400 of Noto Sans Arabic)")
    # A variable face set at wght = its computed weight, and at its explicit variations.
    case("weight-ar", "Arab", "noto_ar",
         synthetic_fragment(**ar, faces=[web("font-0", "noto_ar", 900)], segments=[(0, A, "font-0")],
                            lines=[(0, A, 30.0)]),
         "a variable face with no explicit wght is set at wght = its computed font-weight (900)")
    case("variations-ar", "Arab", "noto_ar",
         synthetic_fragment(**ar, faces=[web("font-0", "noto_ar", 400, {"wght": 700, "wdth": 62.5})],
                            segments=[(0, A, "font-0")], lines=[(0, A, 30.0)]),
         "explicit font-variation-settings (wght 700, wdth 62.5) win over the computed weight")
    case("weight-la", "Latn", "roboto_flex",
         synthetic_fragment(**la, faces=[web("font-0", "roboto_flex", 700)], segments=[(0, L, "font-0")],
                            lines=[(0, L, 30.0)]),
         "a variable Latin face (Roboto Flex) set at wght = its computed font-weight (700)")
    # What makes the ink unknown: the first reason, for the whole element.
    def baseline_unknown(f):
        f["elements"][0]["text"]["nodes"][0]["lines"][1]["baseline"] = {
            "unknown": "adapter-perturbed", "detail": "the marker moved the line"}
    for script, base, key, n in (("Arab", ar, "plex_ar", A), ("Latn", la, "plex_la", L)):
        tag = "ar" if script == "Arab" else "la"
        cut = 4 if script == "Arab" else 5
        case(f"baseline-unknown-{tag}", script, key,
             synthetic_fragment(**base, faces=[web("font-0", key)], segments=[(0, n, "font-0")],
                                lines=[(0, cut, 30.0), (cut, n, 60.0)]),
             "the second line has no baseline (the probe's reason, adapter-perturbed): the element's ink is unknown "
             "with that reason, though its first line was set", baseline_unknown)
    case("size-not-px-ar", "Arab", "plex_ar",
         synthetic_fragment(**ar, faces=[web("font-0", "plex_ar")], segments=[(0, A, "font-0")],
                            lines=[(0, A, 30.0)], size="1.2em"),
         "a computed font-size not in px: not-computed")
    case("no-face-ar", "Arab", "plex_ar",
         synthetic_fragment(**ar, faces=[web("font-0", "plex_ar")], segments=[(0, 9, "font-0")],
                            lines=[(0, A, 30.0)]),
         "clusters 9..15 fall in no segment (no single face drew them): not-computed, after the first piece was set")
    case("unknown-face-ar", "Arab", "plex_ar",
         synthetic_fragment(**ar, faces=[web("font-0", "plex_ar")], segments=[(0, A, "font-9")],
                            lines=[(0, A, 30.0)]),
         "a segment names a face the fragment does not list: not-computed")
    case("unresolved-ar", "Arab", "plex_ar",
         synthetic_fragment(**ar, faces=[("font-0", "plex_ar", 400, {}, "unresolved")], segments=[(0, A, "font-0")],
                            lines=[(0, A, 30.0)]),
         "the probe found no file for the face: font-file-unavailable, whatever font the case gives")
    case("collection-ar", "Arab", "plex_ar",
         synthetic_fragment(**ar, faces=[("font-0", "plex_ar", 400, {}, "system-collection")],
                            segments=[(0, A, "font-0")], lines=[(0, A, 30.0)]),
         "a face inside a font collection is not read, though its file has the font's SHA-256: font-file-unavailable")
    case("system-ar", "Arab", "plex_ar",
         synthetic_fragment(**ar, faces=[("font-0", "plex_ar", 400, {}, "system")], segments=[(0, A, "font-0")],
                            lines=[(0, A, 30.0)]),
         "a system font the probe resolved to a single-face file takes the bytes of its SHA-256")

    def no_lines(f):
        f["elements"][0]["text"]["nodes"][0]["lines"] = None
    case("lines-unknown-ar", "Arab", "plex_ar",
         synthetic_fragment(**ar, faces=[web("font-0", "plex_ar")], segments=[(0, A, "font-0")],
                            lines=[(0, A, 30.0)]),
         "the probe could not tell the node's lines: unsupported-by-adapter", no_lines)

    def no_box(f):
        f["elements"][0]["text"]["nodes"][0]["lines"][0]["box"] = {"unknown": "not-computed"}
    case("box-unknown-ar", "Arab", "plex_ar",
         synthetic_fragment(**ar, faces=[web("font-0", "plex_ar")], segments=[(0, A, "font-0")],
                            lines=[(0, A, 30.0)]),
         "a line without a box is not a line of the scene: unsupported-by-adapter", no_box)
    case("not-given-ar", "Arab", None,
         synthetic_fragment(**ar, faces=[web("font-0", "plex_ar")], segments=[(0, A, "font-0")],
                            lines=[(0, A, 30.0)]),
         "no font given: the face is unavailable (font-file-unavailable), as when its file is missing")

    # What CSS does to a text that its font does not: the clusters are where the browser put them, and the ink is
    # given only where the shaping agrees.
    for script, base, key, n in (("Arab", ar, "plex_ar", A), ("Latn", la, "plex_la", L)):
        tag = "ar" if script == "Arab" else "la"
        one = dict(faces=[web("font-0", key)], segments=[(0, n, "font-0")], lines=[(0, n, 30.0)])
        text = base["text"]
        feed = text.index(" ")
        case(f"letter-spacing-{tag}", script, key,
             synthetic_fragment(**base, **one, letter=2.0, computed={"letter-spacing": "2px"}),
             "2 px after every letter: no word is where the font puts it, so the ink is not-computed and the run has "
             "its text and face alone")
        case(f"justified-{tag}", script, key,
             synthetic_fragment(**base, **one, word=12.5, computed={"text-align": "justify"}),
             "12.5 px more at every space: each word is where the font puts it, from its own first cluster")
        case(f"source-line-feed-{tag}", script, key,
             synthetic_fragment(**{**base, "text": text[:feed] + "\n" + text[feed + 1:]}, **one),
             "a line feed in the source between two words, collapsed to a space: it ends no paragraph")

        def hanging(f):
            # As the browser gives it: no width, at the end of the line.
            last = f["elements"][0]["text"]["nodes"][0]["clusters"][-1]
            edge = 40.0 if f["page"]["direction"] == "rtl" else f["elements"][0]["text"]["nodes"][0]["lines"][0]["box"]["x1"]
            last["rect"] = {"x0": edge, "y0": 16.0, "x1": edge, "y1": 34.0}
        case(f"hanging-space-{tag}", script, key,
             synthetic_fragment(**base, **one, collapsed={n - 1}),
             "the space a line ends with has a rectangle of no width: it is left out, and moves nothing", hanging)
        case(f"features-{tag}", script, key,
             synthetic_fragment(**base, **one, computed={"font-feature-settings": '"ss01", "kern" 1'}),
             "a stylistic set the core does not apply: the advances may agree, the glyphs may not (not-computed)")
        case(f"default-features-{tag}", script, key,
             synthetic_fragment(**base, **one, computed={"font-feature-settings": '"kern" 1, "liga" on, "smcp" 0'}),
             "default features asked on and another asked off is what every shaper does: the ink is given")
        case(f"zoom-{tag}", script, key,
             synthetic_fragment(**base, **one, zoom=1.5),
             "under zoom 1.5 the text is drawn at 24 px, its computed font-size 16 px")

        def faked(which):
            def mutate(f):
                f["fonts"][0]["synthesis"] = {"bold": which == "bold", "italic": which == "italic"}
            return mutate
        case(f"synthesised-{tag}", script, key, synthetic_fragment(**base, **one),
             "a bold the browser synthesised keeps the advances and thickens the ink: not-computed",
             faked("bold" if script == "Arab" else "italic"))

        def short_box(f):
            f["elements"][0]["geometry"]["layout"]["rect"].update(
                {"x0": 100} if f["page"]["direction"] == "rtl" else {"x1": 100})
        case(f"ellipsis-{tag}", script, key,
             synthetic_fragment(**base, **one, computed={"text-overflow": "ellipsis", "overflow-x": "hidden"}),
             "a line longer than its box, whose end the browser replaces by an ellipsis: not-computed", short_box)

    def declared(f):
        f["fonts"][0]["font_face"] = {"family": "noto_ar", "weight": "400 600", "style": "normal", "stretch": "normal", "unicode_range": ""}
    case("declared-weight-ar", "Arab", "noto_ar",
         synthetic_fragment(**ar, faces=[web("font-0", "noto_ar", 900)], segments=[(0, A, "font-0")],
                            lines=[(0, A, 30.0)], drawn={"font-0": {"wght": 600}}),
         "font-weight 900 from a face whose rule declares 400 to 600 is drawn at wght 600", declared)
    return out


def gen_fragment_scene(w, rust):
    from tastir_oracle.check import Unsupported
    from tastir_oracle.fragment import fragment_scene
    n, skipped = 0, []

    def emit(case_id, scripts, source, fragment, fragment_ref, key, note):
        nonlocal n
        tol = TOL_FRAGMENT_VARIED if key and varied(fragment, key) else TOL_FRAGMENT
        abs_inp = {"fragment": fragment}
        rel_inp = {"fragment": fragment_ref}
        if key:
            abs_inp["font"], rel_inp["font"] = str(font_source(key)), font_ref(key)
        out = fragment_scene(abs_inp)
        tolerance = {"elements": tol}
        rust.compare(case_id, "fragment-scene", abs_inp, out, tolerance)
        w.json(f"cases/fragment-scene/{case_id}.json", {
            "id": case_id,
            "kind": "fragment-scene",
            "scripts": scripts,
            "source": source,
            "input": rel_inp,
            "expected": out,
            "tolerance": tolerance,
            "annotations": {"note": note, "cross_checked_against": "tastir conformance-impl (Rust)"},
        })
        n += 1

    for name in FRAGMENT_PAGES:
        ref = f"conformance/corpus/fragments/{name}.json"
        fragment = json.loads((ROOT / ref).read_text(encoding="utf-8"))
        shas = {f["sha256"] for f in fragment["fonts"] if isinstance(f.get("sha256"), str)}
        keys = [k for k in FRAGMENT_FONTS if hashlib.sha256(font_source(k).read_bytes()).hexdigest() in shas]
        for key in keys or [None]:
            try:
                fragment_scene({"fragment": fragment, **({"font": str(font_source(key))} if key else {})})
            except Unsupported as e:
                skipped.append(f"{name}/{key}: {e}")
                continue
            # The scripts of what the given font draws (a case counts for the script it measures).
            drawn = scripts_of("".join(fragment_scene_drawn(fragment, key))) if key else fragment_text_scripts(fragment)
            emit(f"fs-{name}-{key or 'none'}", drawn or fragment_text_scripts(fragment),
                 f"conformance/probe-pages/pages/{name}.html", fragment, {"$ref": ref}, key,
                 f"the probe's fragment of conformance/probe-pages/pages/{name}.html (Chromium), "
                 f"{'with ' + FONTS[key][0] if key else 'with no font given'}")
    for name, scripts, key, fragment, note in edge_cases():
        emit(f"fs-edge-{name}", scripts, "conformance/generate.py#edge_cases", fragment, fragment, key, note)
    print(f"fragment-scene: {n} cases; not kept (the oracle does not itemise them): {skipped}")


def fragment_scene_drawn(fragment, key):
    """The text drawn by the faces of font `key`, by the segments of every text node."""
    sha = hashlib.sha256(font_source(key).read_bytes()).hexdigest()
    ids = {f["id"] for f in fragment["fonts"] if f.get("sha256") == sha}
    for e in fragment["elements"]:
        text = e.get("text")
        if not isinstance(text, dict):
            continue
        for node in text.get("nodes") or []:
            segs = node.get("segments") or [{"range": node.get("range"), "font": node.get("font")}]
            for s in segs:
                if s.get("font") in ids and isinstance(s.get("range"), dict):
                    yield text["content"][s["range"]["start"]:s["range"]["end"]]


# ---------------------------------------------------------------- main

def generate(out):
    w = Writer(out)
    gen_fonts(w)
    rust = RustCheck()
    try:
        gen_measure_text(w, rust)
        gen_glyph_bounds(w, rust)
        gen_mark_split(w, rust)
        gen_script_ink(w, rust)
        gen_plan(w, rust)
        gen_plan_column_limit(w, rust)
        gen_fragment_scene(w, rust)
    finally:
        rust.impl.close()
    rust.finish()
    gen_ink_prediction(w)
    gen_outline_moments(w)
    gen_check(w)
    gen_check_rules(w)


def tree(path):
    return {p.relative_to(path).as_posix(): p.read_bytes() for d in GENERATED if (path / d).exists()
            for p in sorted((path / d).rglob("*")) if p.is_file()}


def main():
    ap = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    ap.add_argument("--check", action="store_true", help="generate to a temp dir and compare, without rewriting")
    ap.add_argument("--capture-fragments", action="store_true",
                    help="run the probe on the pages of fragment-scene and keep their fragments (needs Chromium)")
    args = ap.parse_args()
    if args.capture_fragments:
        capture_fragments()
        return
    if not args.check:
        generate(ROOT / "conformance")
        return
    with tempfile.TemporaryDirectory() as tmp:
        generate(Path(tmp))
        fresh, current = tree(Path(tmp)), tree(ROOT / "conformance")
    diff = sorted(k for k in set(fresh) | set(current) if fresh.get(k) != current.get(k))
    if diff:
        sys.exit(f"conformance/ differs from a fresh generation in {len(diff)} files, first: {diff[:5]}")
    print(f"consistent: {len(fresh)} generated files identical to a fresh generation")


if __name__ == "__main__":
    main()
