"""R1 simulation: QUEST+ convergence and the power of the decision rule. SIMULATION, NOT DATA.

    research/.venv/bin/python -m r1.simulate --reps 100 --out simulation/results   (from research/r1/)

Synthetic observers answer the experiment's trials through the same QUEST+ the app runs (the batched
form of `r1.questplus`, tested to choose the same stimuli as the reference), and the analysis of
`r1.analysis` decides on their PSEs exactly as it will on people's. Every output carries
`"simulation": true`; nothing here is, or may be presented as, a result about readers.

Observer model (PREREGISTRATION.md §8): the PSE of participant p in cell c, as the ink-centre offset e,
    PSE(p, c) = sum_t w_t * e_t(c) + d_p * (b_ink(c) - mean_font b_ink) + bias_p + nu_pc
with the scenario's weights w over the targets (ink, band, box, mass), a per-participant slope
deviation d_p ~ N(0, tau_slope), a per-participant offset bias_p ~ N(mean_bias, tau_bias) shared with
the bar control (whose PSE is bias_p + bar_bias + N(0, tau_bar)), and a per-cell idiosyncrasy
nu ~ N(0, tau_cell). Each participant has a spread sigma_p ~ log-uniform(sigma range), scaled per
cell by U(0.8, 1.25), and a lapse rate ~ U(0, 0.04). An inattentive participant answers at random.
"""
from __future__ import annotations

import argparse
import json
import math
import sys
import time
from dataclasses import dataclass, field, asdict
from pathlib import Path

import numpy as np
from scipy.special import ndtr

from . import analysis as A
from . import protocol as P
from . import questplus as qp

RECORD = (12, 16, 20, 24)
NS = (12, 16, 20, 24, 28, 32)


@dataclass
class Scenario:
    name: str
    weights: dict
    note: str
    mean_bias: float = 0.0
    tau_bias: float = 0.5
    tau_slope: float = 0.15
    tau_cell: float = 0.3
    tau_bar: float = 0.3
    bar_bias: float = 0.0
    sigma_range: tuple = (0.5, 2.0)
    inattentive: float = 0.0
    hetero: list = field(default_factory=list)   # alternative weight sets drawn per participant
    expected: str = ""


SCENARIOS = [
    Scenario("ink", {"ink": 1}, "readers centre each label's ink", expected="ink-default"),
    Scenario("band", {"band": 1}, "readers centre the font's teeth band", expected="band-default"),
    Scenario("box", {"box": 1}, "readers centre the content box, as the browser does", expected="box-best"),
    Scenario("mass", {"mass": 1}, "readers centre the area centroid (exploratory truth)", expected="no default"),
    Scenario("ink-band-half", {"ink": .5, "band": .5}, "halfway between ink and band", expected="no default"),
    Scenario("ink-box-half", {"ink": .5, "box": .5}, "halfway between ink and box", expected="no default"),
    Scenario("hetero-ink-band", {"ink": 1}, "half the readers ink, half band",
             hetero=[{"ink": 1}, {"band": 1}], expected="no default"),
    Scenario("ink-noisy", {"ink": 1}, "ink, wide spreads, large biases, 10% inattentive",
             tau_bias=1.0, sigma_range=(1.0, 3.0), inattentive=0.10, expected="ink-default"),
    Scenario("ink-shared-bias", {"ink": 1}, "ink, every shape seen 1 px high (text and bar)",
             mean_bias=-1.0, expected="ink-default"),
    Scenario("ink-bar-bias", {"ink": 1}, "ink, the bar alone seen 1 px high",
             bar_bias=-1.0, expected="ink-default"),
    Scenario("band-shared-bias", {"band": 1}, "band, every shape seen 1 px low (toward box)",
             mean_bias=1.0, expected="band-default or no default"),
]


