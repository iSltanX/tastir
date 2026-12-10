#!/usr/bin/env python3
"""The conformance suite's protocol, answered by the Python binding (roadmap P2.3).

    <python with `tastir` installed> -I tools/conformance-py.py

An adapter for conformance/run.py (`--impl "<python> -I tools/conformance-py.py"`): it reads the
runner's JSON Lines requests on stdin and writes its responses on stdout, calling the built binding
(`maturin develop`, crates/tastir-py).

  * `check` cases call `tastir.check(scene, contract)` and project `{findings: [{rule, element,
    status}]}` from the Findings document (strings only, so no number is formatted here).
  * `measure-text` cases call `tastir.measure_text(font, text, variations)`, whose compact JSON text
    is spliced into the response unchanged.
  * `plan` cases call `tastir.plan(intent, profile)` (the intent's fonts read from the working
    directory, the repository root) and project the protocol's output from the tastir.plan/0.1 report
    as `tastir_conformance::plan_output` does; the report's numbers are kept as the literals the engine
    wrote, so no number is formatted here either.
  * every other kind, and `capabilities`, goes to `tastir.Conformance().handle_line`, the same code
    `tastir conformance-impl` runs, and its line is passed through verbatim.

So the bytes written equal the bytes `tastir conformance-impl` writes, which `scripts/conformance.sh`
checks with `cmp` on the runner's `--record` files. Standard library and `tastir` only.
"""
import json
import sys

import tastir

STATUSES = ("violation", "pass", "abstain")


def dump(value):
    return json.dumps(value, ensure_ascii=False, separators=(",", ":"), sort_keys=True)


def check_response(request):
    inp = request.get("input") or {}
    rid = request.get("id")
    for name in ("scene", "contract"):
        if name not in inp:
            return dump({"id": rid, "error": f"input has no `{name}`"})
    try:
        doc = json.loads(tastir.check(inp["scene"], inp["contract"]))
    except ValueError as e:
        return dump({"id": rid, "error": str(e)})
    findings = []
    for f in doc["findings"]:
        status = f["outcome"]["status"]
        if status not in STATUSES:
            return dump({"id": rid, "error": f"unknown status {status!r}"})
        findings.append({"rule": f["rule"], "element": f["elements"][0] if f["elements"] else "", "status": status})
    return dump({"id": rid, "output": {"findings": findings}})


# ---------------------------------------------------------------- plan: the report projected as Rust projects it

PLAN_METHODS = ("type-scale.role-size/1", "line-height.ink-collision-free/1", "harmonization.ink-match/1",
                "min-font-size.harmonized/1",
                "line-length.estimate/1", "line-count.estimate/1", "grid.integer-solve/1", "grid.adds-up/1",
                "integer-grid.declared/1", "spacing.from-base-unit/1", "rhythm-multiple.declared/1")
PLAN_UNPLANNED_KINDS = ("token", "scale", "harmonization", "spacing", "rhythm", "grid")


class Num(str):
    """A number as the engine wrote it: kept as its literal, so it is written back unchanged."""


def raw_loads(text):
    return json.loads(text, parse_float=Num, parse_int=Num)


def raw_dumps(v):
    """Compact JSON with sorted keys (the engine's own form), numbers written as they were read."""
    if isinstance(v, Num):
        return str(v)
    if v is None:
        return "null"
    if v is True or v is False:
        return "true" if v else "false"
    if isinstance(v, str):
        return json.dumps(v, ensure_ascii=False)
    if isinstance(v, list):
        return "[" + ",".join(raw_dumps(x) for x in v) + "]"
    return "{" + ",".join(json.dumps(k, ensure_ascii=False) + ":" + raw_dumps(v[k]) for k in sorted(v)) + "}"


def plan_output(report):
    """The `plan` case output of a plan report (tastir_conformance::plan_output, written again here from
    its documentation: the same selection, the report's own numbers)."""
    contract = report["contract"]
    tokens = {path: [t["$value"]["value"], t["$value"]["unit"]] for path, t in contract.get("tokens", {}).items()
              if path.startswith(("font.size.", "font.harmonized-size.", "line-height.")) and t["$type"] == "dimension"}
    harms = contract.get("system", {}).get("harmonizations", [])
    facts = {}
    for d in contract.get("derivations", []):
        named = {f["name"]: f["value"] for f in d.get("facts", [])}
        if named:
            facts[d["id"]] = named
    q = lambda x: None if x is None else [x["value"], x["unit"]]  # noqa: E731
    methods = {d["id"]: d["method"] for d in contract.get("derivations", [])}
    method = lambda p: methods.get(p.get("provenance", {}).get("derivation"))  # noqa: E731
    system = contract.get("system", {})
    grids = {g["id"]: [g["unit"], g["container_inline_size"], g["columns"], g["column_width"], g["gutter"],
                       g["margin_inline_start"], g["margin_inline_end"], method(g)] for g in system.get("grids", [])}
    spacing = [[s["unit"], s["base"], s["multiples"], method(s)] for s in system.get("spacing", [])]
    rhythm = [[r["unit"], r["step"], r["origin"], method(r)] for r in system.get("rhythms", [])]
    return {
        "tokens": tokens,
        "harmonization": harms[0]["factor"] if harms else None,
        "facts": facts,
        "feasibility": [[f["constraint"], f.get("subject"), f["status"], f.get("reason"), q(f.get("value")), q(f.get("limit"))]
                        for f in report.get("feasibility", []) if f["method"] in PLAN_METHODS],
        "unplanned": [[u["kind"], u["id"], u["reason"], u.get("method")]
                      for u in report.get("unplanned", []) if u["kind"] in PLAN_UNPLANNED_KINDS],
        "grids": grids,
        "spacing": spacing[0] if spacing else None,
        "rhythm": rhythm[0] if rhythm else None,
    }


def plan_response(request):
    inp = request.get("input") or {}
    rid = request.get("id")
    for name in ("intent", "profile"):
        if name not in inp:
            return dump({"id": rid, "error": f"input has no `{name}`"})
    try:
        report = raw_loads(tastir.plan(inp["intent"], inp["profile"]))
    except ValueError as e:
        return dump({"id": rid, "error": str(e)})
    return '{"id":' + json.dumps(rid, ensure_ascii=False) + ',"output":' + raw_dumps(plan_output(report)) + "}"


def measure_text_response(request):
    inp = request["input"]
    rid = request.get("id")
    try:
        output = tastir.measure_text(inp["font"], inp["text"], inp.get("variations"))
    except (ValueError, KeyError, TypeError) as e:
        return dump({"id": rid, "error": str(e)})
    # The output is compact JSON text from the engine: spliced in, not parsed and written again.
    return '{"id":' + json.dumps(rid, ensure_ascii=False) + ',"output":' + output + "}"


def main():
    sys.stdin.reconfigure(encoding="utf-8")
    sys.stdout.reconfigure(encoding="utf-8")
    imp = tastir.Conformance()
    for line in sys.stdin:
        if not line.strip():
            continue
        try:
            request = json.loads(line)
        except ValueError:
            request = None
        kind = request.get("kind") if isinstance(request, dict) else None
        if kind == "check":
            out = check_response(request)
        elif kind == "plan":
            out = plan_response(request)
        elif kind == "measure-text" and isinstance(request.get("input"), dict) \
                and isinstance(request["input"].get("font"), str) and isinstance(request["input"].get("text"), str):
            out = measure_text_response(request)
        else:
            out = imp.handle_line(line.rstrip("\n"))
        sys.stdout.write(out + "\n")
        sys.stdout.flush()


if __name__ == "__main__":
    main()
