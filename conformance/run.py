#!/usr/bin/env python3
"""Conformance runner: any implementation, one language-neutral protocol. Standard library only.

    python3 conformance/run.py --impl "<command>" [--kind K] [--case GLOB] [--require-all] [--record FILE]

The command runs once for the whole run, with the repository root as its working directory (font paths
in the cases are repo-relative). Leading `NAME=value` words of the command are environment variables.
Protocol, JSON Lines over the implementation's stdin/stdout:

  -> {"kind": "capabilities"}                <- {"kinds": ["measure-text", ...]}
  -> {"id": "...", "kind": "...", "input": {...}}
                                             <- {"id": "...", "output": {...}}
                                              | {"id": "...", "unsupported": "<reason>"}
                                              | {"id": "...", "error": "<message>"}   (counts as a failure)

With --record, every raw response line of the implementation (capabilities first, then one per case
sent, in suite order) is written verbatim to FILE: two implementations that must agree byte for byte
(native and wasm32) are compared with `cmp` on their records.

Exit status: 1 on any failure, error, malformed case, broken mirror pairing or broken Arabic-count rule,
and when no case was selected; 0 otherwise. Unsupported and skipped cases are reported but are not
failures, unless --require-all: the gates of this repository give it, so that a kind an implementation
stops answering does not pass for a kind it answers.
"""
import argparse
import fnmatch
import json
import os
import queue
import re
import shlex
import subprocess
import sys
import threading
from collections import Counter, defaultdict
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
CASES = ROOT / "conformance/cases"
KINDS = ("measure-text", "ink-prediction", "glyph-bounds", "mark-split", "script-ink", "check", "outline-moments", "plan",
         "fragment-scene")
MIRRORED = ("check", "plan")  # kinds whose every LTR case has an RTL mirror with the same expected result
STATUSES = ("violation", "pass", "abstain")
EXPECTED_FIELDS = {
    "measure-text": {"glyphs", "advance", "ink", "control"},
    "ink-prediction": {"ink"},
    "glyph-bounds": {"ink", "control"},
    "mark-split": {"base_ink", "marks_ink"},
    "script-ink": {"ink_ascent", "ink_descent", "arabic_body", "x_height", "cap_height"},
    "check": {"findings", "rule_types"},
    "outline-moments": {"area", "centroid", "covariance"},
    "plan": {"tokens", "harmonization", "facts", "feasibility", "unplanned", "grids", "spacing", "rhythm"},
    "fragment-scene": {"faces", "elements"},
}


# ---------------------------------------------------------------- loading and structure

def is_number(v):
    return isinstance(v, (int, float)) and not isinstance(v, bool)


def structure_errors(case, stem, kind_dir):
    """Hand-written validation of one case file (conformance/case.schema.json is the same contract)."""
    errs = []
    need = ("id", "kind", "scripts", "source", "input", "expected", "tolerance")
    missing = [k for k in need if k not in case]
    if missing:
        return [f"missing fields {missing}"]
    extra = set(case) - set(need) - {"annotations"}
    if extra:
        errs.append(f"unknown fields {sorted(extra)}")
    if case["id"] != stem:
        errs.append(f"id {case['id']!r} differs from the file name {stem!r}")
    if case["kind"] != kind_dir or case["kind"] not in KINDS:
        errs.append(f"kind {case['kind']!r} (directory {kind_dir!r}, known {list(KINDS)})")
    if not (isinstance(case["scripts"], list) and case["scripts"] and all(isinstance(s, str) and s for s in case["scripts"])):
        errs.append("scripts must be a non-empty list of ISO 15924 codes")
    if not (isinstance(case["source"], str) and case["source"]):
        errs.append("source must be a non-empty string")
    if not isinstance(case["input"], dict):
        errs.append("input must be an object")
    if not isinstance(case["expected"], dict):
        errs.append("expected must be an object")
    elif case["kind"] in EXPECTED_FIELDS and set(case["expected"]) != EXPECTED_FIELDS[case["kind"]]:
        errs.append(f"expected fields {sorted(case['expected'])} differ from {sorted(EXPECTED_FIELDS[case['kind']])}")
    if "annotations" in case and not isinstance(case["annotations"], dict):
        errs.append("annotations must be an object")
    tol = case["tolerance"]
    if not isinstance(tol, dict):
        errs.append("tolerance must be an object")
    else:
        for field, t in tol.items():
            if isinstance(case["expected"], dict) and field not in case["expected"]:
                errs.append(f"tolerance for {field!r}, which is not an expected field")
            if not (isinstance(t, dict) and set(t) == {"value", "unit", "reason"} and is_number(t["value"]) and t["value"] >= 0
                    and isinstance(t["unit"], str) and t["unit"] and isinstance(t["reason"], str) and t["reason"].strip()):
                errs.append(f"tolerance {field!r} must be {{value >= 0, unit, reason}}")
    return errs


