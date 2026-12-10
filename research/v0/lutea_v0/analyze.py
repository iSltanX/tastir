"""The pre-registered analysis (PREREGISTRATION §7–§10): metrics and a verdict per rule.

Inputs: a run (label-free outputs of `evaluate`), the sealed key of the kit, the two raters' labels
and, optionally, the consensus labels of the items they disagreed on. Output: one JSON document with
every number the preregistration names, and a Markdown rendering. Results computed from synthetic
inputs are marked synthetic at the top and on every rule; they are never results.
"""

from __future__ import annotations

from collections import Counter, defaultdict
from pathlib import Path

from . import labels as L
from . import stats
from .common import RULE_TYPES, SCRIPTS, provenance, read_json, sha256_file
from .evaluate import COUNTED, outcome, recall_table

RESULTS_FORMAT = "lutea-v0.results/0.1"

# The thresholds, verbatim from docs/roadmap.md §V0, and their operational reading (§8).
PRECISION_LB = 0.90  # «دقة ≥ 90% (يُبلَّغ معها حد Wilson الأدنى)»: Wilson LB (effective n) ≥ 0.90
RECALL_MIN = 0.70  # «استرجاع ≥ 70% للعيوب المزروعة»: point estimate on primary-level plants
KAPPA_MIN = 0.60  # «اتفاق المقيّمَين κ ≥ 0.6 على الطبيعية»: Cohen's kappa, point estimate
REDESIGN_BELOW = 0.75  # «دقة < 75%»: point estimate below 0.75 and adjusted Wilson UB below 0.90
N_MIN = stats.min_n_zero_errors(PRECISION_LB)  # 35
RECALL_N_MIN = 40  # valid primary-level plants per rule and script for a recall verdict
GEOMETRIC = ("align-edge", "spacing", "center", "no-overflow")
SWEEP = (0.25, 0.5, 0.75, 1.0, 1.5, 2.0, 3.0)
VARIANTS = ("primary", "conservative", "liberal")


