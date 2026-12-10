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

RESULTS_FORMAT = "tastir-v0.results/0.1"

# The thresholds, verbatim from docs/roadmap.md §V0, and their operational reading (§8).
PRECISION_LB = 0.90  # «دقة ≥ 90% (يُبلَّغ معها حد Wilson الأدنى)»: Wilson LB (effective n) ≥ 0.90
RECALL_MIN = 0.70  # «استرجاع ≥ 70% للعيوب المزروعة»: point estimate on primary-level plants
KAPPA_MIN = 0.60  # «اتفاق المقيّمَين κ ≥ 0.6 على الطبيعية»: Cohen's kappa, point estimate
REDESIGN_BELOW = 0.75  # «دقة < 75%»: point estimate below 0.75 and adjusted Wilson UB below 0.90
N_MIN = stats.min_n_zero_errors(PRECISION_LB)  # 35
RECALL_N_MIN = 40  # valid primary-level plants per rule and script (80 for both) for a recall verdict
SPREAD_TEMPLATES = 5  # a precision verdict needs alarms from at least 5 templates...
SPREAD_FAMILIES = 3  # ...of at least 3 families (one contract must not carry the estimate)
GEOMETRIC = ("align-edge", "spacing", "center", "no-overflow")
SWEEP = (0.25, 0.5, 0.75, 1.0, 1.5, 2.0, 3.0)
VARIANTS = ("primary", "conservative", "liberal")