def load_cases():
    cases, errors = [], []
    for path in sorted(CASES.glob("*/*.json")):
        try:
            case = json.loads(path.read_text(encoding="utf-8"))
        except ValueError as e:
            errors.append(f"{path.relative_to(ROOT)}: not JSON ({e})")
            continue
        errs = structure_errors(case, path.stem, path.parent.name) if isinstance(case, dict) else ["not an object"]
        errors += [f"{path.relative_to(ROOT)}: {e}" for e in errs]
        if not errs:
            cases.append(case)
    ids = Counter(c["id"] for c in cases)
    errors += [f"duplicate case id {i!r}" for i, n in ids.items() if n > 1]
    return cases, errors


def inline(value):
    """Replace every {"$ref": "<repo-relative path>"} by the JSON document it names."""
    if isinstance(value, dict):
        if set(value) == {"$ref"}:
            return json.loads((ROOT / value["$ref"]).read_text(encoding="utf-8"))
        return {k: inline(v) for k, v in value.items()}
    if isinstance(value, list):
        return [inline(v) for v in value]
    return value


# ---------------------------------------------------------------- comparison

def num_diff(expected, actual, tol, path=""):
    """Differences between two JSON values; numbers may differ by up to `tol` (exact when tol is None)."""
    if isinstance(expected, bool) != isinstance(actual, bool):  # True == 1 in Python, not in JSON
        return [f"{path or 'value'}: expected {expected!r}, got {actual!r}"]
    if expected is None or actual is None:
        return [] if expected is None and actual is None else [f"{path or 'value'}: expected {expected!r}, got {actual!r}"]
    if is_number(expected) and is_number(actual):
        d = abs(expected - actual)
        limit = 0 if tol is None else tol
        return [] if d <= limit else [f"{path or 'value'}: expected {expected!r}, got {actual!r}, difference {d:.6g} > {limit:g}"]
    if isinstance(expected, list) and isinstance(actual, list):
        if len(expected) != len(actual):
            return [f"{path or 'value'}: expected {len(expected)} items, got {len(actual)}"]
        out = []
        for i, (e, a) in enumerate(zip(expected, actual)):
            out += num_diff(e, a, tol, f"{path}[{i}]")
        return out
    if isinstance(expected, dict) and isinstance(actual, dict):
        if set(expected) != set(actual):
            return [f"{path or 'value'}: expected keys {sorted(expected)}, got {sorted(actual)}"]
        out = []
        for k in sorted(expected):
            out += num_diff(expected[k], actual[k], tol, f"{path}.{k}")
        return out
    return [] if expected == actual else [f"{path or 'value'}: expected {expected!r}, got {actual!r}"]


def compare_check(case, inp, output):
    contract = inp["contract"]
    types = {r["id"]: r["kind"]["type"] for r in contract.get("rules", [])}
    wanted = set(case["expected"]["rule_types"])
    exp = {(f["rule"], f["element"]): f["status"] for f in case["expected"]["findings"]}
    got_list = output.get("findings")
    if not isinstance(got_list, list):
        return ["findings: missing or not a list"]
    got, errs = {}, [f"{k}: not a field of the output" for k in sorted(set(output) - {"findings"})]
    for f in got_list:
        if not (isinstance(f, dict) and {"rule", "element", "status"} == set(f)) or f["status"] not in STATUSES:
            errs.append(f"findings: malformed entry {f!r}")
            continue
        if f["rule"] not in types:
            errs.append(f"findings {f['rule']}/{f['element']}: the contract has no such rule")
            continue
        if types.get(f["rule"]) in wanted:  # statuses are compared only for the rule types the case lists
            if (f["rule"], f["element"]) in got:
                errs.append(f"findings: {f['rule']}/{f['element']} reported twice")
            got[(f["rule"], f["element"])] = f["status"]
    for key, status in sorted(exp.items()):
        if key not in got:
            errs.append(f"findings {key[0]}/{key[1]}: expected {status}, missing from the output")
        elif got[key] != status:
            errs.append(f"findings {key[0]}/{key[1]}: expected {status}, got {got[key]}")
    errs += [f"findings {k[0]}/{k[1]}: not expected (got {s})" for k, s in sorted(got.items()) if k not in exp]
    return errs


