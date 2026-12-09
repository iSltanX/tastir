#!/usr/bin/env python3
"""The conformance suite's protocol, answered by the Python binding (roadmap P2.3).

    <python with `lutea` installed> -I tools/conformance-py.py

An adapter for conformance/run.py (`--impl "<python> -I tools/conformance-py.py"`): it reads the
runner's JSON Lines requests on stdin and writes its responses on stdout, calling the built binding
(`maturin develop`, crates/lutea-py).

  * `check` cases call `lutea.check(scene, contract)` and project `{findings: [{rule, element,
    status}]}` from the Findings document (strings only, so no number is formatted here).
  * `measure-text` cases call `lutea.measure_text(font, text, variations)`, whose compact JSON text
    is spliced into the response unchanged.
  * every other kind, and `capabilities`, goes to `lutea.Conformance().handle_line`, the same code
    `lutea conformance-impl` runs, and its line is passed through verbatim.

So the bytes written equal the bytes `lutea conformance-impl` writes, which `scripts/conformance.sh`
checks with `cmp` on the runner's `--record` files. Standard library and `lutea` only.
"""
import json
import sys

import lutea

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
        doc = json.loads(lutea.check(inp["scene"], inp["contract"]))
    except ValueError as e:
        return dump({"id": rid, "error": str(e)})
    findings = []
    for f in doc["findings"]:
        status = f["outcome"]["status"]
        if status not in STATUSES:
            return dump({"id": rid, "error": f"unknown status {status!r}"})
        findings.append({"rule": f["rule"], "element": f["elements"][0] if f["elements"] else "", "status": status})
    return dump({"id": rid, "output": {"findings": findings}})


def measure_text_response(request):
    inp = request["input"]
    rid = request.get("id")
    try:
        output = lutea.measure_text(inp["font"], inp["text"], inp.get("variations"))
    except (ValueError, KeyError, TypeError) as e:
        return dump({"id": rid, "error": str(e)})
    # The output is compact JSON text from the engine: spliced in, not parsed and written again.
    return '{"id":' + json.dumps(rid, ensure_ascii=False) + ',"output":' + output + "}"


def main():
    sys.stdin.reconfigure(encoding="utf-8")
    sys.stdout.reconfigure(encoding="utf-8")
    imp = lutea.Conformance()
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
        elif kind == "measure-text" and isinstance(request.get("input"), dict) \
                and isinstance(request["input"].get("font"), str) and isinstance(request["input"].get("text"), str):
            out = measure_text_response(request)
        else:
            out = imp.handle_line(line.rstrip("\n"))
        sys.stdout.write(out + "\n")
        sys.stdout.flush()


if __name__ == "__main__":
    main()
