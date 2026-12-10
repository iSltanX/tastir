"""Rebuild the subset font that pages/webfonts.html embeds in a data: URL, and write it into the page.

The subset holds the glyphs of «Font from a data URL.» from IBM Plex Sans (conformance/fonts/IBMPlexSans-Regular.otf,
SIL Open Font License 1.1), with every layout feature and every name kept, as fontTools 4.69.1 subsets them. It is a
modified version of the font, so it does not carry the Reserved Font Name «Plex», nor a project name: the family is
«Probe Data Subset» and the PostScript name `ProbeDataSubset` (names 1, 3, 4 and 6, and the CFF FontName, FullName and
FamilyName). The copyright (name 0, CFF Copyright) and the trademark notice (name 7) stay, as the licence asks.
head.modified is set to the source font's, so the same fontTools gives the same bytes.

Run from the repository root with the research Python (fontTools 4.69.1):
    research/.venv/bin/python -I conformance/probe-pages/fonts/make_data_subset.py
It prints the subset's SHA-256 and its name table; the probe tests recompute the hash from the page.
"""
import base64
import hashlib
import io
import re
import sys
from pathlib import Path

from fontTools import subset
from fontTools.ttLib import TTFont

ROOT = Path(__file__).resolve().parents[3]
SOURCE = ROOT / "conformance/fonts/IBMPlexSans-Regular.otf"
PAGE = ROOT / "conformance/probe-pages/pages/webfonts.html"
TEXT = "Font from a data URL."
FAMILY = "Probe Data Subset"
POSTSCRIPT = "ProbeDataSubset"
NAMES = {1: FAMILY, 3: POSTSCRIPT, 4: FAMILY, 6: POSTSCRIPT}


def build() -> bytes:
    font = TTFont(SOURCE)
    modified = font["head"].modified
    sub = subset.Subsetter(options=subset.Options(layout_features=["*"], name_IDs=["*"]))
    sub.populate(text=TEXT)
    sub.subset(font)
    for rec in font["name"].names:
        if rec.nameID in NAMES:
            rec.string = NAMES[rec.nameID]
    cff = font["CFF "].cff
    cff.fontNames = [POSTSCRIPT]
    top = cff.topDictIndex[0]
    top.FullName = FAMILY
    top.FamilyName = FAMILY
    font.recalcTimestamp = False
    font["head"].modified = modified
    out = io.BytesIO()
    font.save(out)
    return out.getvalue()


def main() -> None:
    data = build()
    page = PAGE.read_text(encoding="utf-8")
    pattern = re.compile(r"(data:font/otf;base64,)[A-Za-z0-9+/=]+")
    if len(pattern.findall(page)) != 1:
        sys.exit(f"{PAGE}: expected exactly one data:font/otf URL")
    PAGE.write_text(pattern.sub(lambda m: m.group(1) + base64.b64encode(data).decode("ascii"), page), encoding="utf-8")
    print(f"{len(data)} bytes, sha256 {hashlib.sha256(data).hexdigest()}")
    for rec in TTFont(io.BytesIO(data))["name"].names:
        print(f"  name {rec.nameID:>3}: {rec.toUnicode()}")


if __name__ == "__main__":
    main()
