"""The pre-registered analysis of R1 (PREREGISTRATION.md §5–§7).

    research/.venv/bin/python -m r1.analysis data/raw/*.json --out results/   (from research/r1/)

Input: exported sessions (`tastir.r1.session/0.1`). The analysis
  1. checks every file (format, stimuli fingerprint, consent, eligibility) and refuses to mix
     simulated sessions with human ones;
  2. recomputes every cell's QUEST+ posterior from the raw trials with the reference
     (`r1.questplus`), and compares it with what the app computed (a mismatch is reported loudly);
  3. applies the exclusion rules (§7);
  4. per participant: the PSE of each cell (`e`, CSS px, ink centre below the button centre), the
     prediction error (RMSE over the 24 Arabic cells) of every named target, the same after
     subtracting the participant's bar PSE (bias-corrected), and the slope of the PSE on the ink
     target within fonts;
  5. across participants: means with Student-t intervals, and the decision rule (§6).

The same functions take simulated matrices (r1.simulate), so the rule that decides is the rule that
was tested. Nothing here invents a response.
"""
from __future__ import annotations

import argparse
import json
import math
import sys
from pathlib import Path

import numpy as np
from scipy import stats

from . import appdata
from . import protocol as P
from . import questplus as qp

TARGETS = ("ink", "band", "box")          # the contract targets the decision is about
EXPLORATORY = ("mass",)                   # reported, never decisive
SESSION_FORMAT = "tastir.r1.session/0.1"


# ----------------------------------------------------------------------------- cells

class Cells:
    """The experiment cells as the app draws them (anchors, predictions), from stimuli.json."""

    def __init__(self, data: dict | None = None):
        data = data or appdata.build()
        self.data = data
        self.sha256 = data["stimuli_sha256"]
        self.all = data["cells"]
        self.ids = [c["id"] for c in self.all]
        self.arabic = [c for c in self.all if c["kind"] == "label"]
        self.arabic_ids = [c["id"] for c in self.arabic]
        self.bar_id = next(c["id"] for c in self.all if c["kind"] == "bar")
        self.anchor = {c["id"]: c["anchor"] for c in self.all}
        self.font = np.array([c["font"] for c in self.arabic])
        self.fonts = sorted(set(self.font))
        self.b_ink = np.array([c["b_ink"] for c in self.arabic])
        self.pred = {t: np.array([c["predictions_e"][t] for c in self.arabic]) for t in TARGETS + EXPLORATORY}


# ----------------------------------------------------------------------------- per participant

def participant_measures(pse: np.ndarray, bar_pse: float, cells: Cells, valid: np.ndarray | None = None) -> dict:
    """Measures of one participant from the PSE (e, CSS px) of the Arabic cells and of the bar.

    `valid` masks cells flagged at the boundary of the QUEST+ range (excluded from every measure)."""
    valid = np.ones(len(pse), bool) if valid is None else valid
    y, font, b_ink = pse[valid], cells.font[valid], cells.b_ink[valid]
    out = {"cells": int(valid.sum()), "bar_pse": float(bar_pse)}
    for corrected in (False, True):
        yy = y - bar_pse if corrected else y
        key = "rmse_corrected" if corrected else "rmse"
        out[key] = {t: float(np.sqrt(np.mean((yy - cells.pred[t][valid]) ** 2))) for t in TARGETS + EXPLORATORY}
        out[key + "_by_font"] = {
            f: {t: float(np.sqrt(np.mean((yy[font == f] - cells.pred[t][valid][font == f]) ** 2)))
                for t in TARGETS + EXPLORATORY}
            for f in cells.fonts if np.any(font == f)}
    # slope of the PSE baseline position (b = e + b_ink) on the ink target b_ink, fonts as fixed effects:
    # 1 if the perceived centre follows every label's ink, 0 if it stays at one place per font.
    b = y + b_ink
    num = den = 0.0
    for f in cells.fonts:
        m = font == f
        if m.sum() >= 2:
            dx = b_ink[m] - b_ink[m].mean()
            num += float(dx @ (b[m] - b[m].mean()))
            den += float(dx @ dx)
    out["slope"] = num / den if den > 0 else float("nan")
    out["ink_offset"] = float(np.mean(y))     # mean PSE relative to the ink target (optical bias)
    return out


