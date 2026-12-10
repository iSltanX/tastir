# Provenance (R2): a verbatim copy of Lutea Study B's lattice kernel, so R2's tracked code does not
# depend on the untracked research archive at run time. Same project, same licence (MIT OR Apache-2.0).
#   source:  research/archive/study-b/lattice.py
#            (identical copy: research/archive/final-review/experiments/repro-B/lattice.py)
#   sha256:  e2b7a80ca3c647843829fcc2589c306c93708ee94edc0f263029cdfc7c2ff0fe  (of the original file)
#   copied:  2026-12-10, R2 session, unmodified: every byte after the marker line below is the original.
#   check:   tests/test_provenance.py hashes the bytes after the marker and compares.
# R2's own methods live in bayes.py and nfa.py; this file is the "old" method they are compared with.
# --- verbatim below ---
"""Unified 1-D lattice evidence: one estimator for grid pitch, spacing unit, baseline rhythm and type scale.

Model.  Each observed value x_j (position, gap, or log-size) is, with probability 1-pi, drawn near a tooth of
an affine lattice {a + k p}, otherwise uniformly over a prior range [L, U] (outlier / not part of the system).
The null model H0 draws every value uniformly over [L, U].  Per point, the likelihood ratio H1:H0 is

    LR_j(p, a) = (1 - pi) * C_{p,a}(x_j) + pi,     C_{p,a}(x) = p * sum_k N(x; a + k p, sigma_j^2)

C is the lattice comb normalised to mean 1 over a period, so the range [L, U] cancels.  The Bayes factor
integrates prod_j LR_j over a log-uniform prior on p and a uniform prior on the phase a in [0, p).  This
integral is the automatic Occam razor that a lexicographic "most inliers first" score lacks: a sub-harmonic
p/k always reaches at least as many inliers, but its comb is k times less concentrated, so each inlier
contributes ~k times less evidence.

Pure standard library + numpy.  Nothing here reads fixture truth.
"""
from __future__ import annotations
import math
import numpy as np

SQRT2PI = math.sqrt(2 * math.pi)


def _comb(x, sigma, p, a):
    """C_{p,a}(x) for arrays x (n,), sigma (n,), p (m,), a (m,) -> (m, n)."""
    x = x[None, :]; s = sigma[None, :]; p = p[:, None]; a = a[:, None]
    r = np.mod(x - a + p / 2, p) - p / 2              # signed distance to nearest tooth
    out = np.zeros(np.broadcast_shapes(r.shape))
    for shift in (-1, 0, 1):                            # neighbouring teeth matter when sigma ~ p
        out += np.exp(-0.5 * ((r + shift * p) / s) ** 2)
    return p * out / (s * SQRT2PI)


def _loglik(x, s, w, pi, lnp, frac):
    """Log-likelihood ratio on a (len(lnp), len(frac)) grid of (ln p, phase fraction a/p)."""
    P = np.exp(lnp)
    pp = np.repeat(P, len(frac)); aa = (P[:, None] * frac[None, :]).ravel()
    ll = np.empty(len(pp))
    for i in range(0, len(pp), 20000):                  # chunk to bound memory
        LR = (1 - pi) * _comb(x, s, pp[i:i + 20000], aa[i:i + 20000]) + pi
        ll[i:i + 20000] = (w[None, :] * np.log(LR)).sum(axis=1)
    return ll.reshape(len(lnp), len(frac))


