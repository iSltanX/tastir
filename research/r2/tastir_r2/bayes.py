"""Rounding-aware Bayes factor on a one-dimensional lattice (R2, hypothesis F-5).

Study B's estimator (lattice_b.evidence) treats every observed value as a point measured with
Gaussian noise sigma. Real design values are not like that: a modular type scale 16 * 1.25**k is
shipped as whole CSS px (12.8 -> 13, 31.25 -> 31), so a point model with sigma = 0.12 px reads a
0.25-0.5 px rounding error as a miss. X1 measured the cost: at n = 5 rounded sizes the old factor
accepted 21 of 120 true scales.

Observation model (this module). Observation j is the *cell* [l_j, u_j] the true value was rounded
into, widened by Gaussian noise sigma_j; a value that is not on a rounding grid is a point (l = u).
With the same mixture as Study B (lattice with probability 1 - pi, uniform outlier with pi), the
probability of a cell under H1 relative to H0 (uniform over the prior range) is

    LR_j(p, a) = (1 - pi) * (1/|I_j|) * Integral_{I_j} C_{p,a}(y) dy + pi
               = (1 - pi) * p * M_j(p, a) / (u_j - l_j) + pi

where C_{p,a} = p * sum_k N(y; a + k p, sigma_j^2) is Study B's comb (mean 1 over a period) and
M_j = sum_k [Phi((u_j - a - k p)/sigma_j) - Phi((l_j - a - k p)/sigma_j)] is the expected number of
teeth inside the cell. M_j is computed exactly as an integer tooth count plus a periodic correction:

    M_j = floor((u - a)/p) - floor((l - a)/p) + h(tau_u) - h(tau_l),      tau = (t - a) mod p
    h(tau) = sum_{i>=1} Phi((tau - i p)/sigma) - sum_{i>=0} Phi((-i p - tau)/sigma)

(the series is truncated where Phi < 1e-15). As u -> l the cell term tends to C(l), so a point
observation reproduces Study B exactly; tests/test_bayes.py checks this against lattice_b.

Consequence by design: when a cell is wider than the lattice period (small ratios at small sizes,
or a 1 px unit on whole-px data) every lattice fits it and LR -> 1. Rounding then gives *no*
evidence either way, instead of Study B's spurious misses.

The integration over (ln p, phase) is Study B's (coarse grid, then refinement around the best
cells), copied below with the likelihood swapped, so old and new differ only in the likelihood.
"""
from __future__ import annotations

import math

import numpy as np
from scipy.special import ndtr

SQRT2PI = math.sqrt(2 * math.pi)
POINT_WIDTH = 1e-9      # a cell narrower than this (domain units) is a point observation
CHUNK = 20000           # lattice hypotheses per vectorised block (bounds memory)
DEFAULT_ROUNDING = (1.0, 0.5)   # whole px, then half px: the grids CSS values are usually authored on


# ---------------------------------------------------------------------------------------------
# Observations
# ---------------------------------------------------------------------------------------------

def rounding_cells(values, grids=DEFAULT_ROUNDING, tol=1e-6):
    """The rounding cell of each value: (lo, hi, grid).

    A value that is a multiple of a grid q (within tol) could be any true value in [v - q/2, v + q/2];
    the coarsest matching grid is used (an integer is taken as rounded to whole px). A value on no
    grid is a point: lo = hi = v, grid 0. grids=None or () makes every value a point (Study B's model).
    """
    v = np.asarray(values, float)
    lo = v.copy(); hi = v.copy(); q_of = np.zeros_like(v)
    for q in sorted(grids or (), reverse=True):
        on = (q_of == 0) & (np.abs(v / q - np.round(v / q)) * q <= tol)
        lo[on] = v[on] - q / 2; hi[on] = v[on] + q / 2; q_of[on] = q
    return lo, hi, q_of


# ---------------------------------------------------------------------------------------------
# Likelihood
# ---------------------------------------------------------------------------------------------

def _n_shifts(sigma, p_min):
    """Teeth on each side that can matter: Phi beyond 8 sigma is < 1e-15."""
    return int(min(64, math.ceil(8.0 * float(np.max(sigma)) / p_min) + 1))


