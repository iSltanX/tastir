"""The evaluation run (PREREGISTRATION §5–§8): label-free part.

1. Measure and check every template of the chosen split under its contract (screenshot kept).
2. Plant defects (contract-aware sites, seeded), measure and check each mutant, verify the plant,
   and record whether its site's finding became a violation.
3. Write the natural alarms and the pass findings (the raters' material), the label-free tables
   (recall, abstention, alarm counts per rule and script, coverage, timings) and the provenance.

Everything that depends on human labels is in `analyze`. The alarm counts written here are the
sample-size checkpoint of PREREGISTRATION §9.3: they are known before any label is seen.
"""

from __future__ import annotations

import concurrent.futures as cf
import math
import shutil
import time
from collections import Counter, defaultdict
from pathlib import Path

from . import pipeline, plant as P, stats
from .common import (
    RULE_TYPES,
    SCRIPTS,
    SceneIndex,
    h,
    provenance,
    read_json,
    seeded_order,
    sha256_file,
    status,
    write_json,
)

CORPUS_FORMAT = "tastir-v0.corpus/0.1"
RUN_FORMAT = "tastir-v0.run/0.1"

MEASUREMENT_ABSTAIN = {
    "geometry-unknown",
    "font-file-unavailable",
    "insufficient-members",
    "no-match",
    "not-applicable",
    "unit-not-convertible",
}
CONTRACT_ABSTAIN = {"excepted-by-contract", "not-adopted"}


def load_corpus(path: str | Path) -> dict:
    path = Path(path)
    corpus = read_json(path)
    if corpus.get("format") != CORPUS_FORMAT:
        raise SystemExit(f"{path}: not a {CORPUS_FORMAT} manifest")
    base = path.resolve().parent
    seen = set()
    for t in corpus["templates"]:
        if t["id"] in seen:
            raise SystemExit(f"duplicate template id {t['id']}")
        seen.add(t["id"])
        for k in ("entry", "contract", "contract_meta"):
            if t.get(k):
                t[k + "_path"] = str((base / t[k]).resolve())
        if t.get("script") not in ("arabic", "bidi", "latin"):
            raise SystemExit(f"{t['id']}: script must be arabic, bidi or latin")
    corpus["_path"] = str(path.resolve())
    corpus["_sha256"] = sha256_file(path)
    return corpus


# ---------------------------------------------------------------------------------------------