def observers(sc: Scenario, cells: A.Cells, n: int, rng: np.random.Generator) -> dict:
    """True PSEs (e) of n synthetic participants for every cell, in the order of cells.ids."""
    nc = len(cells.ids)
    ar = [cells.ids.index(cid) for cid in cells.arabic_ids]
    bar = cells.ids.index(cells.bar_id)
    centred = np.zeros(len(cells.arabic))
    for f in cells.fonts:
        m = cells.font == f
        centred[m] = cells.b_ink[m] - cells.b_ink[m].mean()
    pse = np.zeros((n, nc))
    for p in range(n):
        w = sc.weights if not sc.hetero else sc.hetero[rng.integers(len(sc.hetero))]
        base = sum(wt * cells.pred[t] for t, wt in w.items())
        bias = rng.normal(sc.mean_bias, sc.tau_bias)
        pse[p, ar] = base + rng.normal(0, sc.tau_slope) * centred + bias + rng.normal(0, sc.tau_cell, len(ar))
        pse[p, bar] = bias + sc.bar_bias + rng.normal(0, sc.tau_bar)
    lo, hi = np.log(sc.sigma_range[0]), np.log(sc.sigma_range[1])
    sigma = np.exp(rng.uniform(lo, hi, n))[:, None] * rng.uniform(0.8, 1.25, (n, nc))
    lam = np.repeat(rng.uniform(0, 0.04, n)[:, None], nc, axis=1)
    attentive = rng.random(n) >= sc.inattentive
    return {"pse": pse, "sigma": sigma, "lam": lam, "attentive": attentive}


def p_down(e, pse, sigma, lam):
    return lam / 2 + (1 - lam) * ndtr((e - pse) / sigma)


def run_replication(sc: Scenario, cells: A.Cells, n: int, trials: int, rng: np.random.Generator) -> dict:
    obs = observers(sc, cells, n, rng)
    nc = len(cells.ids)
    anchor = np.array([cells.anchor[c] for c in cells.ids])
    mu_true = (obs["pse"] - anchor[None, :]).ravel()
    sig, lam = obs["sigma"].ravel(), obs["lam"].ravel()
    att = np.repeat(obs["attentive"], nc)
    batch = qp.Batch(n * nc)
    rec = {}
    for t in range(1, trials + 1):
        idx = batch.next_indices()
        u = qp.STIMULI[idx]
        pd = np.where(att, p_down(u, mu_true, sig, lam), 0.5)
        batch.update(idx, rng.random(n * nc) < pd)
        if t in RECORD:
            est = batch.estimates()
            rec[t] = {"mu": est["mu_mean"].reshape(n, nc).copy(), "sd": est["mu_sd"].reshape(n, nc).copy()}
    # attention trials: one per cell, signs balanced, at +-catch_e (absolute e)
    catch_e = np.array([c["catch_e"] for c in cells.all])
    signs = np.array([1 if i % 2 == 0 else -1 for i in range(nc)])
    acc = np.zeros(n)
    for p in range(n):
        s = rng.permutation(signs)
        e = s * catch_e
        pdn = p_down(e, obs["pse"][p], obs["sigma"][p], obs["lam"][p]) if obs["attentive"][p] else np.full(nc, 0.5)
        down = rng.random(nc) < pdn
        acc[p] = np.mean(down == (s > 0))
    return {"obs": obs, "rec": rec, "catch_acc": acc, "anchor": anchor}


def decisions_for(rep: dict, cells: A.Cells, trials: int, ns=NS) -> dict:
    """Apply exclusions and the decision rule to the first N included participants."""
    mu, anchor = rep["rec"][trials]["mu"], rep["anchor"]
    ar = [cells.ids.index(cid) for cid in cells.arabic_ids]
    bar = cells.ids.index(cells.bar_id)
    measures = []
    for p in range(mu.shape[0]):
        boundary = np.abs(mu[p]) > qp.MUS[-1] - P.BOUNDARY_MARGIN
        if rep["catch_acc"][p] < P.CATCH_MIN_ACCURACY or boundary.mean() > P.MAX_FLAGGED_CELL_FRACTION:
            continue
        pse = anchor + mu[p]
        measures.append(A.participant_measures(pse[ar], pse[bar], cells, ~boundary[ar]))
    out = {}
    for n in ns:
        if len(measures) >= n:
            d = A.decide(measures[:n])
            out[n] = {"outcome": d["outcome"], "slope": d["slope"]["mean"]}
        else:
            out[n] = {"outcome": "too-few-included", "slope": float("nan")}
    out["excluded"] = mu.shape[0] - len(measures)
    return out