def analyze(run_dir: str, key_path: str, label_paths: list[str], *, consensus: str | None = None,
            contract_meta: str | None = None, seed: str = "lutea-v0-analysis") -> dict:
    run = Path(run_dir)
    run_doc = read_json(run / "run.json")
    plants = read_json(run / "plants.json")["plants"]
    key_doc = read_json(key_path)
    key = key_doc["items"]
    key_sha = sha256_file(key_path)
    docs = [read_json(p) for p in label_paths]
    cons_doc = read_json(consensus) if consensus else None

    problems = []
    for d, path in zip(docs, label_paths):
        problems += [f"{path}: {x}" for x in L.validate(d)]
        if (d.get("packet") or {}).get("key_sha256") != key_sha:
            problems.append(f"{path}: made on a packet whose key is not {key_path}")
    if docs[0].get("rater") == docs[1].get("rater"):
        problems.append("the two label files have the same rater")
    flags = [bool(run_doc.get("synthetic")), bool(key_doc.get("synthetic"))] + [bool(d.get("synthetic")) for d in docs]
    if any(flags) and not all(flags):
        problems.append("synthetic and real inputs are mixed")
    if problems:
        raise SystemExit("analysis refused:\n  " + "\n  ".join(problems))
    synthetic = all(flags)

    la, lb = L.by_item(docs[0]), L.by_item(docs[1])
    lc = L.by_item(cons_doc) if cons_doc else {}

    def final(item: str, variant: str) -> bool:
        a, b = L.binary(la.get(item)), L.binary(lb.get(item))
        if variant == "conservative":
            return a is True and b is True
        if variant == "liberal":
            return a is True or b is True
        if a is not None and a == b:
            return a
        c = L.binary(lc.get(item)) if item in lc else None
        return c is True  # unresolved disagreement or cannot-judge: not a true alarm

    def harmful(item: str) -> bool:
        if final(item, "primary"):
            return False
        if item in lc:
            return lc[item].get("answer") == "no" and lc[item].get("reason") == "deliberate"
        ra, rb = la.get(item) or {}, lb.get(item) or {}
        return all(x.get("answer") == "no" and x.get("reason") == "deliberate" for x in (ra, rb))

    # precision and harm on natural alarms ----------------------------------------------------
    alarms = {i: k for i, k in key.items() if k["source"] == "natural-alarm"}
    precision, harm = {}, {}
    for rt in RULE_TYPES:
        precision[rt], harm[rt] = {}, {}
        for sc in SCRIPTS + ("all",):
            sel = [i for i, k in alarms.items() if k["rule_type"] == rt and (sc == "all" or k["script"] == sc)]
            row = {}
            for v in VARIANTS:
                g = defaultdict(list)
                for i in sel:
                    g[key[i]["template"]].append(1 if final(i, v) else 0)
                row[v] = stats.clustered_proportion(list(g.values()))
            fam = defaultdict(list)
            for i in sel:
                fam[key[i].get("family") or key[i]["template"]].append(1 if final(i, "primary") else 0)
            row["family_bootstrap"] = stats.cluster_bootstrap(
                fam, lambda xs: (sum(xs) / len(xs)) if xs else None, resamples=2000, seed=_seed(seed, rt, sc, "f"))
            precision[rt][sc] = row
            g = defaultdict(list)
            for i in sel:
                g[key[i]["template"]].append(1 if harmful(i) else 0)
            harm[rt][sc] = stats.clustered_proportion(list(g.values()))

    # agreement on natural items --------------------------------------------------------------
    natural_items = {i: k for i, k in key.items() if k["source"] in ("natural-alarm", "natural-pass", "decoy")}
    agreement = {}
    for rt in RULE_TYPES:
        agreement[rt] = {}
        for sc in SCRIPTS + ("all",):
            for scope in ("natural", "alarms"):
                sel = [i for i, k in natural_items.items() if k["rule_type"] == rt
                       and (sc == "all" or k["script"] == sc)
                       and (scope == "natural" or k["source"] == "natural-alarm")]
                pairs = [(i, L.binary(la.get(i)), L.binary(lb.get(i))) for i in sel]
                excluded = sum(1 for _, a, b in pairs if a is None or b is None)
                pairs = [(i, a, b) for i, a, b in pairs if a is not None and b is not None]
                k = stats.cohen_kappa([a for _, a, _ in pairs], [b for _, _, b in pairs])
                clusters = defaultdict(list)
                for i, a, b in pairs:
                    clusters[key[i]["template"]].append((a, b))
                k["excluded_cannot_judge"] = excluded
                k["bootstrap"] = stats.cluster_bootstrap(
                    clusters,
                    lambda xs: stats.cohen_kappa([a for a, _ in xs], [b for _, b in xs])["kappa"] if xs else None,
                    resamples=2000, seed=_seed(seed, rt, sc, scope))
                agreement[rt].setdefault(sc, {})[scope] = k

    # recall (label-free) and the manipulation check -----------------------------------------------
    valid = [p for p in plants if p.get("state") in COUNTED]
    recall, manipulation, boundary = {}, {}, {}
    for rt in RULE_TYPES:
        recall[rt], manipulation[rt], boundary[rt] = {}, {}, {}
        for sc in SCRIPTS + ("all",):
            sel = [p for p in valid if p["rule_type"] == rt and (sc == "all" or p["script"] == sc)]
            recall[rt][sc] = recall_table([p for p in sel if p["level"] in ("L2", "L3", "single")])
            boundary[rt][sc] = recall_table([p for p in sel if p["level"] == "L1"])
            items = [i for i, k in key.items() if k["source"] == "plant" and k["rule_type"] == rt
                     and (sc == "all" or k["script"] == sc)]
            g = defaultdict(list)
            for i in items:
                g[key[i]["template"]].append(1 if final(i, "primary") else 0)
            manipulation[rt][sc] = stats.clustered_proportion(list(g.values()))

    # natural misses (exploratory): passes the raters call defects ----------------------------------
    natural_miss = {}
    for rt in RULE_TYPES:
        natural_miss[rt] = {}
        for sc in SCRIPTS + ("all",):
            sel = [i for i, k in key.items() if k["source"] == "natural-pass" and k["rule_type"] == rt
                   and (sc == "all" or k["script"] == sc)]
            g = defaultdict(list)
            for i in sel:
                g[key[i]["template"]].append(1 if final(i, "primary") else 0)
            natural_miss[rt][sc] = stats.clustered_proportion(list(g.values()))

    # tolerance sweep (assumption ا-2) ---------------------------------------------------------
    natural = read_json(run / "natural.json")
    delta_of = {a["uid"]: a.get("delta") for a in natural["alarms"]}
    sweep = {}
    for rt in GEOMETRIC:
        rows = []
        for t in SWEEP:
            sel = [i for i, k in alarms.items() if k["rule_type"] == rt
                   and delta_of.get(k.get("uid")) is not None and abs(delta_of[k["uid"]]) > t]
            tp = sum(1 for i in sel if final(i, "primary"))
            pl = [p for p in valid if p["rule_type"] == rt]
            det = [p for p in pl if outcome(p) == "detected"
                   and p["detection"].get("delta") is not None and abs(p["detection"]["delta"]) > t]
            rows.append({"tolerance_px": t, "alarms": len(sel), "true_alarms": tp,
                         "precision": (tp / len(sel)) if sel else None,
                         "wilson": list(stats.wilson(tp, len(sel))),
                         "plants": len(pl), "recall": (len(det) / len(pl)) if pl else None})
        sweep[rt] = {"note": "only tolerances at or above each rule's own are meaningful: alarms "
                             "under a larger tolerance are a subset of the labelled ones", "rows": rows}

    # contract-writing time ------------------------------------------------------------------
    timing = _contract_time(contract_meta, run_doc)

    # verdicts -------------------------------------------------------------------------------------
    rules = {}
    for rt in RULE_TYPES:
        rules[rt] = _verdict(rt, precision[rt], recall[rt], agreement[rt]["all"]["natural"], synthetic)
    pooled = {}
    for v in VARIANTS:
        g = defaultdict(list)
        for i, k in alarms.items():
            g[k["template"]].append(1 if final(i, v) else 0)
        pooled[v] = stats.clustered_proportion(list(g.values()))
    p0 = pooled["primary"]
    format_redesign = p0["p"] is not None and p0["p"] < REDESIGN_BELOW and p0["wilson_eff"][1] < PRECISION_LB

    summary = read_json(run / "summary.json")
    return {
        "format": RESULTS_FORMAT,
        "synthetic": synthetic,
        "notice": ("SYNTHETIC — بيانات اصطناعية لاختبار الأدوات، ليست نتائج" if synthetic else None),
        "inputs": {
            "run": str(run.resolve()),
            "run_label": run_doc.get("label"),
            "key_sha256": key_sha,
            "labels": [{"path": str(Path(p).resolve()), "sha256": sha256_file(p), "rater": d.get("rater"),
                        "created_by": d.get("created_by")} for p, d in zip(label_paths, docs)],
            "consensus": ({"path": str(Path(consensus).resolve()), "sha256": sha256_file(consensus),
                           "items": len(lc)} if consensus else None),
            "disagreements": sum(1 for i in key if L.binary(la.get(i)) is not None
                                 and L.binary(lb.get(i)) is not None and L.binary(la.get(i)) != L.binary(lb.get(i))),
        },
        "thresholds": {"precision_wilson_lb": PRECISION_LB, "recall": RECALL_MIN, "kappa": KAPPA_MIN,
                       "redesign_below": REDESIGN_BELOW, "n_min_effective": N_MIN,
                       "recall_n_min": RECALL_N_MIN},
        "rules": rules,
        "format_level": {"pooled_precision": pooled, "contract_redesign": format_redesign},
        "precision": precision,
        "harm": harm,
        "agreement": agreement,
        "recall": recall,
        "recall_boundary_L1": boundary,
        "manipulation_check": manipulation,
        "natural_misses": natural_miss,
        "tolerance_sweep": sweep,
        "abstention": summary.get("abstention"),
        "coverage": summary.get("coverage"),
        "contract_time": timing,
        "answers": {name: dict(Counter(x.get("answer") for x in d.get("labels", [])))
                    for name, d in (("A", docs[0]), ("B", docs[1]))},
        "provenance": provenance(),
    }