# ----------------------------------------------------------------------------- group

def t_interval(x: np.ndarray, level: float) -> tuple[float, float, float]:
    x = np.asarray(x, float)
    n = len(x)
    m = float(x.mean())
    if n < 2:
        return m, float("nan"), float("nan")
    se = float(x.std(ddof=1) / math.sqrt(n))
    h = float(stats.t.ppf(0.5 + level / 2, n - 1)) * se
    return m, m - h, m + h


def summarise(values) -> dict:
    m, lo, hi = t_interval(values, P.CI_LEVEL)
    _, lo90, hi90 = t_interval(values, 0.90)
    return {"mean": m, "ci95": [lo, hi], "ci90": [lo90, hi90], "n": len(values)}


def decide(measures: list[dict], n_min: int = 20) -> dict:
    """The decision rule (PREREGISTRATION.md §6) on the included participants' measures."""
    n = len(measures)
    res = {"n": n, "margin_px": P.MARGIN_PX, "slope_split": P.SLOPE_SPLIT}
    if n == 0:
        return {**res, "outcome": "insufficient", "reason": "no included participant"}
    rm = {t: np.array([m["rmse"][t] for m in measures]) for t in TARGETS + EXPLORATORY}
    rc = {t: np.array([m["rmse_corrected"][t] for m in measures]) for t in TARGETS + EXPLORATORY}
    slope = np.array([m["slope"] for m in measures])
    res["rmse"] = {t: summarise(rm[t]) for t in TARGETS + EXPLORATORY}
    res["rmse_corrected"] = {t: summarise(rc[t]) for t in TARGETS + EXPLORATORY}
    res["slope"] = summarise(slope)
    res["ink_offset"] = summarise(np.array([m["ink_offset"] for m in measures]))
    res["bar_pse"] = summarise(np.array([m["bar_pse"] for m in measures]))
    res["differences"] = {f"{a}-{b}": summarise(rm[a] - rm[b]) for a in TARGETS for b in TARGETS if a != b}
    res["differences_corrected"] = {f"{a}-{b}": summarise(rc[a] - rc[b]) for a in TARGETS for b in TARGETS if a != b}

    best = min(TARGETS, key=lambda t: res["rmse"][t]["mean"])
    rivals = [t for t in TARGETS if t != best]
    res["best"] = best
    sup = {r: res["differences"][f"{r}-{best}"] for r in rivals}
    superior = all(d["ci95"][0] > 0 and d["mean"] >= P.MARGIN_PX for d in sup.values())
    s_lo, s_hi = res["slope"]["ci95"]
    slope_ok = s_lo > P.SLOPE_SPLIT if best == "ink" else s_hi < P.SLOPE_SPLIT
    by_font = {}
    for f in sorted({f for m in measures for f in m["rmse_by_font"]}):
        by_font[f] = {r: float(np.mean([m["rmse_by_font"][f][r] - m["rmse_by_font"][f][best]
                                        for m in measures if f in m["rmse_by_font"]])) for r in rivals}
    fonts_ok = all(v > 0 for d in by_font.values() for v in d.values())
    best_c = min(TARGETS, key=lambda t: res["rmse_corrected"][t]["mean"])
    corrected_ok = best_c == best and all(res["differences_corrected"][f"{r}-{best}"]["ci95"][0] > 0 for r in rivals)
    equivalent = all(abs(d["ci90"][0]) < P.MARGIN_PX and abs(d["ci90"][1]) < P.MARGIN_PX
                     for d in res["differences"].values())
    res["criteria"] = {"superior": superior, "slope": slope_ok, "every_font": fonts_ok,
                       "bias_corrected": corrected_ok, "equivalent": equivalent,
                       "by_font_mean_difference": by_font, "best_corrected": best_c}

    if n < n_min:
        outcome = "insufficient"
    elif superior and slope_ok and fonts_ok and corrected_ok:
        outcome = {"ink": "ink-default", "band": "band-default", "box": "box-best"}[best]
    elif superior and slope_ok:
        outcome = "conditional"
    elif equivalent:
        outcome = "equivalent"
    else:
        outcome = "inconclusive"
    res["outcome"] = outcome
    res["recommendation"] = RECOMMENDATION[outcome]
    best_all = min(TARGETS + EXPLORATORY, key=lambda t: res["rmse"][t]["mean"])
    res["exploratory"] = {"best_including_mass": best_all,
                          "mass_minus_best_contract": summarise(rm["mass"] - rm[best])}
    return res