def convergence(rep: dict) -> dict:
    """QUEST+ error of every staircase against its true mu (relative to the anchor)."""
    true = rep["obs"]["pse"] - rep["anchor"][None, :]
    att = rep["obs"]["attentive"][:, None]
    out = {}
    for t, r in rep["rec"].items():
        err = (r["mu"] - true)[np.broadcast_to(att, true.shape)]
        sd = r["sd"][np.broadcast_to(att, true.shape)]
        out[t] = {"err": err, "sd": sd, "sigma": rep["obs"]["sigma"][np.broadcast_to(att, true.shape)]}
    return out


def synthetic_session(sc: Scenario, cells: A.Cells, rng: np.random.Generator, code: str,
                      trials_per_cell: int = P.TRIALS_PER_CELL) -> dict:
    """One whole session in the app's export format (lutea.r1.session/0.1), answered by one synthetic
    observer through the reference QUEST+, marked `"simulation": true`. For testing the analysis
    end to end; never a stand-in for a participant."""
    obs = observers(sc, cells, 1, rng)
    attentive = bool(obs["attentive"][0])
    qps = {cid: qp.QuestPlus() for cid in cells.ids}
    items = [(cid, "quest") for cid in cells.ids for _ in range(trials_per_cell)] + [(cid, "catch") for cid in cells.ids]
    order = rng.permutation(len(items))
    catch_signs = iter(rng.permutation([1 if i % 2 == 0 else -1 for i in range(len(cells.ids))]))
    catch_e = {c["id"]: c["catch_e"] for c in cells.all}
    trials = []
    for i, k in enumerate(order):
        cid, kind = items[k]
        ci = cells.ids.index(cid)
        if kind == "quest":
            j = qps[cid].next_index()
            u = float(qp.STIMULI[j])
            e, sign = cells.anchor[cid] + u, None
        else:
            j = u = None
            sign = int(next(catch_signs))
            e = sign * catch_e[cid]
        pd = p_down(e, obs["pse"][0, ci], obs["sigma"][0, ci], obs["lam"][0, ci]) if attentive else 0.5
        resp = "down" if rng.random() < pd else "up"
        if kind == "quest":
            qps[cid].update(j, resp)
        trials.append({"i": i, "block": i * P.BLOCKS // len(items), "cell": cid, "kind": kind, "j": j, "u": u,
                       "e": e, "sign": sign, "response": resp, "rt_ms": int(rng.normal(900, 200)) if attentive else 250,
                       "pos": [0, 0], "dpr": 2})
    est = {}
    for cid in cells.ids:
        e = qps[cid].estimate()
        est[cid] = {"anchor": cells.anchor[cid], "trials": qps[cid].trials, "mu_mean": e["mu_mean"], "mu_sd": e["mu_sd"],
                    "sigma_mean": e["sigma_mean"], "lambda_mean": e["lambda_mean"], "pse_e": cells.anchor[cid] + e["mu_mean"]}
    return {
        "format": A.SESSION_FORMAT, "simulation": True,
        "app": {"version": "r1-simulate", "protocol": P.PROTOCOL_VERSION, "data_format": "lutea.r1.app-data/0.1",
                "stimuli_sha256": cells.sha256, "consent_version": "r1-consent/0.1"},
        "collection": {"approved": False, "preregistration": None},
        "participant": {"code": code, "age_band": "no-answer", "arabic": "first", "design": "none",
                        "vision": "normal", "distance": "40-60"},
        "consent": {"adult": True, "participate": True, "publish": False},
        "device": {"dpr": 2, "screen": [0, 0], "viewport": [0, 0], "browser": "simulation", "os": "simulation",
                   "fullscreen": False, "dpr_changes": []},
        "session": {"seed": 0, "date": "1970-01-01", "completed": True, "resumed": 0, "duration_s": 0,
                    "blocks": P.BLOCKS, "trials_planned": len(items), "overrides": {"scenario": sc.name}},
        "practice": [], "trials": trials, "estimates": est,
        "_truth": {"pse_e": dict(zip(cells.ids, obs["pse"][0].tolist())), "attentive": attentive},
    }