def _seed(seed: str, *parts) -> int:
    from .common import h_int

    return h_int(seed, *parts)


def _verdict(rt: str, prec: dict, rec: dict, kappa: dict, synthetic: bool) -> dict:
    p_all, p_ar, p_la = prec["all"]["primary"], prec["arabic"]["primary"], prec["latin"]["primary"]
    r_all, r_ar, r_la = rec["all"], rec["arabic"], rec["latin"]
    k = kappa.get("kappa")
    reasons = []

    def lb_ok(p):
        return p["n"] > 0 and p["wilson_eff"][0] >= PRECISION_LB

    def rec_ok(r):
        return r["n"] > 0 and r["p"] >= RECALL_MIN

    criteria = {
        "precision_all": lb_ok(p_all),
        "precision_arabic": lb_ok(p_ar),
        "recall_all": rec_ok(r_all),
        "recall_arabic": rec_ok(r_ar),
        "kappa": k is not None and k >= KAPPA_MIN,
    }
    redesign = p_all["p"] is not None and p_all["p"] < REDESIGN_BELOW and p_all["wilson_eff"][1] < PRECISION_LB
    insufficient = []
    for name, p in (("precision_all", p_all), ("precision_arabic", p_ar)):
        if p["n_eff"] < N_MIN:
            insufficient.append(f"{name}: n_eff {p['n_eff']:.1f} < {N_MIN}")
    for name, r in (("recall_all", r_all), ("recall_arabic", r_ar)):
        if r["n"] < (RECALL_N_MIN * (2 if name == "recall_all" else 1)):
            insufficient.append(f"{name}: {r['n']} plants < {RECALL_N_MIN * (2 if name == 'recall_all' else 1)}")
    if redesign:
        verdict = "redesign"
        reasons.append("precision below 0.75 and its adjusted Wilson upper bound below 0.90")
    elif all(criteria.values()):
        verdict = "pass"
    elif insufficient:
        verdict = "review-insufficient"
        reasons += insufficient
    else:
        verdict = "review"
    reasons += [f"{n} not met" for n, ok in criteria.items() if not ok]
    latin_only = (not (criteria["precision_arabic"] and criteria["recall_arabic"])) and lb_ok(p_la) and rec_ok(r_la)
    return {
        "verdict": verdict,
        "synthetic": synthetic,
        "criteria": criteria,
        "latin_only": latin_only,
        "reasons": reasons,
        "precision": {"all": _short(p_all), "arabic": _short(p_ar), "latin": _short(p_la)},
        "recall": {"all": _short(r_all), "arabic": _short(r_ar), "latin": _short(r_la)},
        "kappa": k,
        "robust": {v: _robust(prec, v) for v in ("conservative", "liberal")},
    }


