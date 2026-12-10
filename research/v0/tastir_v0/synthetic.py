"""SYNTHETIC data for testing the analysis: a run, a key, two raters' labels and a consensus, drawn
from known parameters (`truth.json`). Every file says synthetic: true; the run's label and every
results document made from it say so in words. These are not results and are never presented as
such (PREREGISTRATION §12). Nothing here imitates a person: the "raters" are named SYN-A and SYN-B
and their labels are `created_by: synthetic`.

The six rules are given six designed situations, so that the test can check that each verdict path
of the analysis is reachable and correct:

| rule           | designed situation                                  | expected verdict      |
|----------------|-----------------------------------------------------|-----------------------|
| align-edge     | precision 0.99, recall 0.90, many alarms            | pass                  |
| size-in-tokens | Latin precision 0.99, Arabic 0.80                   | review, Latin only    |
| spacing        | 10 alarms per script                                | review-insufficient   |
| center         | precision 0.55                                      | redesign              |
| no-overflow    | Arabic recall 0.50                                  | review                |
| font-identity  | precision 0.995, recall 0.95                        | pass                  |
"""

from __future__ import annotations

from pathlib import Path

from .common import RULE_TYPES, SCRIPTS, h, h_unit, sha256_file, write_json

DESIGN = {
    "align-edge": {"precision": {"arabic": 0.99, "latin": 0.99}, "alarms": 150, "recall": {"arabic": 0.9, "latin": 0.9},
                   "expected": "pass"},
    "size-in-tokens": {"precision": {"arabic": 0.80, "latin": 0.99}, "alarms": 150,
                       "recall": {"arabic": 0.9, "latin": 0.9}, "expected": "review", "latin_only": True},
    "spacing": {"precision": {"arabic": 0.99, "latin": 0.99}, "alarms": 10, "recall": {"arabic": 0.9, "latin": 0.9},
                "expected": "review-insufficient"},
    "center": {"precision": {"arabic": 0.55, "latin": 0.55}, "alarms": 80, "recall": {"arabic": 0.9, "latin": 0.9},
               "expected": "redesign"},
    "no-overflow": {"precision": {"arabic": 0.99, "latin": 0.99}, "alarms": 150,
                    "recall": {"arabic": 0.50, "latin": 0.9}, "expected": "review"},
    "font-identity": {"precision": {"arabic": 0.995, "latin": 0.995}, "alarms": 150,
                      "recall": {"arabic": 0.95, "latin": 0.95}, "expected": "pass"},
}
RATER = {"sensitivity": 0.92, "specificity": 0.95, "cannot_judge": 0.01}
TEMPLATES_PER_SCRIPT = 15
FAMILY_SIZE = 3
PLANTS_PER_RULE_SCRIPT = 96
PASS_PREVALENCE = 0.05
DECOY_PREVALENCE = 0.02
NOTICE = "SYNTHETIC — بيانات اصطناعية لاختبار الأدوات، ليست نتائج"


class Draw:
    """Version-independent uniform draws from a seed and a counter."""

    def __init__(self, seed: str):
        self.seed, self.n = seed, 0

    def u(self) -> float:
        self.n += 1
        return h_unit(self.seed, self.n)

    def bern(self, p: float) -> bool:
        return self.u() < p


