#!/usr/bin/env python3
"""Inter-labeller agreement for R2 label files (tastir.r2.labels/0.1) against label tasks.

Neutral like make_tasks.py: it never looks at any R2 method output.
"""
import argparse
import json
import sys
from pathlib import Path

LABELS_FORMAT = "tastir.r2.labels/0.1"
TASK_FORMAT = "tastir.r2.label-task/0.1"
VERDICTS = ("intended", "coincidental", "unsure")


class AgreementError(Exception):
    pass


# ---------- statistics ----------

def confusion(pairs, cats):
    m = {a: {b: 0 for b in cats} for a in cats}
    for a, b in pairs:
        m[a][b] += 1
    return m


def cohen_kappa(pairs):
    """pairs: [(a, b)] with any hashable categories. Returns None when undefined."""
    n = len(pairs)
    if n == 0:
        return None
    cats = sorted({x for p in pairs for x in p})
    po = sum(1 for a, b in pairs if a == b) / n
    pe = sum((sum(1 for a, _ in pairs if a == c) / n) * (sum(1 for _, b in pairs if b == c) / n) for c in cats)
    if abs(1 - pe) < 1e-12:
        return None
    return (po - pe) / (1 - pe)


def krippendorff_alpha_nominal(pairs):
    """Two coders, no missing values. Coincidence-matrix form: 1 - (N-1) * sum_{c!=k} o_ck / sum_{c!=k} n_c n_k."""
    n = len(pairs)
    if n == 0:
        return None
    cats = sorted({x for p in pairs for x in p})
    o = {c: {k: 0 for k in cats} for c in cats}
    for a, b in pairs:
        o[a][b] += 1
        o[b][a] += 1
    nc = {c: sum(o[c].values()) for c in cats}
    big_n = 2 * n
    obs = sum(o[c][k] for c in cats for k in cats if c != k)
    exp = sum(nc[c] * nc[k] for c in cats for k in cats if c != k)
    if exp == 0:
        return None
    return 1 - (big_n - 1) * obs / exp


def stats_block(pairs, cats):
    return {
        "n": len(pairs),
        "kappa": cohen_kappa(pairs),
        "alpha_nominal": krippendorff_alpha_nominal(pairs),
        "percent_agreement": (sum(1 for a, b in pairs if a == b) / len(pairs)) if pairs else None,
        "confusion": {"rows": "labeler_A", "cols": "labeler_B", "matrix": confusion(pairs, cats)},
    }


def binary_views(triples):
    """triples: [(key, a, b)] with a, b in VERDICT-like categories (a 'unsure' value is allowed).
    Two treatments: unsure counted as the negative class, or items with an unsure dropped."""
    pos = "yes"
    as_not = [(("yes" if a == pos else "no"), ("yes" if b == pos else "no")) for _, a, b in triples]
    excluded = [(a, b) for _, a, b in triples if a != "unsure" and b != "unsure"]
    return {
        "unsure_as_negative": stats_block(as_not, ["no", "yes"]),
        "unsure_excluded": stats_block([("yes" if a == pos else "no", "yes" if b == pos else "no") for a, b in excluded],
                                       ["no", "yes"]),
    }


def jaccard(a, b):
    a, b = set(a), set(b)
    u = a | b
    return None if not u else len(a & b) / len(u)


def rel_close(a, b, tol=0.02):
    if a is None or b is None:
        return None
    m = max(abs(a), abs(b))
    return True if m == 0 else abs(a - b) / m < tol


# ---------- loading ----------

def load_json(p):
    try:
        return json.loads(Path(p).read_text(encoding="utf-8"))
    except Exception as e:
        raise AgreementError("cannot read %s: %s" % (p, e))


def load_tasks(tasks_dir):
    tasks = {}
    for p in sorted(Path(tasks_dir).glob("*.json")):
        t = load_json(p)
        if t.get("format") != TASK_FORMAT:
            continue
        tasks[t["task_sha256"]] = t
    if not tasks:
        raise AgreementError("no label tasks found in %s" % tasks_dir)
    return tasks


