"""P2.2 repair cases (conformance/repair/cases.json): run `tastir repair` on each page and check the
verdict, its reasons and the elements they name, and what happened to the user's file.

roadmap §M2, P2.2: "rejects an edit that moves a sibling or changes the wrap", with Arabic cases no
fewer than Latin ones. Every case runs on a copy of the pages (the caller gives a work directory
holding `conformance/repair` and `conformance/fonts` side by side), never on the repository's files.

Usage: python3 -I tools/m2_repair_cases.py <tastir binary> <work>/conformance/repair [--out summary.json]
Exit 0 when every case meets its expectation.
"""
import hashlib
import json
import shutil
import subprocess
import sys
from pathlib import Path


def sha(p):
    return hashlib.sha256(Path(p).read_bytes()).hexdigest()


def run_case(tastir, root, case, work):
    page = root / case["page"]
    if case.get("in_place"):
        # In place edits a page of its own, beside the others (relative font URLs still resolve).
        target = page.with_name(f"{case['id']}.html")
        shutil.copyfile(page, target)
        args = [str(target), "--in-place"]
    else:
        target = page
        args = [str(page), "--out", str(page.with_name(f"{case['id']}.repaired.html"))]
    report_path = work / f"{case['id']}.report.json"
    before_sha = sha(target)
    p = subprocess.run([tastir, "repair", *args, *case["args"], "--report", str(report_path)],
                       capture_output=True, text=True)
    exp = case["expect"]
    problems = []
    if p.returncode not in (0, 1):
        return {"id": case["id"], "ok": False, "problems": [f"exit {p.returncode}: {p.stderr.strip()}"]}
    report = json.loads(report_path.read_text())
    verdict = report["verdict"]
    if verdict["accepted"] != exp["accepted"] or (p.returncode == 0) != exp["accepted"]:
        problems.append(f"accepted {verdict['accepted']} (exit {p.returncode}), expected {exp['accepted']}")
    if verdict["reasons"] != exp["reasons"]:
        problems.append(f"reasons {verdict['reasons']}, expected {exp['reasons']}")
    effects = report["verification"]["side_effects"]
    moved = sorted({e["element"] for e in effects if e["kind"] == "sibling-moved"})
    wrapped = sorted({e["element"] for e in effects if e["kind"] == "wrap-changed"})
    clipped = sorted({e["element"] for e in effects if e["kind"] == "new-clip"})
    for key, found in (("moved", moved), ("wrapped", wrapped), ("clipped", clipped)):
        missing = [m for m in exp.get(key, []) if m not in found]
        if missing:
            problems.append(f"{key}: {missing} not reported (found {found})")
    after_sha = sha(target)
    if exp.get("page_unchanged") and after_sha != before_sha:
        problems.append("the page was written although the edit was rejected")
    if exp.get("page_replaced"):
        backup = Path(str(target) + ".orig")
        if after_sha == before_sha:
            problems.append("the page was not replaced although the edit was accepted")
        if not backup.exists() or sha(backup) != before_sha:
            problems.append("no backup of the page as it was")
    if len(report["trials"]) < exp.get("min_trials", 1):
        problems.append(f"{len(report['trials'])} render(s), expected at least {exp['min_trials']}")
    if case.get("in_place") and list(target.parent.glob(f".{target.stem}.tastir-trial-*")):
        problems.append("a trial copy was left beside the page")
    v = report["verification"]
    return {
        "id": case["id"], "script": case["script"], "ok": not problems, "problems": problems,
        "accepted": verdict["accepted"], "reasons": verdict["reasons"],
        "moved": moved, "wrapped": wrapped, "clipped": clipped,
        "wrap": [{"element": e["element"], "lines": [e["lines_before"], e["lines_after"]]}
                 for e in effects if e["kind"] == "wrap-changed"],
        "objectives": [{"subject": o["objective"]["subject"], "before": o["before"], "after": o["after"],
                        "met_after": o.get("met_after")} for o in v["objectives"]],
        "trials": [[d["after"] for d in t["deviations"]] for t in report["trials"]],
        "summary": report["summary"],
    }


def main():
    tastir, root = sys.argv[1], Path(sys.argv[2])
    out = sys.argv[sys.argv.index("--out") + 1] if "--out" in sys.argv else None
    cases = json.loads((root / "cases.json").read_text())["cases"]
    work = root / "reports"
    work.mkdir(exist_ok=True)
    results = [run_case(tastir, root, c, work) for c in cases]
    for r in results:
        print(f"{'ok ' if r['ok'] else 'FAIL'} {r['id']:<20} accepted={r['accepted']!s:<5} "
              f"reasons={r.get('reasons')} {'; '.join(r['problems'])}")
    by = {s: [r for r in results if r.get("script") == s] for s in ("Arab", "Latn")}
    rejected = {s: sum(1 for r in rs if r["ok"] and not r["accepted"]) for s, rs in by.items()}
    summary = {
        "cases": len(results), "passed": sum(r["ok"] for r in results),
        "arabic_cases": len(by["Arab"]), "latin_cases": len(by["Latn"]),
        "rejections_checked": rejected,
        "arabic_not_fewer_than_latin": len(by["Arab"]) >= len(by["Latn"]) and rejected["Arab"] >= rejected["Latn"],
        "results": results,
    }
    if out:
        Path(out).write_text(json.dumps(summary, ensure_ascii=False, indent=1) + "\n")
    print(json.dumps({k: v for k, v in summary.items() if k != "results"}, ensure_ascii=False))
    sys.exit(0 if summary["passed"] == len(results) and summary["arabic_not_fewer_than_latin"] else 1)


if __name__ == "__main__":
    main()