RECOMMENDATION = {
    "ink-default": "ink becomes the default centring target for Arabic text (contract: target ink, offset 0)",
    "band-default": "the teeth band becomes the default for Arabic (contract: target baseline, offset from arabic_body)",
    "box-best": "readers prefer the box: no Arabic default; ink stays a diagnostic measure (ADR-0005 review condition)",
    "conditional": "a target wins overall but not in every font or not after bias correction: no default; report the condition",
    "equivalent": "the targets are practically equivalent: no default; ink stays an option without recommendation",
    "inconclusive": "no target is clearly best: no default; ink stays an option without recommendation",
    "insufficient": "fewer included participants than pre-registered: no decision",
}


# ----------------------------------------------------------------------------- sessions

class SessionError(ValueError):
    pass


def load_session(path: Path, cells: Cells) -> dict:
    s = json.loads(Path(path).read_text(encoding="utf-8"))
    if s.get("format") != SESSION_FORMAT:
        raise SessionError(f"{path}: format {s.get('format')!r}")
    if s["app"]["stimuli_sha256"] != cells.sha256:
        raise SessionError(f"{path}: made with other stimuli ({s['app']['stimuli_sha256'][:12]}…)")
    s["_path"] = str(path)
    return s


def cell_posteriors(session: dict, cells: Cells) -> dict:
    """Recompute every cell's posterior from the raw trials, and compare with the app's."""
    out = {}
    for cid in cells.ids:
        trials = [(t["j"], t["response"]) for t in session["trials"] if t["cell"] == cid and t["kind"] == "quest"]
        for t in session["trials"]:
            if t["cell"] == cid and t["kind"] == "quest":
                if abs(qp.STIMULI[t["j"]] - t["u"]) > 1e-9 or abs(cells.anchor[cid] + t["u"] - t["e"]) > 1e-6:
                    raise SessionError(f"{session['_path']}: trial {t['i']} stimulus is not anchor + u")
        est = qp.estimate(qp.posterior_from_trials(trials))
        app = session.get("estimates", {}).get(cid)
        mismatch = None if app is None else abs(app["mu_mean"] - est["mu_mean"])
        out[cid] = {"trials": len(trials), "mu_mean": est["mu_mean"], "mu_sd": est["mu_sd"],
                    "sigma_mean": est["sigma_mean"], "lambda_mean": est["lambda_mean"],
                    "pse_e": cells.anchor[cid] + est["mu_mean"],
                    "boundary": bool(abs(est["mu_mean"]) > float(qp.MUS[-1]) - P.BOUNDARY_MARGIN),
                    "app_mismatch": mismatch}
    return out


def exclusions(session: dict, post: dict, cells: Cells) -> list[str]:
    """Participant-level exclusion reasons (§7); empty when included."""
    why = []
    p, c, dev = session["participant"], session["consent"], session["device"]
    if not (c.get("adult") and c.get("participate")):
        why.append("consent")
    if p.get("arabic") not in ("first", "fluent"):
        why.append("not-eligible-arabic")
    if p.get("vision") == "uncorrected":
        why.append("uncorrected-vision")
    planned = session["session"]["trials_planned"]
    trials = session["trials"]
    if len(trials) < P.MIN_COMPLETED_FRACTION * planned:
        why.append("incomplete")
    if not session["simulation"]:
        dpr = dev.get("dpr")
        if not (isinstance(dpr, (int, float)) and dpr == int(dpr) and dpr >= P.MIN_DPR):
            why.append("device-dpr")
        if dev.get("dpr_changes") or any(t.get("dpr") != dpr for t in trials):
            why.append("zoom-changed")
    catch = [t for t in trials if t["kind"] == "catch"]
    if catch:
        acc = np.mean([(t["response"] == "down") == (t["sign"] > 0) for t in catch])
        if acc < P.CATCH_MIN_ACCURACY:
            why.append("attention")
    rts = [t["rt_ms"] for t in trials if t.get("rt_ms") is not None]
    if rts and np.median(rts) < P.MIN_MEDIAN_RT_MS:
        why.append("too-fast")
    if trials:
        downs = np.mean([t["response"] == "down" for t in trials])
        if max(downs, 1 - downs) > P.MAX_SAME_KEY_FRACTION:
            why.append("one-key")
    flagged = np.mean([post[cid]["boundary"] for cid in cells.ids])
    if flagged > P.MAX_FLAGGED_CELL_FRACTION:
        why.append("boundary-cells")
    return why


