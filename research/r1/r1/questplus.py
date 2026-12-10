"""QUEST+ (Watson, 2017, Journal of Vision 17(3):10) on the fixed grid of R1: the reference.

The experiment app runs a JavaScript port of this module (`app/questplus.js`); the port is held to
the golden vectors this module writes (`golden/questplus-vectors.json`): the same stimulus at every
trial and the same estimates to 1e-9. The analysis recomputes every posterior from the raw trials
with this module, so the numbers the app shows are never the numbers the analysis trusts.

Task (one interval, two alternatives): a button with a label is shown; the participant answers
whether the label is above (`up`) or below (`down`) the button's centre. The stimulus `u` is the
offset of the label's ink centre below the cell's anchor, in CSS px (the app draws `e = anchor + u`).

Psychometric function (cumulative normal with a symmetric lapse):
    P(down | u; mu, sigma, lam) = lam / 2 + (1 - lam) * Phi((u - mu) / sigma)
mu is the point of subjective equality (PSE) relative to the anchor, sigma the spread (CSS px),
lam the lapse rate (a lapse answers at random).

Grid (all literals, so the port builds bit-identical grids):
    u      = -8 + 0.25 j,  j = 0..64            (65 stimuli, CSS px)
    mu     = (i - 80) / 10, i = 0..160          (161 values, -8..8 CSS px, step 0.1)
    sigma  = SIGMAS (13 values, 0.25..4 CSS px, about three per octave)
    lam    = 0, 0.025, 0.05
Parameter index: theta = (i * 13 + k) * 3 + l. Prior: uniform over theta (uniform in mu,
log-uniform in sigma, uniform in lam).

Stimulus choice: the j minimising the expected entropy of the posterior after the response;
among the j within TIE of the minimum, the smallest j (deterministic, and the same in the port).
"""
from __future__ import annotations

import numpy as np

from .normal import cdf

STIMULI = np.array([-8.0 + 0.25 * j for j in range(65)])
MUS = np.array([(i - 80) / 10 for i in range(161)])
SIGMAS = np.array([0.25, 0.315, 0.397, 0.5, 0.63, 0.794, 1.0, 1.26, 1.587, 2.0, 2.52, 3.175, 4.0])
LAMBDAS = np.array([0.0, 0.025, 0.05])
TIE = 1e-10

N_STIM, N_THETA = len(STIMULI), len(MUS) * len(SIGMAS) * len(LAMBDAS)


def _params():
    mu = np.repeat(MUS, len(SIGMAS) * len(LAMBDAS))
    sigma = np.tile(np.repeat(SIGMAS, len(LAMBDAS)), len(MUS))
    lam = np.tile(LAMBDAS, len(MUS) * len(SIGMAS))
    return mu, sigma, lam


PARAM_MU, PARAM_SIGMA, PARAM_LAMBDA = _params()


def p_down(u: float, mu: float, sigma: float, lam: float) -> float:
    return lam / 2 + (1 - lam) * cdf((u - mu) / sigma)


def _likelihood() -> np.ndarray:
    """L[j, theta] = P(down | u_j, theta), with the same scalar Phi the port uses."""
    z = (STIMULI[:, None] - PARAM_MU[None, :]) / PARAM_SIGMA[None, :]
    phi = np.vectorize(cdf, otypes=[float])(z)
    return PARAM_LAMBDA[None, :] / 2 + (1 - PARAM_LAMBDA[None, :]) * phi


L_DOWN = _likelihood()
L_UP = 1.0 - L_DOWN


def _xlogx(a: np.ndarray) -> np.ndarray:
    out = np.zeros_like(a)
    pos = a > 0
    out[pos] = a[pos] * np.log(a[pos])
    return out


# Precomputed for the batched form: sum_theta J log J with J = L * P splits into
# (L log L) @ P + L @ (P log P).
LLOGL_DOWN, LLOGL_UP = _xlogx(L_DOWN), _xlogx(L_UP)