def main(argv=None) -> int:
    ap = argparse.ArgumentParser(description="R1 simulation (SIMULATION, NOT DATA)")
    ap.add_argument("--reps", type=int, default=100)
    ap.add_argument("--participants", type=int, default=36, help="generated per replication (exclusions eat some)")
    ap.add_argument("--seed", type=int, default=20261210)
    ap.add_argument("--scenarios", nargs="*", default=None)
    ap.add_argument("--out", type=Path, default=Path("simulation/results"))
    args = ap.parse_args(argv)
    cells = A.Cells()
    chosen = [s for s in SCENARIOS if args.scenarios is None or s.name in args.scenarios]
    args.out.mkdir(parents=True, exist_ok=True)
    results = {"format": "lutea.r1.simulation/0.1", "simulation": True,
               "label": "SIMULATION — synthetic observers, not human data",
               "seed": args.seed, "reps": args.reps, "participants_generated": args.participants,
               "trials": list(RECORD), "ns": list(NS), "stimuli_sha256": cells.sha256,
               "protocol": P.PROTOCOL_VERSION, "scenarios": {}}
    conv_acc = {t: {"err": [], "sd": [], "sigma": []} for t in RECORD}
    t0 = time.time()
    for k, sc in enumerate(chosen):
        rng = np.random.default_rng([args.seed, k])
        tally = {t: {n: {} for n in NS} for t in RECORD}
        slopes = {t: {n: [] for n in NS} for t in RECORD}
        excluded = []
        for r in range(args.reps):
            rep = run_replication(sc, cells, args.participants, max(RECORD), rng)
            if k == 0 or sc.name == "ink-noisy":
                c = convergence(rep)
                for t in RECORD:
                    for key in ("err", "sd", "sigma"):
                        conv_acc[t][key].append(c[t][key])
            for t in RECORD:
                d = decisions_for(rep, cells, t)
                for n in NS:
                    o = d[n]["outcome"]
                    tally[t][n][o] = tally[t][n].get(o, 0) + 1
                    slopes[t][n].append(d[n]["slope"])
            excluded.append(d["excluded"])
        results["scenarios"][sc.name] = {
            "definition": asdict(sc),
            "outcomes": {str(t): {str(n): {o: c / args.reps for o, c in sorted(tally[t][n].items())} for n in NS} for t in RECORD},
            "slope_mean": {str(t): {str(n): float(np.nanmean(slopes[t][n])) for n in NS} for t in RECORD},
            "excluded_mean": float(np.mean(excluded)),
        }
        print(f"[{time.time() - t0:7.1f}s] {sc.name}: N=20,t=20 -> {results['scenarios'][sc.name]['outcomes']['20']['20']}", flush=True)
    conv = {}
    for t in RECORD:
        err = np.concatenate(conv_acc[t]["err"]) if conv_acc[t]["err"] else np.array([])
        if not len(err):
            continue
        sd = np.concatenate(conv_acc[t]["sd"])
        sig = np.concatenate(conv_acc[t]["sigma"])
        row = {"staircases": int(len(err)), "bias": float(err.mean()), "rmse": float(np.sqrt(np.mean(err ** 2))),
               "coverage95": float(np.mean(np.abs(err) <= 1.96 * sd)), "by_sigma": {}}
        for lo, hi in ((0.4, 0.8), (0.8, 1.6), (1.6, 3.2), (3.2, 4.0)):
            m = (sig >= lo) & (sig < hi)
            if m.any():
                row["by_sigma"][f"{lo}-{hi}"] = {"n": int(m.sum()), "rmse": float(np.sqrt(np.mean(err[m] ** 2))),
                                                 "coverage95": float(np.mean(np.abs(err[m]) <= 1.96 * sd[m]))}
        conv[str(t)] = row
    results["questplus_convergence"] = conv
    results["seconds"] = round(time.time() - t0, 1)
    (args.out / "simulation.json").write_text(json.dumps(results, ensure_ascii=False, indent=1) + "\n", encoding="utf-8")
    print(f"wrote {args.out / 'simulation.json'} in {results['seconds']} s")
    return 0


if __name__ == "__main__":
    sys.exit(main())
