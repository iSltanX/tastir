"""A deliberately wrong implementation, to prove the runner rejects what it should.

It is the oracle with three injected mistakes: `measure-text` and `glyph-bounds` return the control box
as the ink box (the confusion ADR-0005 forbids; every `glyph-bounds` case is a glyph where the two
differ), and every `check` result has its first status flipped (pass <-> violation). `ink-prediction`,
`mark-split` and `script-ink` are left correct, so a partial failure is visible too.

    python3 conformance/run.py --impl "python3 -I conformance/impls/broken.py"
"""
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[2] / "oracle"))

from lutea_oracle import __main__ as oracle  # noqa: E402


def broken_measure_text(inp):
    out = oracle.measure_text(inp)
    out["ink"] = out["control"]
    return out


def broken_glyph_bounds(inp):
    out = oracle.glyph_bounds(inp)
    out["ink"] = out["control"]
    return out


def broken_check(inp):
    out = oracle.check(inp)
    if out["findings"]:
        first = out["findings"][0]
        first["status"] = "violation" if first["status"] == "pass" else "pass"
    return out


oracle.HANDLERS["measure-text"] = broken_measure_text
oracle.HANDLERS["glyph-bounds"] = broken_glyph_bounds
oracle.HANDLERS["check"] = broken_check

if __name__ == "__main__":
    oracle.main()