class QuestPlus:
    """One staircase (one cell of one participant)."""

    def __init__(self):
        self.post = np.full(N_THETA, 1.0 / N_THETA)
        self.trials = 0

    def expected_entropy(self) -> np.ndarray:
        out = np.empty(N_STIM)
        for j in range(N_STIM):
            total = 0.0
            for L in (L_DOWN, L_UP):
                joint = L[j] * self.post
                pr = joint.sum()
                if pr > 0:
                    # pr * H(joint / pr) = pr log pr - sum joint log joint
                    total += pr * np.log(pr) - _xlogx(joint).sum()
            out[j] = total
        return out

    def next_index(self) -> int:
        eh = self.expected_entropy()
        return int(np.flatnonzero(eh <= eh.min() + TIE)[0])

    def next_stimulus(self) -> float:
        return float(STIMULI[self.next_index()])

    def update(self, j: int, response: str) -> None:
        L = L_DOWN if response == "down" else L_UP if response == "up" else None
        if L is None:
            raise ValueError(f"response {response!r}")
        post = self.post * L[j]
        self.post = post / post.sum()
        self.trials += 1

    def estimate(self) -> dict:
        return estimate(self.post)


def estimate(post: np.ndarray) -> dict:
    """Posterior summaries of one staircase."""
    mu_mean = float(post @ PARAM_MU)
    return {
        "mu_mean": mu_mean,
        "mu_sd": float(np.sqrt(max(post @ (PARAM_MU - mu_mean) ** 2, 0.0))),
        "sigma_mean": float(post @ PARAM_SIGMA),
        "log_sigma_mean": float(post @ np.log(PARAM_SIGMA)),
        "lambda_mean": float(post @ PARAM_LAMBDA),
    }


def posterior_from_trials(trials) -> np.ndarray:
    """Recompute a staircase's posterior from its (stimulus index, response) pairs."""
    post = np.full(N_THETA, 1.0 / N_THETA)
    for j, r in trials:
        post = post * (L_DOWN[j] if r == "down" else L_UP[j])
        post = post / post.sum()
    return post


def index_of(u: float) -> int:
    j = int(round((u + 8.0) / 0.25))
    if not (0 <= j < N_STIM) or abs(STIMULI[j] - u) > 1e-9:
        raise ValueError(f"stimulus {u} is not on the grid")
    return j


# ----------------------------------------------------------------------------- batched (simulation)

class Batch:
    """Many independent staircases advanced in lockstep: the same algorithm as QuestPlus, with the
    sums done as matrix products (tests check it chooses the same stimuli)."""

    def __init__(self, n: int):
        self.post = np.full((n, N_THETA), 1.0 / N_THETA)

    def next_indices(self) -> np.ndarray:
        P = self.post                                     # (n, T)
        plogp = _xlogx(P)
        eh = np.zeros((P.shape[0], N_STIM))
        for L, LL in ((L_DOWN, LLOGL_DOWN), (L_UP, LLOGL_UP)):
            pr = P @ L.T                                  # (n, S)
            jlogj = P @ LL.T + plogp @ L.T                # sum_theta J log J
            with np.errstate(divide="ignore", invalid="ignore"):
                term = np.where(pr > 0, pr * np.log(np.where(pr > 0, pr, 1.0)), 0.0)
            eh += term - jlogj
        best = eh.min(axis=1, keepdims=True)
        return np.argmax(eh <= best + TIE, axis=1)

    def update(self, idx: np.ndarray, down: np.ndarray) -> None:
        L = np.where(down[:, None], L_DOWN[idx], L_UP[idx])
        post = self.post * L
        self.post = post / post.sum(axis=1, keepdims=True)

    def estimates(self) -> dict:
        P = self.post
        mu_mean = P @ PARAM_MU
        return {
            "mu_mean": mu_mean,
            "mu_sd": np.sqrt(np.maximum(P @ PARAM_MU ** 2 - mu_mean ** 2, 0.0)),
            "sigma_mean": P @ PARAM_SIGMA,
            "lambda_mean": P @ PARAM_LAMBDA,
        }
