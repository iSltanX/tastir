#!/usr/bin/env python3
"""Tests of the conformance runner: what it must catch, and --require-all. Standard library only.

    python3 -I conformance/run_test.py
"""
import importlib.util
import subprocess
import sys
import unittest
from pathlib import Path

HERE = Path(__file__).resolve().parent
spec = importlib.util.spec_from_file_location("run", HERE / "run.py")
run = importlib.util.module_from_spec(spec)
spec.loader.exec_module(run)

# An implementation that answers every case as the argument says.
FAKE = """
import json, sys
how = sys.argv[1]
for line in sys.stdin:
    request = json.loads(line)
    if request["kind"] == "capabilities":
        answer = {"kinds": [] if how == "no-kinds" else ["mark-split"]}
    else:
        answer = {"id": request["id"], "unsupported": "not today"}
    print(json.dumps(answer), flush=True)
"""


def case(kind, expected, tolerance=None):
    return {"id": "x", "kind": kind, "expected": expected, "tolerance": tolerance or {}}


class Compare(unittest.TestCase):
    def test_a_field_the_kind_does_not_have(self):
        c = case("mark-split", {"base_ink": [0, 1], "marks_ink": None})
        self.assertEqual(run.compare(c, {}, {"base_ink": [0, 1], "marks_ink": None}), [])
        errs = run.compare(c, {}, {"base_ink": [0, 1], "marks_ink": None, "extra": 1})
        self.assertEqual(errs, ["extra: not a field of the output"])

    def test_true_is_not_one(self):
        for expected, actual in ((1, True), (0, False), (True, 1), (False, 0), (None, False)):
            self.assertTrue(run.num_diff(expected, actual, None), (expected, actual))
            self.assertTrue(run.num_diff([expected], [actual], 1e-6), (expected, actual))
        self.assertEqual(run.num_diff(True, True, None), [])
        self.assertEqual(run.num_diff(1, 1.0, None), [])

    def test_numbers_hold_to_their_tolerance(self):
        self.assertEqual(run.num_diff(1, 1 + 5e-7, 1e-6), [])
        for wrong in (1 + 2e-6, float("nan"), float("inf"), "1", None, [1]):
            self.assertTrue(run.num_diff(1, wrong, 1e-6), wrong)

    def test_findings_of_a_check(self):
        contract = {"rules": [{"id": "r", "kind": {"type": "center"}}, {"id": "other", "kind": {"type": "spacing"}}]}
        good = {"rule": "r", "element": "e", "status": "pass"}
        c = case("check", {"findings": [good], "rule_types": ["center"]})
        check = lambda out: run.compare(c, {"contract": contract}, out)  # noqa: E731
        self.assertEqual(check({"findings": [good]}), [])
        # Findings of a rule type the case does not list are not compared, as the README says.
        self.assertEqual(check({"findings": [good, {**good, "rule": "other"}]}), [])
        for wrong in (
            {"findings": [good, {**good, "rule": "absent"}]},
            {"findings": [good, good]},
            {"findings": [{**good, "measured": 1}]},
            {"findings": [{**good, "status": "abstain"}]},
            {"findings": []},
            {"findings": [good], "summary": {}},
        ):
            self.assertTrue(check(wrong), wrong)


class Runner(unittest.TestCase):
    def exit_code(self, how, *args):
        fake = f"'{sys.executable}' -c '{FAKE}' {how}"
        return subprocess.run([sys.executable, str(HERE / "run.py"), "--impl", fake, *args],
                              stdout=subprocess.PIPE, stderr=subprocess.STDOUT).returncode

    def test_unanswered_cases_fail_only_when_all_are_required(self):
        for how in ("unsupported", "no-kinds"):
            self.assertEqual(self.exit_code(how, "--kind", "mark-split"), 0, how)
            self.assertEqual(self.exit_code(how, "--kind", "mark-split", "--require-all"), 1, how)

    def test_a_run_of_no_case_is_a_failure(self):
        self.assertEqual(self.exit_code("unsupported", "--case", "no-such-case"), 1)
        self.assertEqual(self.exit_code("unsupported", "--kind", "no-such-kind"), 1)


if __name__ == "__main__":
    unittest.main()