def _robust(prec: dict, variant: str) -> bool:
    a, r = prec["all"][variant], prec["arabic"][variant]
    return a["n"] > 0 and r["n"] > 0 and a["wilson_eff"][0] >= PRECISION_LB and r["wilson_eff"][0] >= PRECISION_LB


def _short(p: dict) -> dict:
    return {k: p[k] for k in ("k", "n", "p", "wilson", "deff", "n_eff", "wilson_eff", "clusters")}


def _contract_time(meta_dir: str | None, run_doc: dict) -> dict:
    if not meta_dir:
        return {"available": False}
    rows = []
    scripts = {t["id"]: t.get("script") for t in run_doc.get("templates", [])}
    for p in sorted(Path(meta_dir).glob("*.meta.json")):
        m = read_json(p)
        if m.get("format") != "lutea-v0.contract-meta/0.1":
            continue
        rows.append({"template": m.get("template"), "role": m.get("author_role"),
                     "minutes": m.get("minutes_active"), "script": scripts.get(m.get("template"))})
    mins = sorted(r["minutes"] for r in rows if isinstance(r["minutes"], (int, float)))

    def q(xs, f):
        if not xs:
            return None
        i = f * (len(xs) - 1)
        lo, hi = int(i), min(int(i) + 1, len(xs) - 1)
        return xs[lo] + (xs[hi] - xs[lo]) * (i - lo)

    by = defaultdict(list)
    for r in rows:
        if isinstance(r["minutes"], (int, float)):
            by[f"{r['role']}/{r['script']}"].append(r["minutes"])
    return {"available": True, "templates": len(rows), "median_minutes": q(mins, 0.5),
            "iqr_minutes": [q(mins, 0.25), q(mins, 0.75)],
            "by_role_and_script": {k: {"n": len(v), "median": q(sorted(v), 0.5)} for k, v in sorted(by.items())}}


