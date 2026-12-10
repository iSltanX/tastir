"""Every tool of the installed wheel `tastir` on the cases of tools/package/parity.json, one file per
answer: the Python side of tools/package/parity.mjs. Run with the Python the wheel was installed in:

    <venv>/bin/python -I tools/package/parity.py <repo-root> <out-dir>
"""
import json
import os
import sys

import tastir


def main():
    repo, out = (os.path.abspath(p) for p in sys.argv[1:3])
    os.chdir(repo)  # measure_text takes a path, as parity.json writes it
    with open("tools/package/parity.json", encoding="utf-8") as f:
        cases = json.load(f)

    def read(path):
        with open(path, encoding="utf-8", newline="") as f:
            return f.read()

    os.makedirs(out, exist_ok=True)
    answered = 0
    for c in cases:
        op, budget = c["op"], c.get("max_bytes", 0)
        try:
            if op == "validate":
                result = tastir.validate(read(c["document"]))
            elif op == "check":
                tokens = [read(t) for t in c.get("tokens", [])]
                result = tastir.check(read(c["scene"]), read(c["contract"]), tokens, format=c.get("format", "json"), max_bytes=budget)
            elif op == "verify":
                objectives = read(c["objectives"]) if "objectives" in c else None
                result = tastir.verify(read(c["before"]), read(c["after"]), c.get("targets"), objectives,
                                      c.get("tolerance"), max_bytes=budget)
            elif op == "plan":
                result = tastir.plan(read(c["intent"]), read(c["profile"]), base=os.path.dirname(c["intent"]), max_bytes=budget)
            elif op == "measure-text":
                result = tastir.measure_text(c["font"], c["text"], c.get("variations"))
            elif op == "truncate":
                result = tastir.truncate(read(c["document"]), budget)
            else:
                raise SystemExit(f"unknown op {op}")
            answered += 1
            assert not c.get("refused"), f"{c['name']} should have been refused"
        except ValueError as e:
            assert c.get("refused"), f"{c['name']} was refused: {e}"
            result = f"ERROR: {e}\n"
        with open(os.path.join(out, c["name"]), "w", encoding="utf-8", newline="") as f:
            f.write(result)
    print(f"tastir {tastir.__version__} (wheel): {len(cases)} cases, {answered} answered, {len(cases) - answered} refused")


if __name__ == "__main__":
    main()