def _lr(lo, hi, sigma, pi, p, a, K, x=None, rho=None):
    """Per-observation likelihood ratio H1:H0, shape (len(p), len(lo)).

    x: the observed value in the domain (defaults to lo); rho: per observation, the probability that
    a value on a rounding grid was rounded (cell term) rather than exact (point term at x). rho = 1
    is the pure cell model; a point observation (lo == hi) always uses the point term.
    """
    l = lo[None, :]; u = hi[None, :]; s = sigma[None, :]
    xx = l if x is None else x[None, :]
    P = p[:, None]; A = a[:, None]
    width = u - l
    point = width <= POINT_WIDTH

    def h(t):
        tau = np.mod(t - A, P)
        out = np.zeros(np.broadcast_shapes(tau.shape, s.shape))
        for i in range(1, K + 1):
            out += ndtr((tau - i * P) / s)
        for i in range(0, K + 1):
            out -= ndtr((-i * P - tau) / s)
        return out

    mass = (np.floor((u - A) / P) - np.floor((l - A) / P)) + h(u) - h(l)
    c_cell = P * mass / np.where(point, 1.0, width)
    # point observations: the Gaussian comb itself (Study B's _comb, with K neighbours, not 1)
    r = np.mod(xx - A + P / 2, P) - P / 2
    dens = np.zeros(np.broadcast_shapes(r.shape, s.shape))
    for k in range(-K, K + 1):
        dens += np.exp(-0.5 * ((r + k * P) / s) ** 2)
    c_point = P * dens / (s * SQRT2PI)
    if rho is None:
        c = np.where(point, c_point, c_cell)
    else:
        c = np.where(point, c_point, rho[None, :] * c_cell + (1 - rho[None, :]) * c_point)
    return (1 - pi) * np.maximum(c, 0.0) + pi


def _loglik(lo, hi, s, w, pi, lnp, frac, K, x=None, rho=None):
    """Log-likelihood ratio on a (len(lnp), len(frac)) grid of (ln p, phase fraction a/p)."""
    P = np.exp(lnp)
    pp = np.repeat(P, len(frac)); aa = (P[:, None] * frac[None, :]).ravel()
    ll = np.empty(len(pp))
    for i in range(0, len(pp), CHUNK):
        LR = _lr(lo, hi, s, pi, pp[i:i + CHUNK], aa[i:i + CHUNK], K, x, rho)
        ll[i:i + CHUNK] = (w[None, :] * np.log(LR)).sum(axis=1)
    return ll.reshape(len(lnp), len(frac))


# ---------------------------------------------------------------------------------------------
# Evidence (Study B's integration scheme, likelihood swapped)
# ---------------------------------------------------------------------------------------------