def evidence(values, sigma, p_range, pi=0.1, origin='free', n_p=1500, n_a=64, weights=None,
             refine=6, fine=48):
    """Return log10 Bayes factor (lattice vs uniform), the posterior over p, and per-point outlier probability.

    values: 1-D data in the *domain* (positions in px, or log sizes).  sigma: per-point noise in the same domain.
    origin='zero' fixes a=0 (spacing units: every gap is k*u).
    Integration: a coarse grid over (ln p, a/p) locates modes; the `refine` best cells are re-integrated on a
    fine local grid (peaks are narrower than coarse cells when many teeth are spanned), and the coarse cells
    they cover are replaced by the fine integrals.  Prior: uniform in ln p and in a/p.
    """
    x = np.asarray(values, float); s = np.broadcast_to(np.asarray(sigma, float), x.shape).copy()
    w = np.ones_like(x) if weights is None else np.asarray(weights, float)
    lo, hi = math.log(p_range[0]), math.log(p_range[1])
    dlp = (hi - lo) / n_p
    lnp = lo + (np.arange(n_p) + 0.5) * dlp
    if origin == 'zero':
        frac = np.zeros(1); da = 1.0
    else:
        da = 1.0 / n_a; frac = (np.arange(n_a) + 0.5) * da
    ll = _loglik(x, s, w, pi, lnp, frac)
    cell = dlp * da / (hi - lo)                          # prior mass of one coarse cell
    # pick refinement windows around distinct coarse maxima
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
    pieces = []                                          # (log mass, grid ll, lnp grid, frac grid, measure)
    coarse_ll = np.where(covered, -np.inf, ll)
    for (i0, i1, js, j) in windows:
        f_lnp = np.linspace(lnp[i0] - dlp / 2, lnp[i1 - 1] + dlp / 2, fine)
        if origin == 'zero':
            f_frac = np.zeros(1); meas = (i1 - i0) * dlp / (hi - lo)
        else:
            centre = frac[j]; half = 2.5 * da
            f_frac = np.mod(np.linspace(centre - half, centre + half, fine), 1.0)
            meas = (i1 - i0) * dlp * (5 * da) / (hi - lo)
        fl = _loglik(x, s, w, pi, f_lnp, f_frac)
        pieces.append((fl, f_lnp, f_frac, meas))
    m = max(ll.max(), max(p[0].max() for p in pieces))
    total = np.exp(coarse_ll - m).sum() * cell
    for fl, _, _, meas in pieces:
        total += np.exp(fl - m).mean() * meas
    log_bf = (m + math.log(total)) / math.log(10)
    # posterior over p on the coarse grid (fine pieces folded back to their coarse rows)
    post_p = np.exp(coarse_ll - m).sum(axis=1) * cell
    for fl, f_lnp, _, meas in pieces:
        rows = np.clip(((f_lnp - lo) / dlp).astype(int), 0, n_p - 1)
        np.add.at(post_p, rows, np.exp(fl - m).sum(axis=1) * meas / fl.size)
    post_p = post_p / post_p.sum()
    # MAP and outlier probabilities from the fine pieces (they hold almost all posterior mass)
    best = max(pieces, key=lambda p: p[0].max())
    fl, f_lnp, f_frac, _ = best
    bi, bj = np.unravel_index(np.argmax(fl), fl.shape)
    p_hat = float(math.exp(f_lnp[bi])); a_hat = float(f_frac[bj] * p_hat)
    num = np.zeros(len(x)); den = 0.0
    for fl, f_lnp, f_frac, meas in pieces:
        wgt = np.exp(fl - m) * meas / fl.size
        P = np.exp(f_lnp)
        pp = np.repeat(P, len(f_frac)); aa = (P[:, None] * f_frac[None, :]).ravel()
        LR = (1 - pi) * _comb(x, s, pp, aa) + pi
        num += ((pi / LR) * wgt.ravel()[:, None]).sum(axis=0); den += wgt.sum()
    # coarse cells outside the refined windows also carry posterior mass (e.g. a competing ratio)
    ci, cj = np.nonzero(np.isfinite(coarse_ll) & (coarse_ll - m > -30))
    if len(ci):
        wgt = np.exp(coarse_ll[ci, cj] - m) * cell
        P = np.exp(lnp[ci]); aa = P * frac[cj]
        for k in range(0, len(ci), 20000):
            LR = (1 - pi) * _comb(x, s, P[k:k + 20000], aa[k:k + 20000]) + pi
            num += ((pi / LR) * wgt[k:k + 20000][:, None]).sum(axis=0)
        den += wgt.sum()
    out_prob = num / den
    return dict(log10_bf=float(log_bf), p_grid=np.exp(lnp), post_p=post_p, p_map=p_hat, a_map=a_hat,
                outlier_prob=out_prob)


def mass_near(P, post, centres, rel=0.04):
    """Posterior mass of p within +-rel (relative) of each candidate centre."""
    return {c: float(post[np.abs(P / c - 1) <= rel].sum()) for c in centres}