def compare(case, inp, output):
    if not isinstance(output, dict):
        return ["output is not an object"]
    errs = []
    if case["kind"] == "check":
        return compare_check(case, inp, output)
    for field, expected in case["expected"].items():
        if field not in output:
            errs.append(f"{field}: missing from the output")
            continue
        tol = case["tolerance"].get(field, {}).get("value")
        errs += num_diff(expected, output[field], tol, field)
    errs += [f"{field}: not a field of the output" for field in sorted(set(output) - set(case["expected"]))]
    return errs


# ---------------------------------------------------------------- implementation process

class Impl:
    def __init__(self, command):
        argv = shlex.split(command)
        env = dict(os.environ)
        while argv and re.match(r"^[A-Za-z_][A-Za-z0-9_]*=", argv[0]):
            k, _, v = argv.pop(0).partition("=")
            env[k] = v
        if not argv:
            sys.exit("--impl is empty")
        self.proc = subprocess.Popen(argv, cwd=ROOT, env=env, stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                                     stderr=None, text=True, encoding="utf-8", bufsize=1)
        self.lines = queue.Queue()
        self.raw = []  # every response line, verbatim, in order
        threading.Thread(target=self._pump, daemon=True).start()

    def _pump(self):
        for line in self.proc.stdout:
            self.lines.put(line)
        self.lines.put(None)

    def ask(self, request, timeout):
        try:
            self.proc.stdin.write(json.dumps(request, ensure_ascii=False) + "\n")
            self.proc.stdin.flush()
        except OSError as e:
            raise RuntimeError(f"the implementation closed its input ({e})")
        while True:
            try:
                line = self.lines.get(timeout=timeout)
            except queue.Empty:
                raise RuntimeError(f"no response within {timeout}s")
            if line is None:
                raise RuntimeError(f"the implementation exited (status {self.proc.poll()})")
            if line.strip():
                self.raw.append(line if line.endswith("\n") else line + "\n")
                try:
                    return json.loads(line)
                except ValueError:
                    raise RuntimeError(f"a response that is not JSON: {line.strip()[:200]!r}")

    def close(self):
        try:
            self.proc.stdin.close()
            self.proc.wait(timeout=10)
        except Exception:  # noqa: BLE001
            self.proc.kill()


# ---------------------------------------------------------------- suite-level rules

def arabic_rule(cases):
    """Per kind: cases listing `Arab` vs cases listing `Latn` (a mixed case counts for both)."""
    rows = {}
    for kind in KINDS:
        ar = sum("Arab" in c["scripts"] for c in cases if c["kind"] == kind)
        la = sum("Latn" in c["scripts"] for c in cases if c["kind"] == kind)
        rows[kind] = (ar, la)
    return rows


def mirror_errors(cases):
    """Every LTR case of a mirrored kind (`check`, `plan`) has an RTL case with annotations.mirror_of =
    its id and identical expected."""
    checks = [c for c in cases if c["kind"] in MIRRORED]
    by_id = {c["id"]: c for c in checks}
    mirrors = defaultdict(list)
    for c in checks:
        if c.get("annotations", {}).get("direction") == "rtl":
            mirrors[c.get("annotations", {}).get("mirror_of")].append(c)
    errs = []
    for c in checks:
        d = c.get("annotations", {}).get("direction")
        if d not in ("ltr", "rtl"):
            errs.append(f"{c['id']}: direction {d!r}")
        elif d == "rtl" and c.get("annotations", {}).get("mirror_of") not in by_id:
            errs.append(f"{c['id']}: an RTL case without a valid mirror_of")
        elif d == "ltr":
            m = mirrors.get(c["id"], [])
            if len(m) != 1:
                errs.append(f"{c['id']}: {len(m)} RTL mirror cases (exactly one required)")
            elif m[0]["expected"] != c["expected"]:
                errs.append(f"{c['id']}: the mirror {m[0]['id']} has a different expected result")
    return errs, sum(c.get("annotations", {}).get("direction") == "ltr" for c in checks)


# ---------------------------------------------------------------- main