def generate(out_dir: str, seed: str = "tastir-v0-synthetic") -> dict:
    out = Path(out_dir)
    d = Draw(seed)
    templates = []
    for sc in SCRIPTS:
        for i in range(TEMPLATES_PER_SCRIPT):
            tid = f"syn-{sc[:2]}-{i:02d}"
            templates.append({"id": tid, "family": f"syn-fam-{sc[:2]}-{i // FAMILY_SIZE}", "script": sc,
                              "split": "eval", "viewport": [1280, 2400]})
    by_script = {sc: [t for t in templates if t["script"] == sc] for sc in SCRIPTS}

    alarms, passes, truth_alarm = [], [], {}
    for rt in RULE_TYPES:
        for sc in SCRIPTS:
            ts = by_script[sc]
            for j in range(DESIGN[rt]["alarms"]):
                t = ts[j % len(ts)]
                uid = h(seed, "alarm", rt, sc, j)[:16]
                true = d.bern(DESIGN[rt]["precision"][sc])
                truth_alarm[uid] = true
                alarms.append({"uid": uid, "template": t["id"], "family": t["family"], "template_script": sc,
                               "script": sc, "rule": f"{rt}.syn", "rule_type": rt, "elements": [f"#el-{uid}"],
                               "geometry": "layout", "axis": "inline", "edge": None, "measured": 0.0,
                               "delta": (0.6 + 3.0 * d.u()) * (1 if d.bern(0.5) else -1), "tolerance": 0.5})
            for j in range(max(40, DESIGN[rt]["alarms"])):
                t = ts[j % len(ts)]
                passes.append({"uid": h(seed, "pass", rt, sc, j)[:16], "template": t["id"], "family": t["family"],
                               "template_script": sc, "script": sc, "rule": f"{rt}.syn", "rule_type": rt,
                               "elements": [f"#el-p{j}"], "geometry": "layout", "axis": "inline", "edge": None,
                               "measured": 0.0, "delta": None, "tolerance": 0.5})

    plants = []
    for rt in RULE_TYPES:
        for sc in SCRIPTS:
            ts = by_script[sc]
            for k in range(PLANTS_PER_RULE_SCRIPT):
                t = ts[k % len(ts)]
                level = "single" if rt == "font-identity" else ("L1", "L2", "L3")[k % 3]
                r = DESIGN[rt]["recall"][sc] - (0.2 if level == "L1" else 0.0)
                hit = d.bern(r)
                outcome = "detected" if hit else ("abstain" if d.bern(0.3) else "missed")
                plants.append({
                    "id": f"{t['id']}-{rt}-{sc[:2]}-{k:03d}-0", "template": t["id"], "rule": f"{rt}.syn",
                    "rule_type": rt, "subject": f"#pl-{k}", "other": None, "script": sc, "level": level,
                    "state": "valid", "manipulation_check": k % 8 == 0, "site": {"axis": "inline"},
                    "detection": {"outcome": outcome, "reason": "geometry-unknown" if outcome == "abstain" else None,
                                  "any_rule_of_type": hit, "delta": (2.0 + 4.0 * d.u()) if hit else None},
                })

    run_doc = {"format": "tastir-v0.run/0.1", "synthetic": True, "label": NOTICE, "split": "eval",
               "templates": templates, "originals": {}}
    write_json(out / "run.json", run_doc)
    write_json(out / "plants.json", {"format": "tastir-v0.plants/0.1", "synthetic": True, "plants": plants})
    write_json(out / "natural.json", {"format": "tastir-v0.natural/0.1", "synthetic": True,
                                      "alarms": alarms, "passes": passes})
    write_json(out / "summary.json", {"format": "tastir-v0.summary/0.1", "synthetic": True, "label": NOTICE,
                                      "abstention": None, "coverage": None})

    # key: every alarm, every pass, the manipulation-check plants, and decoys
    items, truth_item = {}, {}
    for a in alarms:
        iid = "i" + h(seed, "item", a["uid"])[:12]
        items[iid] = {"source": "natural-alarm", "rule_type": a["rule_type"], "uid": a["uid"],
                      "template": a["template"], "family": a["family"], "script": a["script"], "rule": a["rule"]}
        truth_item[iid] = truth_alarm[a["uid"]]
    for p in passes:
        iid = "i" + h(seed, "item", p["uid"])[:12]
        items[iid] = {"source": "natural-pass", "rule_type": p["rule_type"], "uid": p["uid"],
                      "template": p["template"], "family": p["family"], "script": p["script"], "rule": p["rule"]}
        truth_item[iid] = d.bern(PASS_PREVALENCE)
    for p in plants:
        if p["manipulation_check"]:
            iid = "i" + h(seed, "item", p["id"])[:12]
            items[iid] = {"source": "plant", "rule_type": p["rule_type"], "plant": p["id"], "template": p["template"],
                          "script": p["script"], "rule": p["rule"], "level": p["level"]}
            truth_item[iid] = d.bern(0.9)
    for j in range(60):
        t = templates[j % len(templates)]
        iid = "i" + h(seed, "decoy", j)[:12]
        rt = [x for x in RULE_TYPES if x != "spacing"][j % 5]
        items[iid] = {"source": "decoy", "rule_type": rt, "template": t["id"], "script": t["script"],
                      "element": f"#decoy-{j}"}
        truth_item[iid] = d.bern(DECOY_PREVALENCE)
    key_path = out / "sealed" / "key.json"
    write_json(key_path, {"format": "tastir-v0.key/0.1", "synthetic": True, "seed": seed, "items": items})
    key_sha = sha256_file(key_path)

    def rater(name: str) -> tuple[dict, dict]:
        labs = {}
        for iid, true in truth_item.items():
            if d.bern(RATER["cannot_judge"]):
                labs[iid] = {"item": iid, "answer": "cannot-judge", "visibility": None, "reason": None,
                             "confidence": None, "note": "", "time_ms": int(5000 + 30000 * d.u())}
                continue
            yes = d.bern(RATER["sensitivity"]) if true else not d.bern(RATER["specificity"])
            labs[iid] = {"item": iid, "answer": "yes" if yes else "no",
                         "visibility": ("visible" if d.bern(0.7) else "zoom-only") if yes else None,
                         "reason": None if yes else ("deliberate" if d.bern(0.3) else "no-deviation"),
                         "confidence": 1 + int(3 * d.u()), "note": "", "time_ms": int(5000 + 30000 * d.u())}
        return labs, {"format": "tastir-v0.labels/0.1", "packet": {"id": "synthetic", "key_sha256": key_sha},
                      "rater": name, "created_by": "synthetic", "synthetic": True, "labels": list(labs.values())}

    la, A = rater("SYN-A")
    lb, B = rater("SYN-B")
    write_json(out / "labels-A.json", A)
    write_json(out / "labels-B.json", B)
    # consensus on the disagreements: the reconciled answer is the truth (an idealised reconciliation)
    cons = []
    for iid, true in truth_item.items():
        a, b = la[iid]["answer"], lb[iid]["answer"]
        if a == b and a != "cannot-judge":
            continue
        cons.append({"item": iid, "answer": "yes" if true else "no",
                     "visibility": "visible" if true else None,
                     "reason": None if true else "no-deviation", "confidence": 2, "note": "", "time_ms": 0})
    write_json(out / "consensus.json", {"format": "tastir-v0.labels/0.1", "packet": {"id": "synthetic",
                                        "key_sha256": key_sha}, "rater": "SYN-consensus",
                                        "created_by": "synthetic", "synthetic": True, "labels": cons})
    truth = {"format": "tastir-v0.synthetic-truth/0.1", "synthetic": True, "notice": NOTICE, "seed": seed,
             "design": DESIGN, "rater": RATER, "templates_per_script": TEMPLATES_PER_SCRIPT,
             "plants_per_rule_and_script": PLANTS_PER_RULE_SCRIPT}
    write_json(out / "truth.json", truth)
    return {"out": str(out), "items": len(items), "alarms": len(alarms), "plants": len(plants),
            "consensus_items": len(cons), "notice": NOTICE}