def evidence(lo, hi, sigma, p_range, pi=0.1, origin='free', n_p=1500, n_a=64, weights=None,
             refine=6, fine=48, x=None, rho=None):
    """log10 Bayes factor (lattice vs uniform) for cell observations [lo, hi] in the lattice domain.

    Same contract as lattice_b.evidence, which it reproduces when lo == hi. Returns a dict with
    log10_bf, p_grid, post_p, p_map, a_map, outlier_prob. x and rho: see _lr (mixture of a rounded
    cell and an exact point at x for each value on a grid); omitted, every cell is a cell.
    """
    lo = np.asarray(lo, float); hi = np.asarray(hi, float)
    if lo.shape != hi.shape or np.any(hi < lo):
        raise ValueError('cells need lo <= hi, same shape')
    s = np.broadcast_to(np.asarray(sigma, float), lo.shape).copy()
    if np.any(s <= 0):
        raise ValueError('sigma must be positive')
    w = np.ones_like(lo) if weights is None else np.asarray(weights, float)
    if rho is not None:
        rho = np.broadcast_to(np.asarray(rho, float), lo.shape).copy()
        x = lo.copy() if x is None else np.asarray(x, float)
        if np.any((rho < 0) | (rho > 1)) or x.shape != lo.shape:
            raise ValueError('rho in [0, 1], x the same shape as lo')
    K = _n_shifts(s, p_range[0])
    lo_lp, hi_lp = math.log(p_range[0]), math.log(p_range[1])
    dlp = (hi_lp - lo_lp) / n_p
    lnp = lo_lp + (np.arange(n_p) + 0.5) * dlp
    if origin == 'zero':
        frac = np.zeros(1); da = 1.0
    elif origin == 'free':
        da = 1.0 / n_a; frac = (np.arange(n_a) + 0.5) * da
    else:
        raise ValueError("origin is 'free' or 'zero'")
    ll = _loglik(lo, hi, s, w, pi, lnp, frac, K, x, rho)
    cell = dlp * da / (hi_lp - lo_lp)
    order = np.argsort(ll, axis=None)[::-1]
    covered = np.zeros_like(ll, bool); windows = []
    for flat in order:
        i, j = np.unravel_index(flat, ll.shape)
        if covered[i, j]:
            continue
        i0, i1 = max(0, i - 2), min(n_p, i + 3)
        js = [(j + d) % len(frac) for d in range(-2, 3)] if origin != 'zero' else [0]
        for jj in js:
            covered[i0:i1, jj] = True
        windows.append((i0, i1, js, j))
        if len(windows) == refine:
            break
    pieces = []
    coarse_ll = np.where(covered, -np.inf, ll)
    for (i0, i1, js, j) in windows:
        f_lnp = np.linspace(lnp[i0] - dlp / 2, lnp[i1 - 1] + dlp / 2, fine)
        if origin == 'zero':
            f_frac = np.zeros(1); meas = (i1 - i0) * dlp / (hi_lp - lo_lp)
        else:
            centre = frac[j]; half = 2.5 * da
            f_frac = np.mod(np.linspace(centre - half, centre + half, fine), 1.0)
            meas = (i1 - i0) * dlp * (5 * da) / (hi_lp - lo_lp)
        fl = _loglik(lo, hi, s, w, pi, f_lnp, f_frac, K, x, rho)
        pieces.append((fl, f_lnp, f_frac, meas))
    m = max(ll.max(), max(p[0].max() for p in pieces))
    total = np.exp(coarse_ll - m).sum() * cell
    for fl, _, _, meas in pieces:
        total += np.exp(fl - m).mean() * meas
    log_bf = (m + math.log(total)) / math.log(10)
    post_p = np.exp(coarse_ll - m).sum(axis=1) * cell
    for fl, f_lnp, _, meas in pieces:
        rows = np.clip(((f_lnp - lo_lp) / dlp).astype(int), 0, n_p - 1)
        np.add.at(post_p, rows, np.exp(fl - m).sum(axis=1) * meas / fl.size)
    post_p = post_p / post_p.sum()
    best = max(pieces, key=lambda q: q[0].max())
    fl, f_lnp, f_frac, _ = best
    bi, bj = np.unravel_index(np.argmax(fl), fl.shape)
    p_hat = float(math.exp(f_lnp[bi])); a_hat = float(f_frac[bj] * p_hat)
    num = np.zeros(len(lo)); den = 0.0
    for fl, f_lnp, f_frac, meas in pieces:
        wgt = np.exp(fl - m) * meas / fl.size
        P = np.exp(f_lnp)
        pp = np.repeat(P, len(f_frac)); aa = (P[:, None] * f_frac[None, :]).ravel()
        LR = _lr(lo, hi, s, pi, pp, aa, K, x, rho)
        num += ((pi / LR) * wgt.ravel()[:, None]).sum(axis=0); den += wgt.sum()
    ci, cj = np.nonzero(np.isfinite(coarse_ll) & (coarse_ll - m > -30))
    if len(ci):
        wgt = np.exp(coarse_ll[ci, cj] - m) * cell
        P = np.exp(lnp[ci]); aa = P * frac[cj]
        for k in range(0, len(ci), CHUNK):
            LR = _lr(lo, hi, s, pi, P[k:k + CHUNK], aa[k:k + CHUNK], K, x, rho)
            num += ((pi / LR) * wgt[k:k + CHUNK][:, None]).sum(axis=0)
        den += wgt.sum()
    return dict(log10_bf=float(log_bf), p_grid=np.exp(lnp), post_p=post_p, p_map=p_hat, a_map=a_hat,
                outlier_prob=num / den)


def modes(P, post, k=4, min_sep=0.03):
    """Top posterior modes of p, separated by at least min_sep in log p; (p, posterior mass)."""
    lp = np.log(P); order = np.argsort(post)[::-1]; chosen = []
    for i in order:
        if all(abs(lp[i] - lp[j]) > min_sep for j in chosen):
            chosen.append(i)
        if len(chosen) == k:
            break
    return [(float(P[i]), float(post[np.abs(lp - lp[i]) <= min_sep / 2].sum())) for i in chosen]