def main():
    ap = argparse.ArgumentParser(description="Run the Tastir conformance suite against an implementation.")
    ap.add_argument("--impl", required=True, help="command that speaks the JSON Lines protocol")
    ap.add_argument("--kind", help="run one kind only")
    ap.add_argument("--case", help="run the cases whose id matches this glob")
    ap.add_argument("--require-all", action="store_true",
                    help="fail when a selected case is unsupported or skipped")
    ap.add_argument("--timeout", type=float, default=120, help="seconds to wait for each response")
    ap.add_argument("--record", help="write every raw response line of the implementation to this file")
    args = ap.parse_args()

    cases, errors = load_cases()
    selected = [c for c in cases if (not args.kind or c["kind"] == args.kind) and (not args.case or fnmatch.fnmatch(c["id"], args.case))]
    if not selected:
        for e in errors:
            print(e)
        sys.exit("no case selected: nothing was run" if cases else "no cases found under conformance/cases")
    failures, outcome = [], {}  # outcome[id] = pass | fail | unsupported | skipped

    impl = Impl(args.impl)
    try:
        try:
            caps = impl.ask({"kind": "capabilities"}, args.timeout)
        except RuntimeError as e:
            sys.exit(f"capabilities: {e}")
        kinds = caps.get("kinds")
        if not (isinstance(kinds, list) and all(isinstance(k, str) for k in kinds)):
            sys.exit(f"capabilities response malformed: {caps!r}")
        for case in selected:
            if case["kind"] not in kinds:
                outcome[case["id"]] = "skipped"
                continue
            try:
                inp = inline(case["input"])
                resp = impl.ask({"id": case["id"], "kind": case["kind"], "input": inp}, args.timeout)
            except RuntimeError as e:
                failures.append((case["id"], [f"protocol: {e}"]))
                outcome[case["id"]] = "fail"
                for rest in selected[selected.index(case) + 1:]:
                    outcome[rest["id"]] = "skipped"
                break
            if resp.get("id") != case["id"]:
                errs = [f"protocol: response id {resp.get('id')!r}, expected {case['id']!r}"]
            elif "unsupported" in resp:
                outcome[case["id"]] = "unsupported"
                continue
            elif "error" in resp:
                errs = [f"implementation error: {resp['error']}"]
            elif "output" in resp:
                errs = compare(case, inp, resp["output"])
            else:
                errs = ["protocol: the response has neither output, unsupported nor error"]
            outcome[case["id"]] = "fail" if errs else "pass"
            if errs:
                failures.append((case["id"], errs))
    finally:
        impl.close()
        if args.record:
            Path(args.record).write_text("".join(impl.raw), encoding="utf-8")

    # ---- report
    ran = [c for c in selected if c["id"] in outcome]
    states = ("pass", "fail", "unsupported", "skipped")
    print(f"implementation: {args.impl}")
    print(f"cases: {len(cases)} in the suite, {len(selected)} selected")
    print("\nper kind:")
    for kind in KINDS:
        row = Counter(outcome[c["id"]] for c in ran if c["kind"] == kind)
        if sum(row.values()):
            print(f"  {kind:15} " + "  ".join(f"{s} {row[s]}" for s in states))
    print("\nper script (a case that lists two scripts counts under both):")
    for script in sorted({s for c in ran for s in c["scripts"]}):
        row = Counter(outcome[c["id"]] for c in ran if script in c["scripts"])
        print(f"  {script:15} " + "  ".join(f"{s} {row[s]}" for s in states))
    total = Counter(outcome[c["id"]] for c in ran)
    print(f"\ntotal: " + "  ".join(f"{s} {total[s]}" for s in states))

    if failures:
        print(f"\nfailures ({len(failures)} cases):")
        for case_id, errs in failures:
            print(f"  {case_id}")
            for e in errs[:6]:
                print(f"    {e}")
            if len(errs) > 6:
                print(f"    ... and {len(errs) - 6} more")

    ar = [c for c in ran if "Arab" in c["scripts"]]
    ar_pass = sum(outcome[c["id"]] == "pass" for c in ar)
    rule = arabic_rule(cases)
    rule_ok = all(a >= l for a, l in rule.values())
    detail = ", ".join(f"{k} {a}>={l}" if a >= l else f"{k} {a}<{l}" for k, (a, l) in rule.items())
    print(f"\nArabic Bench: Arabic cases passed {ar_pass}/{len(ar)}; Arabic count >= Latin count in every kind: "
          f"{'yes' if rule_ok else 'no'} ({detail})")
    mirror, n_ltr = mirror_errors(cases)
    print(f"mirror pairs: {n_ltr - len(mirror)}/{n_ltr} LTR check and plan cases have an RTL mirror with identical expected" if not mirror else
          "mirror pairs: BROKEN")
    for m in mirror:
        print("  " + m)
    if errors:
        print("\ncase structure errors:")
        for e in errors:
            print("  " + e)

    unanswered = total["unsupported"] + total["skipped"] if args.require_all else 0
    if unanswered:
        print(f"\n--require-all: {unanswered} selected cases were not answered")

    bad = bool(failures or errors or mirror or not rule_ok or unanswered)
    print("\nresult: " + ("FAILED" if bad else "ok"))
    sys.exit(1 if bad else 0)


if __name__ == "__main__":
    main()
