#!/usr/bin/env python3
"""The conformance suite's protocol, spoken through the MCP server (roadmap P2.3).

    python3 tools/conformance-mcp.py target/release/tastir

An adapter for conformance/run.py (`--impl "python3 tools/conformance-mcp.py <tastir>"`): it reads the
runner's JSON Lines requests on stdin, turns each into an MCP `tools/call` on `tastir mcp
--conformance` (a child process, JSON-RPC over its stdin and stdout), and writes the runner's JSON
Lines responses on stdout. Standard library only.

  * `check` cases go through the public `check` tool, with the case's scene and contract as the
    tool's arguments. The tool answers with the Findings document; the response the protocol wants
    (`{findings: [{rule, element, status}]}`, the subject being the finding's first element) is
    projected from it here, from strings alone, so no number is formatted by this adapter.
  * `plan` cases go through the public `plan` tool, with the case's intent and profile inline (the
    intent's fonts are read relative to the server's working directory, the repository root). The
    tool answers with the tastir.plan/0.1 report; the protocol's output is projected from it here as
    `tastir_conformance::plan_output` does, the report's numbers kept as the literals the engine wrote.
  * Every other kind, and `capabilities`, has no public tool (they measure fonts and outlines, not
    pages): they go through the `conformance` tool, which the server offers only under
    `--conformance`, and its answer line is passed through verbatim.

So the bytes this adapter writes equal the bytes `tastir conformance-impl` writes, which
`scripts/conformance.sh` checks with `cmp` on the runner's `--record` files.
"""
import json
import subprocess
import sys

STATUSES = ("violation", "pass", "abstain")


class Mcp:
    """A minimal MCP client over a child process: one JSON message per line."""

    def __init__(self, argv):
        self.proc = subprocess.Popen(argv, stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True,
                                     encoding="utf-8", bufsize=1)
        self.next_id = 0
        init = self.request("initialize", {
            "protocolVersion": "2025-11-25", "capabilities": {},
            "clientInfo": {"name": "tastir-conformance-mcp", "version": "0"}})
        if init.get("protocolVersion") != "2025-11-25":
            sys.exit(f"the MCP server answered with protocol version {init.get('protocolVersion')!r}")
        self.send({"jsonrpc": "2.0", "method": "notifications/initialized"})

    def send(self, message):
        self.proc.stdin.write(json.dumps(message, ensure_ascii=False, separators=(",", ":")) + "\n")
        self.proc.stdin.flush()

    def request(self, method, params):
        self.next_id += 1
        self.send({"jsonrpc": "2.0", "id": self.next_id, "method": method, "params": params})
        line = self.proc.stdout.readline()
        if not line:
            sys.exit("the MCP server closed its output")
        reply = json.loads(line)
        if reply.get("id") != self.next_id:
            sys.exit(f"MCP reply for id {reply.get('id')!r}, expected {self.next_id}")
        if "error" in reply:
            raise RuntimeError(reply["error"].get("message", "MCP error"))
        return reply["result"]

    def call(self, name, arguments):
        """The first text block of a tool's result, and whether the tool reported an error."""
        result = self.request("tools/call", {"name": name, "arguments": arguments})
        return result["content"][0]["text"], bool(result.get("isError"))

    def close(self):
        try:
            self.proc.stdin.close()
            self.proc.wait(timeout=10)
        except Exception:  # noqa: BLE001
            self.proc.kill()


def dump(value):
    return json.dumps(value, ensure_ascii=False, separators=(",", ":"), sort_keys=True)


def check_response(mcp, request):
    """The protocol's answer to a `check` case, from the public `check` tool."""
    inp = request.get("input") or {}
    rid = request.get("id")
    if "scene" not in inp or "contract" not in inp:
        missing = "scene" if "scene" not in inp else "contract"
        return dump({"id": rid, "error": f"input has no `{missing}`"})
    text, is_error = mcp.call("check", {"scene": inp["scene"], "contract": inp["contract"], "max_bytes": 0})
    if is_error:
        return dump({"id": rid, "error": text.strip()})
    doc = json.loads(text)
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


def plan_response(mcp, request):
    """The protocol's answer to a `plan` case, from the public `plan` tool."""
    inp = request.get("input") or {}
    rid = request.get("id")
    for name in ("intent", "profile"):
        if name not in inp:
            return dump({"id": rid, "error": f"input has no `{name}`"})
    text, is_error = mcp.call("plan", {"intent": inp["intent"], "profile": inp["profile"], "max_bytes": 0})
    if is_error:
        return dump({"id": rid, "error": text.strip()})
    report = raw_loads(text)
    return '{"id":' + json.dumps(rid, ensure_ascii=False) + ',"output":' + raw_dumps(plan_output(report)) + "}"


def main():
    if len(sys.argv) != 2:
        sys.exit("usage: conformance-mcp.py <path of the tastir executable>")
    sys.stdin.reconfigure(encoding="utf-8")
    sys.stdout.reconfigure(encoding="utf-8")
    mcp = Mcp([sys.argv[1], "mcp", "--conformance"])
    try:
        for line in sys.stdin:
            if not line.strip():
                continue
            try:
                request = json.loads(line)
            except ValueError:
                request = None
            if isinstance(request, dict) and request.get("kind") == "check":
                out = check_response(mcp, request)
            elif isinstance(request, dict) and request.get("kind") == "plan":
                out = plan_response(mcp, request)
            else:
                out, is_error = mcp.call("conformance", {"line": line.rstrip("\n")})
                if is_error:
                    out = dump({"error": out.strip()})
            sys.stdout.write(out + "\n")
            sys.stdout.flush()
    finally:
        mcp.close()


if __name__ == "__main__":
    main()
