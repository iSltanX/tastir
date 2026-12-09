#!/usr/bin/env python3
"""The conformance suite's protocol, spoken through the MCP server (roadmap P2.3).

    python3 tools/conformance-mcp.py target/release/lutea

An adapter for conformance/run.py (`--impl "python3 tools/conformance-mcp.py <lutea>"`): it reads the
runner's JSON Lines requests on stdin, turns each into an MCP `tools/call` on `lutea mcp
--conformance` (a child process, JSON-RPC over its stdin and stdout), and writes the runner's JSON
Lines responses on stdout. Standard library only.

  * `check` cases go through the public `check` tool, with the case's scene and contract as the
    tool's arguments. The tool answers with the Findings document; the response the protocol wants
    (`{findings: [{rule, element, status}]}`, the subject being the finding's first element) is
    projected from it here, from strings alone, so no number is formatted by this adapter.
  * Every other kind, and `capabilities`, has no public tool (they measure fonts and outlines, not
    pages): they go through the `conformance` tool, which the server offers only under
    `--conformance`, and its answer line is passed through verbatim.

So the bytes this adapter writes equal the bytes `lutea conformance-impl` writes, which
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
            "clientInfo": {"name": "lutea-conformance-mcp", "version": "0"}})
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


def main():
    if len(sys.argv) != 2:
        sys.exit("usage: conformance-mcp.py <path of the lutea executable>")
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