# ---------------------------------------------------------------------------------------------
# The design features: one estimator, a domain and a prior range each
# ---------------------------------------------------------------------------------------------

def _cells(values, rounding):
    v = np.asarray(values, float)
    if v.ndim != 1 or len(v) == 0:
        raise ValueError('values: a non-empty 1-D sequence')
    return v, rounding_cells(v, rounding)


def type_scale(sizes_px, abs_sigma_px=0.12, ratio_range=(1.05, 1.70), pi=0.1,
               rounding=DEFAULT_ROUNDING, rounding_mix=None, **kw):
    """Geometric (logarithmic) type scale: sizes = base * ratio**k, rounded to their grid.

    Each size's cell is mapped to log space; the noise is relative (abs_sigma_px / size), as in
    Study B. rounding=None gives Study B's point model. rounding_mix=rho makes each value on a grid
    a mixture: rounded (its cell) with probability rho, exact (a point) otherwise.
    """
    v, (lo, hi, _) = _cells(sizes_px, rounding)
    if np.any(lo <= 0):
        raise ValueError('type sizes must be larger than half their rounding grid')
    mix = {} if rounding_mix is None else dict(x=np.log(v), rho=rounding_mix)
    r = evidence(np.log(lo), np.log(hi), abs_sigma_px / v,
                 (math.log(ratio_range[0]), math.log(ratio_range[1])), pi=pi, **mix, **kw)
    r['ratio_modes'] = [(math.exp(p), m) for p, m in modes(r['p_grid'], r['post_p'])]
    r['ratio_map'] = math.exp(r['p_map'])
    r['kind'] = 'log'
    return r


def type_step(sizes_px, sigma_px=0.12, step_range=(2.0, 16.0), pi=0.1, rounding=DEFAULT_ROUNDING, **kw):
    """Linear (arithmetic) type ramp: sizes = base + k * step."""
    v, (lo, hi, _) = _cells(sizes_px, rounding)
    r = evidence(lo, hi, sigma_px, step_range, pi=pi, **kw)
    r['step_modes'] = modes(r['p_grid'], r['post_p'])
    r['kind'] = 'linear'
    return r


def spacing_unit(gaps_px, sigma_px=0.5, unit_range=(2, 64), pi=0.1, rounding=DEFAULT_ROUNDING, **kw):
    """Spacing unit: every gap is k * u (lattice anchored at zero), linear."""
    v, (lo, hi, _) = _cells(gaps_px, rounding)
    r = evidence(lo, hi, sigma_px, unit_range, pi=pi, origin='zero', **kw)
    r['unit_modes'] = modes(r['p_grid'], r['post_p'])
    r['kind'] = 'linear'
    return r


def spacing_ratio(gaps_px, abs_sigma_px=0.5, ratio_range=(1.2, 2.5), pi=0.1, rounding=DEFAULT_ROUNDING, **kw):
    """Geometric spacing scale (for example 4, 8, 16, 32): logarithmic lattice on the gaps."""
    v, (lo, hi, _) = _cells(gaps_px, rounding)
    if np.any(lo <= 0):
        raise ValueError('gaps must be larger than half their rounding grid')
    r = evidence(np.log(lo), np.log(hi), abs_sigma_px / v,
                 (math.log(ratio_range[0]), math.log(ratio_range[1])), pi=pi, **kw)
    r['ratio_map'] = math.exp(r['p_map'])
    r['kind'] = 'log'
    return r


def grid_pitch(edges_px, sigma_px=0.5, pitch_range=(24, 400), pi=0.1, rounding=DEFAULT_ROUNDING, **kw):
    """Column pitch of a grid: edges = offset + k * pitch, linear, free phase."""
    v, (lo, hi, _) = _cells(edges_px, rounding)
    r = evidence(lo, hi, sigma_px, pitch_range, pi=pi, **kw)
    r['pitch_modes'] = modes(r['p_grid'], r['post_p'])
    r['kind'] = 'linear'
    return r


ACCEPT_LOG10_BF = 1.0   # Study B's and X1's acceptance threshold (Jeffreys "strong"), kept for comparison
