"""Golden vectors for the JavaScript port of QUEST+ (`app/questplus.js`).

    research/.venv/bin/python -I -m r1.golden            (from research/r1/) writes golden/questplus-vectors.json
    research/.venv/bin/python -I -m r1.golden --check    fails if a fresh run differs

The responses are generated here by seeded synthetic observers and stored; the port replays the
stored responses (no random numbers cross languages) and must choose the same stimulus index at
every trial and reach the same estimates to 1e-9. These observers are test fixtures, not data.
"""
from __future__ import annotations

import argparse
import json
import sys
from pathlib import Path

import numpy as np

from . import questplus as qp
from .normal import cdf

OUT = Path(__file__).resolve().parents[1] / "golden" / "questplus-vectors.json"

# (name, mu, sigma, lambda, trials, seed) or a fixed response pattern
OBSERVERS = [
    ("typical", 1.3, 0.9, 0.02, 30, 1),
    ("far-negative-broad", -5.2, 2.5, 0.05, 30, 2),
    ("sharp-at-zero", 0.0, 0.3, 0.0, 30, 3),
    ("positive-moderate", 3.7, 1.4, 0.03, 24, 4),
]
PATTERNS = [
    ("always-down", ["down"] * 20),
    ("alternating", ["up", "down"] * 10),
]


def r(v: float) -> float:
    return float(f"{v:.15g}")


def run(responses_or_observer) -> list[dict]:
    q = qp.QuestPlus()
    steps = []
    if isinstance(responses_or_observer, list):
        responses = iter(responses_or_observer)
        draw = lambda j: next(responses)
        n = len(responses_or_observer)
    else:
        mu, sigma, lam, n, seed = responses_or_observer
        rng = np.random.default_rng(seed)
        draw = lambda j: "down" if rng.random() < qp.p_down(qp.STIMULI[j], mu, sigma, lam) else "up"
    for _ in range(n):
        j = q.next_index()
        resp = draw(j)
        q.update(j, resp)
        e = q.estimate()
        steps.append({"index": j, "u": float(qp.STIMULI[j]), "response": resp,
                      "mu_mean": r(e["mu_mean"]), "mu_sd": r(e["mu_sd"]),
                      "sigma_mean": r(e["sigma_mean"]), "lambda_mean": r(e["lambda_mean"])})
    return steps


def build() -> dict:
    q = qp.QuestPlus()
    eh0 = q.expected_entropy()
    cdf_points = [-40, -37.5, -8, -7.1, -7.0, -3.3, -1, -0.5, -1e-9, 0, 1e-9, 0.25, 1, 2.5, 7.0, 7.1, 12, 38]
    probes = [(0, 0), (32, 3000), (64, qp.N_THETA - 1), (10, 1234), (50, 5678)]
    return {
        "format": "tastir.r1.questplus-golden/0.1",
        "generator": "research/r1/r1/golden.py",
        "note": "Synthetic observers: test fixtures for the port, not data.",
        "grid": {"stimuli": [float(x) for x in qp.STIMULI], "mus": [float(x) for x in qp.MUS],
                 "sigmas": [float(x) for x in qp.SIGMAS], "lambdas": [float(x) for x in qp.LAMBDAS],
                 "theta_order": "theta = (i_mu * 13 + k_sigma) * 3 + l_lambda", "tie": qp.TIE},
        "cdf": [[x, r(cdf(x))] for x in cdf_points],
        "likelihood_down": [[j, t, r(qp.L_DOWN[j, t])] for j, t in probes],
        "initial_expected_entropy": [r(v) for v in eh0],
        "initial_index": int(np.flatnonzero(eh0 <= eh0.min() + qp.TIE)[0]),
        "sequences": (
            [{"name": n, "observer": {"mu": m, "sigma": s, "lambda": l, "seed": seed}, "steps": run((m, s, l, t, seed))}
             for n, m, s, l, t, seed in OBSERVERS]
            + [{"name": n, "observer": None, "steps": run(p)} for n, p in PATTERNS]),
    }


def text() -> str:
    return json.dumps(build(), ensure_ascii=False, indent=1) + "\n"


def main(argv=None) -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--check", action="store_true")
    args = ap.parse_args(argv)
    t = text()
    if args.check:
        if OUT.read_text(encoding="utf-8") != t:
            print(f"STALE {OUT}")
            return 1
        print("golden vectors: up to date")
        return 0
    OUT.parent.mkdir(parents=True, exist_ok=True)
    OUT.write_text(t, encoding="utf-8")
    print(f"wrote {OUT}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