def modes(P, post, k=4, min_sep=0.03):
    """Top posterior modes of p, separated by at least min_sep in log p; returns (p, posterior mass)."""
    lp = np.log(P); order = np.argsort(post)[::-1]; chosen = []
    for i in order:
        if all(abs(lp[i] - lp[j]) > min_sep for j in chosen):
            chosen.append(i)
        if len(chosen) == k:
            break
    out = []
    for i in chosen:                                    # integrate mass within the separation window
        mask = np.abs(lp - lp[i]) <= min_sep / 2
        out.append((float(P[i]), float(post[mask].sum())))
    return out


# ---- thin wrappers: the four "different" design features are one call with a different domain ----

def type_scale(sizes_px, abs_sigma_px=0.12, ratio_range=(1.05, 1.70), pi=0.1, **kw):
    v = np.asarray(sizes_px, float)
    r = evidence(np.log(v), abs_sigma_px / v, (math.log(ratio_range[0]), math.log(ratio_range[1])), pi=pi, **kw)
    r['ratio_modes'] = [(math.exp(p), m) for p, m in modes(r['p_grid'], r['post_p'])]
    r['ratio_map'] = math.exp(r['p_map'])
    return r


def spacing_unit(gaps_px, sigma_px=0.5, unit_range=(2, 64), pi=0.1, **kw):
    r = evidence(gaps_px, sigma_px, unit_range, pi=pi, origin='zero', **kw)
    r['unit_modes'] = modes(r['p_grid'], r['post_p'])
    return r


def grid_pitch(edges_px, sigma_px=0.5, pitch_range=(24, 400), pi=0.1, **kw):
    r = evidence(edges_px, sigma_px, pitch_range, pi=pi, **kw)
    r['pitch_modes'] = modes(r['p_grid'], r['post_p'])
    return r


# ---- a contrario alignment detection (Desolneux-Moisan-Morel Helmholtz principle) ----

def binom_tail(n, k, p):
    """P(Bin(n, p) >= k), exact."""
    if k <= 0:
        return 1.0
    return sum(math.comb(n, j) * p ** j * (1 - p) ** (n - j) for j in range(k, n + 1))


def meaningful_alignments(coords, extent, tol, eps=1.0, ids=None):
    """Lines x=c supported by >=3 coordinates within +-tol, kept only if NFA = N_tests * P(tail) < eps.

    Null: n coordinates i.i.d. uniform on [0, extent].  N_tests = n candidate lines (one per coordinate).
    Returns list of (centre, members, NFA), greedily de-duplicated.
    """
    x = np.asarray(coords, float); n = len(x); ids = list(range(n)) if ids is None else ids
    p = min(1.0, 2 * tol / extent)
    found = []
    for i in range(n):
        members = [j for j in range(n) if abs(x[j] - x[i]) <= tol]
        k = len(members)
        if k < 3:
            continue
        nfa = n * binom_tail(n - 1, k - 1, p)
        if nfa < eps:
            c = float(np.median(x[members]))
            found.append((c, frozenset(ids[j] for j in members), nfa))
    found.sort(key=lambda t: t[2])
    kept = []
    for c, mem, nfa in found:
        if all(not (mem & m2) for _, m2, _ in kept):
            kept.append((c, mem, nfa))
    return kept


def refine_subharmonic(x, sigma, p, a, outlier_prob, kmax=4, eps=1.0):
    """A contrario check that the points rejected by lattice p are themselves organised on p/k.

    A lattice-plus-uniform-outlier model favours the coarsest lattice when the finer teeth are used rarely
    (each point pays ~log2 k for the finer comb).  If the rejected points sit on the extra teeth of p/k far more
    often than chance (NFA < eps), the finer lattice is reported instead.  Returns (p_new, k, nfa).
    """
    x = np.asarray(x, float); out = x[np.asarray(outlier_prob) > 0.5]
    best = (p, 1, None)
    n = len(out)
    if n < 2:
        return best
    for k in range(2, kmax + 1):
        q = p / k
        r = np.mod(out - a + q / 2, q) - q / 2               # distance to nearest fine tooth
        coarse = np.abs(np.mod(out - a + p / 2, p) - p / 2) <= 2 * sigma
        hits = int(((np.abs(r) <= 2 * sigma) & ~coarse).sum())
        prob = min(1.0, (k - 1) * 4 * sigma / p)
        nfa = (kmax - 1) * binom_tail(n, hits, prob)
        if hits >= 2 and nfa < eps and (best[2] is None or nfa < best[2]):
            best = (q, k, nfa)
    return best