def run(
    corpus_path: str,
    out_dir: str,
    tools: pipeline.Tools,
    *,
    split: str = "eval",
    seed: str = "tastir-v0",
    target: int = 96,
    max_attempts: int = 5,
    manipulation_rate: float = 0.125,
    workers: int = 2,
    label: str | None = None,
) -> dict:
    corpus = load_corpus(corpus_path)
    out = Path(out_dir)
    out.mkdir(parents=True, exist_ok=True)
    templates = [t for t in corpus["templates"] if split == "all" or t.get("split") == split]
    t_start = time.time()
    log: list[str] = []

    # 1. originals ------------------------------------------------------------------------
    originals: dict[str, dict] = {}
    for t in templates:
        d = out / "originals" / t["id"]
        vp = tuple(t.get("viewport") or tools.viewport)
        try:
            m = pipeline.measure(t["entry_path"], d, "page", tools, viewport=vp, screenshot=True)
        except Exception as exc:  # recorded as a failed template (§2.3), never a crash of the run
            m = pipeline.Measured(False, None, None, None, 0.0, f"exception: {exc!r}")
        rec = {"template": t["id"], "measure_seconds": round(m.seconds, 3), "ok": m.ok, "error": m.error}
        if m.ok:
            c = pipeline.check(m.scene, t["contract_path"], d / "page.findings.json", tools)
            rec.update({"check_ok": c.ok, "summary": c.summary, "check_error": c.error, "check_notes": c.notes})
            rec.update({"scene": _rel(m.scene, out), "fragment": _rel(m.fragment, out),
                        "screenshot": _rel(m.screenshot, out), "findings": _rel(c.findings, out)})
        originals[t["id"]] = rec
        log.append(f"original {t['id']}: {'ok' if m.ok else m.error}")

    contexts: dict[str, P.Context] = {}
    for t in templates:
        r = originals[t["id"]]
        if not (r.get("ok") and r.get("check_ok")):
            continue
        contexts[t["id"]] = P.Context(
            template=t["id"],
            html=Path(t["entry_path"]),
            scene=read_json(out / r["scene"]),
            fragment=read_json(out / r["fragment"]),
            findings=read_json(out / r["findings"]),
            contract=read_json(t["contract_path"]),
            contract_path=t["contract_path"],
        )

    # 2. plants ---------------------------------------------------------------------------
    slots = _allocate(contexts, seed, target)
    jobs = []
    for (rule_type, script), per_template in slots.items():
        k = 0
        for tid, n_slots, cands in per_template:
            for j in range(n_slots):
                mine = cands[j::n_slots]
                level = "single" if rule_type == "font-identity" else P.LEVELS[k % 3]
                jobs.append((rule_type, script, tid, k, level, mine))
                k += 1

    def do(job):
        rule_type, script, tid, k, level, mine = job
        try:
            return _fill_slot(contexts[tid], rule_type, script, k, level, mine, out, tools, seed,
                              max_attempts, manipulation_rate)
        except Exception as exc:  # §5.5: a failure is not detected, and is recorded
            return {"attempts": [{"id": f"{tid}-{rule_type}-{script[:2]}-{k:03d}-x", "template": tid,
                                  "rule_type": rule_type, "script": script, "slot": k, "level": level,
                                  "state": "measure-failed", "error": f"exception: {exc!r}"}]}

    results = []
    with cf.ThreadPoolExecutor(max_workers=max(1, workers)) as ex:
        for res in ex.map(do, jobs):
            results.append(res)
    plants = [p for r in results for p in r["attempts"]]

    # 3. tables ---------------------------------------------------------------------------
    t_by_id = {t["id"]: t for t in templates}
    natural, passes = _natural(contexts, t_by_id)
    summary = {
        "originals": _original_table(originals),
        "alarms": _alarm_counts(natural),
        "abstention": _abstention(contexts),
        "plants": _plant_tables(plants, target),
        "coverage": _coverage(contexts),
        "covered_elements": {tid: len({f["elements"][0] for f in ctx.findings.get("findings", [])})
                             for tid, ctx in contexts.items()},
    }
    summary["abstention"]["failed_templates"] = sorted(set(t_by_id) - set(contexts))
    run_doc = {
        "format": RUN_FORMAT,
        "label": label,
        "split": split,
        "seed": seed,
        "target_per_rule_and_script": target,
        "max_attempts": max_attempts,
        "manipulation_rate": manipulation_rate,
        "corpus": {"path": corpus["_path"], "sha256": corpus["_sha256"], "label": corpus.get("label")},
        "templates": [
            {k: t.get(k) for k in ("id", "family", "script", "split", "viewport")} for t in templates
        ],
        "tools": tools.describe(),
        "provenance": provenance(),
        "started": time.strftime("%Y-%m-%dT%H:%M:%S%z", time.localtime(t_start)),
        "seconds": round(time.time() - t_start, 1),
        "originals": originals,
        "log": log,
    }
    write_json(out / "run.json", run_doc)
    write_json(out / "plants.json", {"format": P.PLANTS_FORMAT, "seed": seed, "plants": plants})
    write_json(out / "natural.json", {"format": "tastir-v0.natural/0.1", "alarms": natural, "passes": passes})
    write_json(out / "summary.json", {"format": "tastir-v0.summary/0.1", "label": label, **summary})
    return {"run": run_doc, "summary": summary}


def _rel(p: str | None, base: Path) -> str | None:
    return None if p is None else str(Path(p).resolve().relative_to(base.resolve()))