# ---------------------------------------------------------------------------------------------
# Markdown

VERDICT_AR = {
    "pass": "ناجحة (تبلغ البوابة)",
    "review": "تُخفَّض إلى «مراجعة»",
    "review-insufficient": "«مراجعة»: بيانات لا تكفي للحكم",
    "redesign": "فاشلة: يُعاد تصميم تعبير العقد عنها",
}


def _f(x, nd=3):
    return "—" if x is None else (f"{x:.{nd}f}" if isinstance(x, float) else str(x))


def markdown(res: dict) -> str:
    out = []
    if res.get("synthetic"):
        out += ["> **SYNTHETIC — بيانات اصطناعية لاختبار الأدوات، ليست نتائج.** لا يُستشهد بأي رقم هنا.", ""]
    out += ["# نتائج بوابة الصلاحية V0", "",
            f"المدخلات: `{res['inputs']['run']}` (الوسم: {res['inputs'].get('run_label')})، "
            f"والمفتاح `{res['inputs']['key_sha256'][:12]}…`، والخلافات بين المقيّمَين: {res['inputs']['disagreements']}.", "",
            "## الحكم لكل قاعدة", "",
            "| القاعدة | الحكم | الدقة (الكل) [حد Wilson الأدنى الفعّال] | الدقة (العربية) | الاسترجاع (الكل / العربية) | κ | لاتينية وحدها |",
            "|---|---|---|---|---|---|---|"]
    for rt, v in res["rules"].items():
        pa, pr = v["precision"]["all"], v["precision"]["arabic"]
        ra, rr = v["recall"]["all"], v["recall"]["arabic"]
        out.append(
            f"| `{rt}` | {VERDICT_AR[v['verdict']]} | {pa['k']}/{pa['n']} = {_f(pa['p'])} [{_f(pa['wilson_eff'][0])}] | "
            f"{pr['k']}/{pr['n']} = {_f(pr['p'])} [{_f(pr['wilson_eff'][0])}] | {_f(ra['p'])} / {_f(rr['p'])} | "
            f"{_f(v['kappa'])} | {'نعم' if v['latin_only'] else 'لا'} |")
    fl = res["format_level"]
    pp = fl["pooled_precision"]["primary"]
    out += ["", f"**على مستوى الصيغة:** الدقة المجمّعة {pp['k']}/{pp['n']} = {_f(pp['p'])} "
                f"(Wilson الفعّال [{_f(pp['wilson_eff'][0])}، {_f(pp['wilson_eff'][1])}])؛ "
                f"إعادة تصميم العقد: {'نعم' if fl['contract_redesign'] else 'لا'}.", ""]
    out += ["## أسباب الأحكام", ""]
    for rt, v in res["rules"].items():
        out.append(f"- `{rt}`: " + ("؛ ".join(v["reasons"]) if v["reasons"] else "كل المعايير متحققة"))
    out += ["", "التفاصيل كلها (الضرر، والامتناع، والتغطية، والمسح على التسامح، وفحص الزرع، وزمن كتابة العقد) في ملف JSON.", ""]
    return "\n".join(out)
