"""A deliberately wrong implementation, to prove the runner rejects what it should.

It is the oracle with seven injected mistakes: `measure-text` and `glyph-bounds` return the control box
as the ink box (the confusion ADR-0005 forbids; every `glyph-bounds` case is a glyph where the two
differ), every `check` result has its first status flipped (pass <-> violation), `outline-moments`
returns the centre of the control box as the centroid (the box centre is not the centre of mass), and
`plan` sets every planned line height at 1.2 times the font size, the common default ADR-0017 measures
against (a declared line height is left as declared). Its geometry is wrong twice, as ADR-0018 forbids:
a grid with no whole solution is reported feasible (a solver that rounds and says nothing), and the
spacing scale taken from the base unit is a hand-picked list instead of every whole multiple.
`ink-prediction`, `mark-split` and `script-ink` are left correct, so a partial failure is visible too.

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


def broken_moments(inp):
    out = oracle.outline_moments(inp)
    points = [(seg[i], seg[i + 1]) for seg in inp["path"] for i in range(1, len(seg) - 1, 2)]
    if out["centroid"] is not None and points:
        xs, ys = [p[0] for p in points], [p[1] for p in points]
        upem = inp["units_per_em"]
        out["centroid"] = [(min(xs) + max(xs)) / 2 / upem, (min(ys) + max(ys)) / 2 / upem]
    return out


def broken_geometry(out):
    for item in out["feasibility"]:
        if item[0].startswith("grid.") and item[3] == "not-an-integer":
            item[2], item[3] = "feasible", None
    if out["spacing"] and out["spacing"][3] == "spacing.from-base-unit/1":
        out["spacing"][2] = [1, 2, 3, 4, 6, 8]


def broken_plan(inp):
    out = oracle.plan(inp)
    broken_geometry(out)
    declared = {r["id"] for r in inp["intent"].get("roles", []) if "line_height" in r}
    for path, (value, unit) in list(out["tokens"].items()):
        role = path.removeprefix("font.size.")
        if path.startswith("font.size.") and role not in declared and f"line-height.{role}" in out["tokens"]:
            out["tokens"][f"line-height.{role}"] = [1.2 * value, unit]
    return out


oracle.HANDLERS["plan"] = broken_plan
oracle.HANDLERS["measure-text"] = broken_measure_text
oracle.HANDLERS["glyph-bounds"] = broken_glyph_bounds
oracle.HANDLERS["check"] = broken_check
oracle.HANDLERS["outline-moments"] = broken_moments

if __name__ == "__main__":
    oracle.main()