def _allocate(contexts: dict[str, P.Context], seed: str, target: int):
    """Spread `target` plants per (rule type, script) over the templates round-robin (templates in
    seeded order, each gets one more slot per round while it has sites left): no template carries
    the estimate alone. Returns {(rule type, script): [(template, n_slots, ordered sites)]}."""
    out = {}
    for rule_type in RULE_TYPES:
        cand = {tid: P.ordered_sites(ctx, rule_type, seed) for tid, ctx in contexts.items()}
        for script in SCRIPTS:
            pool = {tid: [s for s in c if s["script"] == script] for tid, c in cand.items()}
            order = seeded_order([tid for tid, c in pool.items() if c], f"{seed}:alloc:{rule_type}:{script}")
            n = Counter()
            total = 0
            while total < target and any(n[t] < len(pool[t]) for t in order):
                for tid in order:
                    if total >= target:
                        break
                    if n[tid] < len(pool[tid]):
                        n[tid] += 1
                        total += 1
            out[(rule_type, script)] = [(tid, n[tid], pool[tid]) for tid in order if n[tid]]
    return out


def _fill_slot(ctx, rule_type, script, k, level, candidates, out, tools, seed, max_attempts, rate):
    attempts = []
    for i, site in enumerate(candidates[:max_attempts]):
        pid = f"{ctx.template}-{rule_type}-{script[:2]}-{k:03d}-{i}"
        pl = P.build(ctx, site, level, seed, pid)
        if pl is None:
            attempts.append({"id": pid, "template": ctx.template, "rule_type": rule_type, "script": script,
                             "slot": k, "level": level, "site_id": site["id"], "state": "ineligible"})
            continue
        pl["slot"] = k
        pl["manipulation_check"] = P.manipulation_check(seed, pid, rate)
        d = out / "mutants" / ctx.template
        d.mkdir(parents=True, exist_ok=True)
        html_path = d / f"{pid}.html"
        html_path.write_text(
            P.mutant_html(ctx.html.read_text(encoding="utf-8"), ctx.html, pl["css"], pid), encoding="utf-8"
        )
        pl["mutant_html"] = _rel(str(html_path), out)
        pl["mutant_sha256"] = sha256_file(html_path)
        m = pipeline.measure(html_path, d, pid, tools, viewport=root_viewport(ctx.scene),
                             screenshot=pl["manipulation_check"])
        pl["measure_seconds"] = round(m.seconds, 3)
        shutil.rmtree(d / f"{pid}.fonts", ignore_errors=True)
        if not m.ok:
            pl.update({"state": "measure-failed", "error": m.error})
            attempts.append(pl)
            break  # a measurement failure is a result for this slot, not a reason to resample
        c = pipeline.check(m.scene, _contract_path(ctx), d / f"{pid}.findings.json", tools)
        mut_scene = read_json(m.scene)
        pl["scene"] = _rel(m.scene, out)
        pl["screenshot"] = _rel(m.screenshot, out)
        Path(m.fragment).unlink(missing_ok=True)
        pl["verification"] = P.verify(pl, ctx.idx, SceneIndex(mut_scene))
        if not c.ok:
            pl.update({"state": "check-failed", "error": c.error})
            attempts.append(pl)
            break
        pl["findings"] = _rel(c.findings, out)
        if not pl["verification"]["valid"]:
            pl["state"] = "invalid"
            attempts.append(pl)
            continue
        pl["state"] = "valid"
        pl["detection"] = P.detection(pl, read_json(c.findings))
        attempts.append(pl)
        break
    return {"attempts": attempts}


def root_viewport(scene: dict) -> tuple[int, int]:
    """The viewport the original was measured at (its root frame's extent): mutants are measured at
    the same one."""
    root = next(f for f in scene["frames"] if f["id"] == scene["root_frame"])
    e = root["extent"]
    return (int(round(e["x1"] - e["x0"])), int(round(e["y1"] - e["y0"])))


def _contract_path(ctx: P.Context) -> str:
    return ctx.contract_path


# ---------------------------------------------------------------------------------------------
# Tables