def load_labeler(path, tasks, allow_simulated):
    p = Path(path)
    files = sorted(p.glob("*.json")) if p.is_dir() else [p]
    if not files:
        raise AgreementError("no label files in %s" % path)
    by_task, labeler, simulated = {}, None, False
    by_capture = {}
    for t in tasks.values():
        by_capture.setdefault(t.get("capture_id"), set()).add(t["task_sha256"])
    for f in files:
        d = load_json(f)
        if d.get("format") != LABELS_FORMAT:
            raise AgreementError("%s: not a %s file" % (f, LABELS_FORMAT))
        if d.get("simulated") is True:
            if not allow_simulated:
                raise AgreementError("%s: contains simulated labels; refused (use --allow-simulated, tests only)" % f)
            simulated = True
        lid = d.get("labeler_id")
        if not lid:
            raise AgreementError("%s: no labeler_id" % f)
        if labeler is None:
            labeler = lid
        elif labeler != lid:
            raise AgreementError("%s: labeler_id %r differs from %r within one input" % (f, lid, labeler))
        sha = d.get("task_sha256")
        if sha not in tasks:
            cap = d.get("capture_id")
            if cap in by_capture:
                raise AgreementError("%s: task version mismatch for capture %s (labels were made on task %s)"
                                     % (f, cap, sha))
            raise AgreementError("%s: task %s not found in the tasks directory" % (f, sha))
        if sha in by_task:
            raise AgreementError("%s: second label file for task %s" % (f, sha))
        by_task[sha] = d
    return labeler, by_task, simulated


# ---------- comparison ----------

def group_verdict(d, gid):
    g = (d.get("decisions", {}).get("groups") or {}).get(gid)
    return None if g is None else g.get("verdict")