def analyze(run_dir: str, key_path: str, label_paths: list[str], *, consensus: str | None = None,
            contract_meta: str | None = None, seed: str = "tastir-v0-analysis",
            exploratory: bool = False) -> dict:
    run = Path(run_dir)
    run_doc = read_json(run / "run.json")
    plants = read_json(run / "plants.json")["plants"]
    key_doc = read_json(key_path)
    key = key_doc["items"]
    key_sha = sha256_file(key_path)
    docs = [read_json(p) for p in label_paths]
    cons_doc = read_json(consensus) if consensus else None

    problems = []
    if run_doc.get("split") != "eval" and not exploratory:
        problems.append(f"the run is on split {run_doc.get('split')!r}: the gate is computed on the evaluation "
                        "templates only (PREREGISTRATION §3); pass exploratory=True for anything else")
    pseudo_packet = {"key_sha256": key_sha, "items": [{"item": i} for i in key]}
    for d, path in zip(docs, label_paths):
        problems += [f"{path}: {x}" for x in L.validate(d, pseudo_packet)]
    if docs[0].get("rater") == docs[1].get("rater"):
        problems.append("the two label files have the same rater")
    la, lb = L.by_item(docs[0]), L.by_item(docs[1])
    disputed = {i for i in key if L.binary(la.get(i)) is None or L.binary(lb.get(i)) is None
                or L.binary(la.get(i)) != L.binary(lb.get(i))}
    if cons_doc is not None:
        problems += [f"{consensus}: {x}" for x in L.validate(cons_doc)]
        if cons_doc.get("created_by") not in ("consensus", "synthetic"):
            problems.append(f"{consensus}: created_by must be consensus")
        if (cons_doc.get("packet") or {}).get("key_sha256") != key_sha:
            problems.append(f"{consensus}: made on a packet whose key is not {key_path}")
        extra = {x["item"] for x in cons_doc.get("labels", [])} - disputed
        if extra:
            problems.append(f"{consensus}: {len(extra)} label(s) on items the raters did not disagree on")
    flags = [bool(run_doc.get("synthetic")), bool(key_doc.get("synthetic"))] + \
        [bool(d.get("synthetic")) for d in docs] + ([bool(cons_doc.get("synthetic"))] if cons_doc else [])
    if any(flags) and not all(flags):
        problems.append("synthetic and real inputs are mixed")
    if problems:
        raise SystemExit("analysis refused:\n  " + "\n  ".join(problems))
    synthetic = all(flags)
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

    def zoom_only(item: str) -> bool:
        if item in lc and lc[item].get("answer") == "yes":
            return lc[item].get("visibility") == "zoom-only"
        yes = [x for x in (la.get(item), lb.get(item)) if x and x.get("answer") == "yes"]
        return bool(yes) and all(x.get("visibility") == "zoom-only" for x in yes)

    # natural alarms: shown items, and the ones the kit could not show (not true, §7.1) ---------------
    units = []
    weight_of = {}
    for i, k in key.items():
        if k["source"] == "natural-alarm":
            w = float(k.get("weight", 1.0))
            weight_of[(k["rule_type"], k["script"])] = w
            units.append({"item": i, "template": k["template"], "family": k.get("family") or k["template"],
                          "script": k["script"], "rule_type": k["rule_type"], "weight": w, "uid": k.get("uid")})
    for d in key_doc.get("dropped", []):
        if d.get("source") == "natural-alarm":
            units.append({"item": None, "template": d["template"], "family": d.get("family") or d["template"],
                          "script": d["script"], "rule_type": d["rule_type"],
                          "weight": weight_of.get((d["rule_type"], d["script"]), 1.0), "uid": d.get("uid")})

    def y(u: dict, v: str) -> int:
        return 1 if (u["item"] is not None and final(u["item"], v)) else 0

    def prop(sel: list, fn) -> dict:
        g, w = defaultdict(list), defaultdict(list)
        for u in sel:
            g[u["template"]].append(fn(u))
            w[u["template"]].append(u["weight"])
        weighted = any(abs(x - 1.0) > 1e-12 for ws in w.values() for x in ws)
        out = stats.clustered_proportion(list(g.values()), weights=list(w.values()) if weighted else None)
        out["templates"] = len(g)
        out["families"] = len({u["family"] for u in sel})
        out["weighted"] = weighted
        return out

    precision, harm, zoom = {}, {}, {}
    for rt in RULE_TYPES:
        precision[rt], harm[rt], zoom[rt] = {}, {}, {}
        for sc in SCRIPTS + ("all",):
            sel = [u for u in units if u["rule_type"] == rt and (sc == "all" or u["script"] == sc)]
            row = {v: prop(sel, lambda u, v=v: y(u, v)) for v in VARIANTS}
            fam = defaultdict(list)
            for u in sel:
                fam[u["family"]].append(y(u, "primary"))
            row["family_bootstrap"] = stats.cluster_bootstrap(
                fam, lambda xs: (sum(xs) / len(xs)) if xs else None, resamples=2000, seed=_seed(seed, rt, sc, "f"))
            precision[rt][sc] = row
            harm[rt][sc] = prop(sel, lambda u: 1 if (u["item"] is not None and harmful(u["item"])) else 0)
            true_ones = [u for u in sel if y(u, "primary")]
            zoom[rt][sc] = {"true_alarms": len(true_ones),
                            "zoom_only": sum(1 for u in true_ones if zoom_only(u["item"])),
                            "share": (sum(1 for u in true_ones if zoom_only(u["item"])) / len(true_ones))
                            if true_ones else None}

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
    primary_level = lambda p: p["level"] in ("L2", "L3", "single")  # noqa: E731
    recall, manipulation, boundary = {}, {}, {}
    for rt in RULE_TYPES:
        recall[rt], manipulation[rt], boundary[rt] = {}, {}, {}
        for sc in SCRIPTS + ("all",):
            sel = [p for p in valid if p["rule_type"] == rt and (sc == "all" or p["script"] == sc)]
            recall[rt][sc] = recall_table([p for p in sel if primary_level(p)])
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

    # pooled natural and planted precision (secondary, §7.2: it follows how many plants there are) --
    pooled_with_plants = {}
    for rt in RULE_TYPES:
        nat = [u for u in units if u["rule_type"] == rt]
        det = [p for p in valid if p["rule_type"] == rt and primary_level(p) and outcome(p) == "detected"]
        k_ = sum(y(u, "primary") for u in nat) + len(det)
        n_ = len(nat) + len(det)
        pooled_with_plants[rt] = {"k": k_, "n": n_, "p": (k_ / n_) if n_ else None,
                                  "wilson": list(stats.wilson(k_, n_))}

    # tolerance sweep (assumption ا-2, exploratory) ---------------------------------------------
    natural = read_json(run / "natural.json")
    delta_of = {a["uid"]: a.get("delta") for a in natural["alarms"]}
    sweep = {}
    for rt in GEOMETRIC:
        sweep[rt] = {"note": "exploratory; only tolerances at or above each rule's own are meaningful (alarms "
                             "under a larger tolerance are a subset of the labelled ones); recall on "
                             "primary-level plants", "rows": {}}
        for sc in SCRIPTS + ("all",):
            rows = []
            for t in SWEEP:
                sel = [u for u in units if u["rule_type"] == rt and (sc == "all" or u["script"] == sc)
                       and delta_of.get(u["uid"]) is not None and abs(delta_of[u["uid"]]) > t]
                pl = [p for p in valid if p["rule_type"] == rt and primary_level(p)
                      and (sc == "all" or p["script"] == sc)]
                det = [p for p in pl if outcome(p) == "detected"
                       and p["detection"].get("delta") is not None and abs(p["detection"]["delta"]) > t]
                pr = prop(sel, lambda u: y(u, "primary"))
                rows.append({"tolerance_px": t, "alarms": pr["n"], "precision": pr["p"],
                             "wilson_eff": pr["wilson_eff"], "plants": len(pl),
                             "recall": (len(det) / len(pl)) if pl else None})
            sweep[rt]["rows"][sc] = rows
        sweep[rt]["a2"] = _a2_reading(sweep[rt]["rows"]["all"])

    # contract-writing time ------------------------------------------------------------------
    summary = read_json(run / "summary.json")
    timing = _contract_time(contract_meta, run_doc, summary.get("covered_elements") or {})

    # verdicts -------------------------------------------------------------------------------------
    rules = {}
    for rt in RULE_TYPES:
        rules[rt] = _verdict(rt, precision[rt], recall[rt], agreement[rt]["all"]["natural"], synthetic, "primary")
        others = {v: _verdict(rt, precision[rt], recall[rt], agreement[rt]["all"]["natural"], synthetic, v)["verdict"]
                  for v in ("conservative", "liberal")}
        rules[rt]["verdict_under"] = others
        rules[rt]["robust"] = others["conservative"] == rules[rt]["verdict"]
    pooled = {v: prop(units, lambda u, v=v: y(u, v)) for v in VARIANTS}
    p0 = pooled["primary"]
    format_redesign = p0["p"] is not None and p0["p"] < REDESIGN_BELOW and p0["wilson_eff"][1] < PRECISION_LB

    return {
        "format": RESULTS_FORMAT,
        "synthetic": synthetic,
        "exploratory": exploratory or run_doc.get("split") != "eval",
        "notice": ("SYNTHETIC — بيانات اصطناعية لاختبار الأدوات، ليست نتائج" if synthetic else None),
        "inputs": {
            "run": str(run.resolve()),
            "run_label": run_doc.get("label"),
            "split": run_doc.get("split"),
            "key_sha256": key_sha,
            "labels": [{"path": str(Path(p).resolve()), "sha256": sha256_file(p), "rater": d.get("rater"),
                        "created_by": d.get("created_by")} for p, d in zip(label_paths, docs)],
            "consensus": ({"path": str(Path(consensus).resolve()), "sha256": sha256_file(consensus),
                           "items": len(lc)} if consensus else None),
            "disagreements": len(disputed),
            "dropped_by_kit": len(key_doc.get("dropped", [])),
        },
        "thresholds": {"precision_wilson_lb": PRECISION_LB, "recall": RECALL_MIN, "kappa": KAPPA_MIN,
                       "redesign_below": REDESIGN_BELOW, "n_min_effective": N_MIN,
                       "recall_n_min": RECALL_N_MIN, "spread_templates": SPREAD_TEMPLATES,
                       "spread_families": SPREAD_FAMILIES, "icc_floor": stats.ICC_FLOOR},
        "rules": rules,
        "format_level": {"pooled_precision": pooled, "contract_redesign": format_redesign},
        "precision": precision,
        "precision_with_plants": pooled_with_plants,
        "harm": harm,
        "zoom_only_true_alarms": zoom,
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


def _a2_reading(rows: list) -> str:
    """The pre-registered reading of assumption ا-2 for one rule (§1), on all scripts: supported when
    the rule meets the precision criterion at 0.5 px; contradicted when it does not, but does at 1.0
    or 1.5 px with recall still at least 0.70; undetermined otherwise."""
    at = {r["tolerance_px"]: r for r in rows}

    def ok(r):
        return r and r["alarms"] and r["wilson_eff"][0] >= PRECISION_LB

    if ok(at.get(0.5)):
        return "supported"
    for t in (1.0, 1.5):
        r = at.get(t)
        if ok(r) and r["recall"] is not None and r["recall"] >= RECALL_MIN:
            return "contradicted"
    return "undetermined"


def _seed(seed: str, *parts) -> int:
    from .common import h_int

    return h_int(seed, *parts)


def _verdict(rt: str, prec: dict, rec: dict, kappa: dict, synthetic: bool, variant: str = "primary") -> dict:
    p_all, p_ar, p_la = prec["all"][variant], prec["arabic"][variant], prec["latin"][variant]
    r_all, r_ar, r_la = rec["all"], rec["arabic"], rec["latin"]
    k = kappa.get("kappa")
    reasons = []

    def spread_ok(p):
        return p.get("templates", 0) >= SPREAD_TEMPLATES and p.get("families", 0) >= SPREAD_FAMILIES

    def lb_ok(p):
        return p["n"] > 0 and p["wilson_eff"][0] >= PRECISION_LB and spread_ok(p)

    def rec_ok(r, n_min):
        return r["n"] >= n_min and r["p"] is not None and r["p"] >= RECALL_MIN

    criteria = {
        "precision_all": lb_ok(p_all),
        "precision_arabic": lb_ok(p_ar),
        "recall_all": rec_ok(r_all, 2 * RECALL_N_MIN),
        "recall_arabic": rec_ok(r_ar, RECALL_N_MIN),
        "kappa": k is not None and k >= KAPPA_MIN,
    }
    redesign = p_all["p"] is not None and p_all["p"] < REDESIGN_BELOW and p_all["wilson_eff"][1] < PRECISION_LB
    insufficient = []
    for name, p in (("precision_all", p_all), ("precision_arabic", p_ar)):
        if p["n_eff"] < N_MIN:
            insufficient.append(f"{name}: n_eff {p['n_eff']:.1f} < {N_MIN}")
        if not spread_ok(p):
            insufficient.append(f"{name}: alarms from {p.get('templates', 0)} template(s) and "
                                f"{p.get('families', 0)} famil(ies) < {SPREAD_TEMPLATES} and {SPREAD_FAMILIES}")
    for name, r, n_min in (("recall_all", r_all, 2 * RECALL_N_MIN), ("recall_arabic", r_ar, RECALL_N_MIN)):
        if r["n"] < n_min:
            insufficient.append(f"{name}: {r['n']} plants < {n_min}")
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
    latin_only = (not (criteria["precision_arabic"] and criteria["recall_arabic"])) and lb_ok(p_la) \
        and rec_ok(r_la, RECALL_N_MIN)
    return {
        "verdict": verdict,
        "variant": variant,
        "synthetic": synthetic,
        "criteria": criteria,
        "latin_only": latin_only,
        "reasons": reasons,
        "precision": {"all": _short(p_all), "arabic": _short(p_ar), "latin": _short(p_la)},
        "recall": {"all": _short(r_all), "arabic": _short(r_ar), "latin": _short(r_la)},
        "kappa": k,
    }


def _short(p: dict) -> dict:
    return {k: p.get(k) for k in ("k", "n", "p", "wilson", "deff", "n_eff", "wilson_eff", "clusters",
                                  "templates", "families")}


def _contract_time(meta_dir: str | None, run_doc: dict, covered: dict) -> dict:
    if not meta_dir:
        return {"available": False}
    rows = []
    scripts = {t["id"]: t.get("script") for t in run_doc.get("templates", [])}
    for p in sorted(Path(meta_dir).glob("*.meta.json")):
        m = read_json(p)
        if m.get("format") != "tastir-v0.contract-meta/0.1":
            continue
        mins = m.get("minutes_active")
        n_el = covered.get(m.get("template"))
        rows.append({"template": m.get("template"), "role": m.get("author_role"), "minutes": mins,
                     "script": scripts.get(m.get("template")), "covered_elements": n_el,
                     "minutes_per_element": (mins / n_el) if isinstance(mins, (int, float)) and n_el else None})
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
    per_el = sorted(r["minutes_per_element"] for r in rows if r["minutes_per_element"] is not None)
    return {"available": True, "templates": len(rows), "median_minutes": q(mins, 0.5),
            "median_minutes_per_element": q(per_el, 0.5), "rows": rows,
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
    if res.get("exploratory"):
        out += ["> **استكشافي:** ليس التشغيل المجمَّد على قوالب التقييم، فلا حكم بوابة فيه.", ""]
    out += ["# نتائج بوابة الصلاحية V0", "",
            f"المدخلات: `{res['inputs']['run']}` (الوسم: {res['inputs'].get('run_label')})، "
            f"والمفتاح `{res['inputs']['key_sha256'][:12]}…`، والخلافات بين المقيّمَين: {res['inputs']['disagreements']}.", "",
            "## الحكم لكل قاعدة", "",
            "| القاعدة | الحكم | الدقة (الكل) [حد Wilson الأدنى الفعّال] | الدقة (العربية) | الاسترجاع (الكل / العربية) | κ | لاتينية وحدها | متين |",
            "|---|---|---|---|---|---|---|---|"]
    for rt, v in res["rules"].items():
        pa, pr = v["precision"]["all"], v["precision"]["arabic"]
        ra, rr = v["recall"]["all"], v["recall"]["arabic"]
        out.append(
            f"| `{rt}` | {VERDICT_AR[v['verdict']]} | {pa['k']}/{pa['n']} = {_f(pa['p'])} [{_f(pa['wilson_eff'][0])}] | "
            f"{pr['k']}/{pr['n']} = {_f(pr['p'])} [{_f(pr['wilson_eff'][0])}] | {_f(ra['p'])} / {_f(rr['p'])} | "
            f"{_f(v['kappa'])} | {'نعم' if v['latin_only'] else 'لا'} | {'نعم' if v['robust'] else 'غير متين'} |")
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