def _natural(contexts: dict[str, P.Context], t_by_id: dict) -> tuple[list, list]:
    alarms, passes = [], []
    for tid, ctx in contexts.items():
        for i, f in enumerate(ctx.findings.get("findings", [])):
            st = status(f)
            if st not in ("violation", "pass"):
                continue
            rec = {
                "uid": h("natural", tid, f["rule"], *f["elements"], i)[:16],
                "template": tid,
                "family": t_by_id[tid].get("family"),
                "template_script": t_by_id[tid].get("script"),
                "script": ctx.idx.script(f["elements"][0]),
                "rule": f["rule"],
                "rule_type": f["rule_type"],
                "elements": f["elements"],
                "geometry": f.get("geometry"),
                "axis": f.get("axis"),
                "edge": f.get("edge"),
                "measured": f["outcome"].get("measured", {}).get("value"),
                "delta": (f["outcome"].get("delta") or {}).get("value"),
                "tolerance": (f["outcome"].get("tolerance") or {}).get("value"),
            }
            (alarms if st == "violation" else passes).append(rec)
    return alarms, passes


def _original_table(originals: dict) -> dict:
    ok = [r for r in originals.values() if r.get("ok") and r.get("check_ok")]
    secs = sorted(r["measure_seconds"] for r in originals.values())
    return {
        "templates": len(originals),
        "measured_and_checked": len(ok),
        "failed": {k: (r.get("error") or r.get("check_error")) for k, r in originals.items()
                   if not (r.get("ok") and r.get("check_ok"))},
        "measure_seconds_median": secs[len(secs) // 2] if secs else None,
    }


def _alarm_counts(natural: list) -> dict:
    """Natural alarms per rule type and script, with the precision sample-size check of §9.3: the
    effective count must reach n_min (35: the Wilson lower bound of n/n reaches 0.90) for the gate
    to be attainable. Counts only: no label is involved."""
    n_min = stats.min_n_zero_errors(0.90)
    out = {"n_min": n_min, "rules": {}}
    for rt in RULE_TYPES:
        row = {}
        for sc in SCRIPTS + ("all",):
            sel = [a for a in natural if a["rule_type"] == rt and (sc == "all" or a["script"] == sc)]
            by_t = Counter(a["template"] for a in sel)
            row[sc] = {"alarms": len(sel), "templates": len(by_t),
                       "max_per_template": max(by_t.values()) if by_t else 0,
                       "attainable_without_errors": len(sel) >= n_min}
        out["rules"][rt] = row
    return out


def _abstention(contexts: dict[str, P.Context]) -> dict:
    out = {}
    for rt in RULE_TYPES:
        row = {}
        for sc in SCRIPTS + ("all",):
            c = Counter()
            reasons = Counter()
            for ctx in contexts.values():
                for f in ctx.findings.get("findings", []):
                    if f["rule_type"] != rt:
                        continue
                    if sc != "all" and ctx.idx.script(f["elements"][0]) != sc:
                        continue
                    st = status(f)
                    c[st] += 1
                    if st == "abstain":
                        r = f["outcome"].get("reason")
                        reasons[r] += 1
                        c["abstain-measurement" if r in MEASUREMENT_ABSTAIN else "abstain-contract"] += 1
            total = c["violation"] + c["pass"] + c["abstain"]
            judged_or_measurement = c["violation"] + c["pass"] + c["abstain-measurement"]
            row[sc] = {
                "findings": total,
                "violation": c["violation"],
                "pass": c["pass"],
                "abstain": c["abstain"],
                "abstain_rate": (c["abstain"] / total) if total else None,
                "measurement_abstain_rate": (c["abstain-measurement"] / judged_or_measurement)
                if judged_or_measurement else None,
                "reasons": dict(sorted(reasons.items())),
            }
        out[rt] = row
    return out


def _plant_tables(plants: list, target: int) -> dict:
    valid = [p for p in plants if p.get("state") in COUNTED]
    states = Counter(p.get("state") for p in plants)
    out = {"attempts": len(plants), "states": dict(states), "rules": {}}
    for rt in RULE_TYPES:
        row = {}
        for sc in SCRIPTS + ("all",):
            sel = [p for p in valid if p["rule_type"] == rt and (sc == "all" or p["script"] == sc)]
            failed = [p for p in sel if p.get("state") in ("measure-failed", "check-failed")]
            row[sc] = {
                "valid": len(sel) - len(failed),
                "target": target if sc != "all" else 2 * target,
                "measurement_failures": len(failed),
                "primary": recall_table([p for p in sel if p["level"] in ("L2", "L3", "single")]),
                "boundary_L1": recall_table([p for p in sel if p["level"] == "L1"]),
                "outcomes": dict(Counter(outcome(p) for p in sel)),
                "abstain_reasons": dict(Counter(p["detection"]["reason"] for p in sel
                                                if outcome(p) == "abstain")),
            }
        out["rules"][rt] = row
    return out


# The plants recall counts (PREREGISTRATION §5.5): valid ones, and those whose mutant could not be
# measured or checked (a failure is not detected; it is not replaced). Invalid plants are replaced.
COUNTED = ("valid", "measure-failed", "check-failed")


def outcome(p: dict) -> str:
    if p.get("state") in ("measure-failed", "check-failed"):
        return p["state"]
    return p["detection"]["outcome"]


def recall_table(plants: list) -> dict:
    """Recall of the counted plants: detected / all (a miss, an abstention, an absent finding and a
    failed measurement all count as not detected), with plain and design-effect-adjusted Wilson
    intervals (clusters: templates)."""
    groups = defaultdict(list)
    for p in plants:
        groups[p["template"]].append(1 if outcome(p) == "detected" else 0)
    return stats.clustered_proportion(list(groups.values()))


def _coverage(contexts: dict[str, P.Context]) -> dict:
    """How much of each page's evident structure the contract covers (descriptive, §7.6): text
    elements under a size and a font rule; elements whose inline-start edge is shared with at least
    two others under an align-edge rule; elements centred in their parent on the inline axis under a
    center rule."""
    rows = defaultdict(lambda: Counter())
    for ctx in contexts.values():
        covered = defaultdict(set)
        for f in ctx.findings.get("findings", []):
            covered[f["rule_type"]].add(f["elements"][0])
        texts = [e["id"] for e in ctx.scene["elements"] if (e.get("text") or {}).get("runs")]
        for el in texts:
            sc = ctx.idx.script(el)
            for rt in ("size-in-tokens", "font-identity", "no-overflow"):
                rows[(rt, sc)]["sites"] += 1
                rows[(rt, sc)]["covered"] += el in covered[rt]
        edges = defaultdict(list)
        for e in ctx.scene["elements"]:
            r = ctx.idx.layout(e["id"])
            if r is None:
                continue
            x = r["x1"] if (e.get("direction") or ctx.idx.root_dir) == "rtl" else r["x0"]
            edges[(e.get("direction") or ctx.idx.root_dir, round(x * 2) / 2)].append(e["id"])
        for (_d, _x), els in edges.items():
            if len(els) >= 3:
                for el in els:
                    sc = ctx.idx.script(el)
                    rows[("align-edge", sc)]["sites"] += 1
                    rows[("align-edge", sc)]["covered"] += el in covered["align-edge"]
        for e in ctx.scene["elements"]:
            p = e.get("parent")
            r, pr = ctx.idx.layout(e["id"]), ctx.idx.layout(p) if p else None
            if r is None or pr is None:
                continue
            if (pr["x1"] - pr["x0"]) - (r["x1"] - r["x0"]) < 8:
                continue
            if abs((r["x0"] + r["x1"]) / 2 - (pr["x0"] + pr["x1"]) / 2) <= 0.5:
                sc = ctx.idx.script(e["id"])
                rows[("center", sc)]["sites"] += 1
                rows[("center", sc)]["covered"] += e["id"] in covered["center"]
    out = {}
    for (rt, sc), c in sorted(rows.items()):
        out.setdefault(rt, {})[sc] = {
            "sites": c["sites"],
            "covered": c["covered"],
            "share": (c["covered"] / c["sites"]) if c["sites"] else None,
        }
    out["spacing"] = "not computed: no contract-free definition of a regular gap was pre-registered"
    return out


def ceil_div(a: int, b: int) -> int:
    return math.ceil(a / b) if b else 0