def analyse_sessions(paths, cells: Cells | None = None) -> dict:
    cells = cells or Cells()
    sessions = [load_session(p, cells) for p in paths]
    kinds = {bool(s["simulation"]) for s in sessions}
    if len(kinds) > 1:
        raise SessionError("simulated and human sessions are mixed: refuse to analyse them together")
    simulation = kinds == {True}
    codes = [s["participant"]["code"] for s in sessions]
    if len(set(codes)) != len(codes):
        raise SessionError("a participant code appears twice")
    participants, measures = [], []
    mismatches = 0
    for s in sessions:
        post = cell_posteriors(s, cells)
        mismatches += sum(1 for v in post.values() if v["app_mismatch"] is not None and v["app_mismatch"] > 1e-6)
        why = exclusions(s, post, cells)
        row = {"code": s["participant"]["code"], "file": Path(s["_path"]).name, "excluded": why,
               "participant": {k: v for k, v in s["participant"].items() if k != "code"},
               "cells": post}
        if not why:
            pse = np.array([post[cid]["pse_e"] for cid in cells.arabic_ids])
            valid = np.array([not post[cid]["boundary"] for cid in cells.arabic_ids])
            m = participant_measures(pse, post[cells.bar_id]["pse_e"], cells, valid)
            row["measures"] = m
            measures.append(m)
        participants.append(row)
    return {
        "format": "tastir.r1.results/0.1",
        "simulation": simulation,
        "label": "SIMULATION — not human data" if simulation else "human data",
        "stimuli_sha256": cells.sha256,
        "protocol": P.PROTOCOL_VERSION,
        "sessions": len(sessions),
        "included": len(measures),
        "app_estimate_mismatches": mismatches,
        "decision": decide(measures),
        "participants": participants,
    }


def summary(res: dict) -> dict:
    """The aggregates alone: no participant code, no per-participant row (RECRUITMENT-ETHICS.md §6)."""
    excluded = {}
    for p in res["participants"]:
        for why in p["excluded"]:
            excluded[why] = excluded.get(why, 0) + 1
    return {k: res[k] for k in ("format", "simulation", "label", "stimuli_sha256", "protocol", "sessions",
                                "included", "app_estimate_mismatches", "decision")} | {"exclusions": excluded}


def main(argv=None) -> int:
    ap = argparse.ArgumentParser(description="R1 pre-registered analysis")
    ap.add_argument("sessions", nargs="+", type=Path)
    ap.add_argument("--out", type=Path, help="folder for results.json (per participant: never tracked) and "
                                             "summary.json (aggregates only)")
    args = ap.parse_args(argv)
    res = analyse_sessions(args.sessions)
    if args.out:
        args.out.mkdir(parents=True, exist_ok=True)
        (args.out / "results.json").write_text(json.dumps(res, ensure_ascii=False, indent=1) + "\n", encoding="utf-8")
        (args.out / "summary.json").write_text(json.dumps(summary(res), ensure_ascii=False, indent=1) + "\n",
                                               encoding="utf-8")
    d = res["decision"]
    print(f"[{res['label']}] sessions {res['sessions']}, included {res['included']}, "
          f"app mismatches {res['app_estimate_mismatches']}: outcome {d['outcome']}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
