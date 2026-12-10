"""Every tool of the installed wheel `lutea` on the cases of tools/package/parity.json, one file per
answer: the Python side of tools/package/parity.mjs. Run with the Python the wheel was installed in:

    <venv>/bin/python -I tools/package/parity.py <repo-root> <out-dir>
"""
import json
import os
import sys

import lutea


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
                result = lutea.validate(read(c["document"]))
            elif op == "check":
                result = lutea.check(read(c["scene"]), read(c["contract"]), format=c.get("format", "json"), max_bytes=budget)
            elif op == "verify":
                result = lutea.verify(read(c["before"]), read(c["after"]), tolerance=c.get("tolerance"), max_bytes=budget)
            elif op == "plan":
                result = lutea.plan(read(c["intent"]), read(c["profile"]), base=os.path.dirname(c["intent"]), max_bytes=budget)
            elif op == "measure-text":
                result = lutea.measure_text(c["font"], c["text"], c.get("variations"))
            elif op == "truncate":
                result = lutea.truncate(read(c["document"]), budget)
            else:
                raise SystemExit(f"unknown op {op}")
            answered += 1
        except ValueError as e:
            result = f"ERROR: {e}\n"
        with open(os.path.join(out, c["name"]), "w", encoding="utf-8", newline="") as f:
            f.write(result)
    print(f"lutea {lutea.__version__} (wheel): {len(cases)} cases, {answered} answered, {len(cases) - answered} refused")


if __name__ == "__main__":
    main()