def run(a_path, b_path, tasks_dir, allow_simulated=False):
    tasks = load_tasks(tasks_dir)
    la, A, sim_a = load_labeler(a_path, tasks, allow_simulated)
    lb, B, sim_b = load_labeler(b_path, tasks, allow_simulated)
    if la == lb:
        raise AgreementError("both inputs have the same labeler_id %r" % la)
    common = sorted(set(A) & set(B))
    disagreements = []

    def dis(sha, kind, item, a, b):
        disagreements.append({"task_sha256": sha, "capture_id": tasks[sha].get("capture_id"), "kind": kind,
                              "item": item, "labeler_A": a, "labeler_B": b})

    # candidate groups
    triples = []
    incomplete = []
    for sha in common:
        for g in tasks[sha]["groups"]:
            va, vb = group_verdict(A[sha], g["group_id"]), group_verdict(B[sha], g["group_id"])
            if va not in VERDICTS or vb not in VERDICTS:
                incomplete.append({"task_sha256": sha, "group_id": g["group_id"], "A": va, "B": vb})
                continue
            key = (sha, g["group_id"])
            triples.append((key, "yes" if va == "intended" else va, "yes" if vb == "intended" else vb))
            if va != vb:
                dis(sha, "group", g["group_id"], va, vb)
            da = sorted((A[sha]["decisions"]["groups"][g["group_id"]].get("drifted") or []))
            db = sorted((B[sha]["decisions"]["groups"][g["group_id"]].get("drifted") or []))
            if da != db:
                dis(sha, "drifted-members", g["group_id"], da, db)
    groups_out = binary_views(triples)
    groups_out["three_way"] = stats_block([(a, b) for _, a, b in triples], ["coincidental", "unsure", "yes"])
    groups_out["incomplete_items"] = incomplete

    # missed lines
    for sha in common:
        ma = sorted(sorted(m.get("elements", [])) for m in (A[sha]["decisions"].get("missed_lines") or []))
        mb = sorted(sorted(m.get("elements", [])) for m in (B[sha]["decisions"].get("missed_lines") or []))
        if ma != mb:
            dis(sha, "missed-lines", "-", ma, mb)

    # scale
    sc_triples, kinds, ratio_cmp, jac = [], [], [], []
    per_page = []
    for sha in common:
        sa, sb = A[sha]["decisions"].get("scale") or {}, B[sha]["decisions"].get("scale") or {}
        da, db = sa.get("declared"), sb.get("declared")
        if da in ("yes", "no", "unsure") and db in ("yes", "no", "unsure"):
            sc_triples.append((sha, da, db))
        entry = {"task_sha256": sha, "capture_id": tasks[sha].get("capture_id"), "declared": [da, db]}
        if da != db:
            dis(sha, "scale-declared", "-", da, db)
        if da == "yes" and db == "yes":
            entry["kind"] = [sa.get("kind"), sb.get("kind")]
            kinds.append(sa.get("kind") == sb.get("kind"))
            if sa.get("kind") != sb.get("kind"):
                dis(sha, "scale-kind", "-", sa.get("kind"), sb.get("kind"))
            if sa.get("kind") in ("geometric", "linear") and sb.get("kind") == sa.get("kind"):
                ok = rel_close(sa.get("ratio_or_step"), sb.get("ratio_or_step"))
                if ok is not None:
                    ratio_cmp.append(ok)
                    entry["ratio_or_step_agree"] = ok
                    if not ok:
                        dis(sha, "scale-ratio", "-", sa.get("ratio_or_step"), sb.get("ratio_or_step"))
            j = jaccard(sa.get("sizes_in") or [], sb.get("sizes_in") or [])
            entry["sizes_jaccard"] = j
            if j is not None:
                jac.append(j)
                if j < 1:
                    dis(sha, "scale-sizes", "-", sorted(sa.get("sizes_in") or []), sorted(sb.get("sizes_in") or []))
        per_page.append(entry)
    scale_out = {
        "declared": binary_views(sc_triples),
        "kind_agreement": (sum(kinds) / len(kinds)) if kinds else None,
        "kind_pages": len(kinds),
        "ratio_or_step_agreement": (sum(ratio_cmp) / len(ratio_cmp)) if ratio_cmp else None,
        "ratio_or_step_pages": len(ratio_cmp),
        "sizes_jaccard_mean": (sum(jac) / len(jac)) if jac else None,
        "sizes_jaccard_pages": len(jac),
        "per_page": per_page,
    }

    # spacing unit and grid
    def same_num(x, y):
        return (x is None and y is None) or (x is not None and y is not None and abs(x - y) < 1e-9)

    sp, gr = [], []
    for sha in common:
        pa, pb = A[sha]["decisions"].get("spacing_unit") or {}, B[sha]["decisions"].get("spacing_unit") or {}
        ok = same_num(pa.get("value"), pb.get("value"))
        sp.append(ok)
        if not ok:
            dis(sha, "spacing-unit", "-", pa.get("value"), pb.get("value"))
        ga, gb = A[sha]["decisions"].get("grid") or {}, B[sha]["decisions"].get("grid") or {}
        ok = same_num(ga.get("columns"), gb.get("columns")) and same_num(ga.get("gutter"), gb.get("gutter"))
        gr.append(ok)
        if not ok:
            dis(sha, "grid", "-", {"columns": ga.get("columns"), "gutter": ga.get("gutter")},
                {"columns": gb.get("columns"), "gutter": gb.get("gutter")})

    result = {
        "format": "tastir.r2.agreement/0.1",
        "labelers": {"A": la, "B": lb},
        "contains_simulated": bool(sim_a or sim_b),
        "tasks": {"in_common": len(common), "only_A": len(set(A) - set(B)), "only_B": len(set(B) - set(A))},
        "groups": groups_out,
        "scale": scale_out,
        "spacing_unit": {"pages": len(sp), "agreement": (sum(sp) / len(sp)) if sp else None},
        "grid": {"pages": len(gr), "agreement": (sum(gr) / len(gr)) if gr else None},
        "disagreement_count": len(disagreements),
    }
    if not result["contains_simulated"]:
        del result["contains_simulated"]
    else:
        result["contains_simulated"] = True
    disagreements.sort(key=lambda d: (d["task_sha256"], d["kind"], str(d["item"])))
    return result, disagreements


def dumps(obj):
    return json.dumps(obj, sort_keys=True, ensure_ascii=False, indent=1) + "\n"


def main(argv=None):
    ap = argparse.ArgumentParser(prog="agreement.py", description=__doc__)
    ap.add_argument("labels_a")
    ap.add_argument("labels_b")
    ap.add_argument("--tasks", required=True)
    ap.add_argument("--out", required=True)
    ap.add_argument("--allow-simulated", action="store_true")
    args = ap.parse_args(argv)
    try:
        result, dis = run(args.labels_a, args.labels_b, args.tasks, args.allow_simulated)
    except AgreementError as e:
        print("error: %s" % e, file=sys.stderr)
        return 1
    out = Path(args.out)
    out.parent.mkdir(parents=True, exist_ok=True)
    out.write_text(dumps(result), encoding="utf-8")
    (out.parent / "disagreements.json").write_text(dumps(dis), encoding="utf-8")
    print("wrote %s and %s (%d disagreements)" % (out, out.parent / "disagreements.json", len(dis)))
    return 0


if __name__ == "__main__":
    sys.exit(main())
