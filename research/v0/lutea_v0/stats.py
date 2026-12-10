"""Statistics for gate V0 (research/v0/PREREGISTRATION.md §7–§9). Standard library only.

Every function here is pure and deterministic; the bootstrap takes an explicit seed. The formulas
are the textbook ones, written out so that the analysis does not depend on a library version:

- Wilson score interval (Wilson 1927; Newcombe 1998, method 3), z = 1.959963984540054 (95 %, two-sided).
- Kish design effect for a clustered proportion, DEFF = 1 + (m - 1) * ICC, with m the
  size-weighted mean cluster size sum(n_i^2) / sum(n_i) and ICC the one-way ANOVA estimator
  (Donner 1986), clamped to [0, 1]; the interval is then a Wilson interval on the effective counts
  k / DEFF of n / DEFF.
- Cohen's kappa (Cohen 1960) for two raters and nominal categories; for two categories also the
  prevalence- and bias-adjusted kappa PABAK = 2 p_o - 1 (Byrt, Bishop & Carlin 1993) and the
  positive and negative specific agreements (Cicchetti & Feinstein 1990).
- Exact binomial probabilities through log-gamma, for the power tables.
"""

from __future__ import annotations

import math
import random
from typing import Callable, Hashable, Iterable, Sequence

Z95 = 1.959963984540054


# ---------------------------------------------------------------------------------------------
# Proportions


def wilson(k: float, n: float, z: float = Z95) -> tuple[float, float]:
    """Wilson score interval for k successes out of n (k and n may be fractional: effective counts).

    n = 0 gives the uninformative (0, 1).
    """
    if n < 0 or k < 0 or k > n + 1e-12:
        raise ValueError(f"wilson: need 0 <= k <= n, got k={k}, n={n}")
    if n == 0:
        return (0.0, 1.0)
    p = k / n
    z2 = z * z
    denom = 1.0 + z2 / n
    centre = (p + z2 / (2.0 * n)) / denom
    half = z * math.sqrt(p * (1.0 - p) / n + z2 / (4.0 * n * n)) / denom
    return (max(0.0, centre - half), min(1.0, centre + half))


def icc_anova(groups: Sequence[Sequence[float]]) -> float | None:
    """One-way ANOVA intraclass correlation of 0/1 (or real) outcomes grouped by cluster.

    Returns None when it is not defined (fewer than two clusters, no within-cluster replication,
    or no variance at all), and a value clamped to [0, 1] otherwise. A negative estimate means no
    clustering is detectable; it is reported as 0 (the design effect is floored at 1 anyway).
    """
    groups = [list(g) for g in groups if len(g) > 0]
    g = len(groups)
    n_total = sum(len(x) for x in groups)
    if g < 2 or n_total <= g:
        return None
    grand = sum(sum(x) for x in groups) / n_total
    ssb = sum(len(x) * (sum(x) / len(x) - grand) ** 2 for x in groups)
    ssw = sum(sum((v - sum(x) / len(x)) ** 2 for v in x) for x in groups)
    msb = ssb / (g - 1)
    msw = ssw / (n_total - g)
    n0 = (n_total - sum(len(x) ** 2 for x in groups) / n_total) / (g - 1)
    denom = msb + (n0 - 1.0) * msw
    if denom <= 0:
        return None
    return min(1.0, max(0.0, (msb - msw) / denom))


def design_effect(groups: Sequence[Sequence[float]]) -> tuple[float, float | None]:
    """Kish design effect (floored at 1) and the ICC it used (None when undefined → DEFF = 1)."""
    sizes = [len(x) for x in groups if len(x) > 0]
    n_total = sum(sizes)
    if n_total == 0:
        return (1.0, None)
    icc = icc_anova(groups)
    if icc is None:
        return (1.0, None)
    m = sum(s * s for s in sizes) / n_total
    return (max(1.0, 1.0 + (m - 1.0) * icc), icc)


def clustered_proportion(groups: Sequence[Sequence[int]], z: float = Z95) -> dict:
    """A proportion of 0/1 outcomes grouped by cluster, with plain and design-effect-adjusted Wilson
    intervals. `groups` holds one list of outcomes per cluster (template)."""
    k = sum(sum(x) for x in groups)
    n = sum(len(x) for x in groups)
    deff, icc = design_effect(groups)
    lo, hi = wilson(k, n, z)
    elo, ehi = wilson(k / deff, n / deff, z) if n else (0.0, 1.0)
    return {
        "k": k,
        "n": n,
        "p": (k / n) if n else None,
        "wilson": [lo, hi],
        "clusters": sum(1 for x in groups if len(x) > 0),
        "icc": icc,
        "deff": deff,
        "n_eff": n / deff,
        "wilson_eff": [elo, ehi],
    }


def min_n_zero_errors(target_lb: float, z: float = Z95) -> int:
    """Smallest n with Wilson lower bound of n/n at least `target_lb` (35 for 0.90 at 95 %)."""
    n = 1
    while wilson(n, n, z)[0] < target_lb:
        n += 1
        if n > 1_000_000:
            raise ValueError("unreachable target")
    return n


def max_errors_for_lb(n: int, target_lb: float, z: float = Z95) -> int | None:
    """Largest number of errors e with Wilson lower bound of (n - e)/n at least `target_lb`; None if
    even zero errors do not reach it."""
    best = None
    for e in range(n + 1):
        if wilson(n - e, n, z)[0] >= target_lb:
            best = e
        else:
            break
    return best


# ---------------------------------------------------------------------------------------------
# Binomial power


def binom_pmf(k: int, n: int, p: float) -> float:
    if p <= 0.0:
        return 1.0 if k == 0 else 0.0
    if p >= 1.0:
        return 1.0 if k == n else 0.0
    log = (
        math.lgamma(n + 1)
        - math.lgamma(k + 1)
        - math.lgamma(n - k + 1)
        + k * math.log(p)
        + (n - k) * math.log1p(-p)
    )
    return math.exp(log)


def power(n: int, p_true: float, passes: Callable[[int, int], bool]) -> float:
    """P(criterion passes) when the number of successes is Binomial(n, p_true)."""
    return sum(binom_pmf(k, n, p_true) for k in range(n + 1) if passes(k, n))


def lb_at_least(target: float, z: float = Z95) -> Callable[[int, int], bool]:
    return lambda k, n: n > 0 and wilson(k, n, z)[0] >= target


def point_at_least(target: float) -> Callable[[int, int], bool]:
    return lambda k, n: n > 0 and k / n >= target


# ---------------------------------------------------------------------------------------------
# Agreement


def cohen_kappa(a: Sequence[Hashable], b: Sequence[Hashable]) -> dict:
    """Cohen's kappa of two raters' labels on the same items (equal length, no missing values).

    For binary labels (exactly the categories {True, False} or two values) also PABAK and the
    specific agreements. kappa is None when chance agreement is 1 (every label identical)."""
    if len(a) != len(b):
        raise ValueError("cohen_kappa: the two label lists differ in length")
    n = len(a)
    if n == 0:
        return {"n": 0, "kappa": None, "p_o": None, "p_e": None}
    cats = sorted(set(a) | set(b), key=repr)
    p_o = sum(1 for x, y in zip(a, b) if x == y) / n
    pa = {c: sum(1 for x in a if x == c) / n for c in cats}
    pb = {c: sum(1 for y in b if y == c) / n for c in cats}
    p_e = sum(pa[c] * pb[c] for c in cats)
    kappa = None if p_e >= 1.0 else (p_o - p_e) / (1.0 - p_e)
    out = {"n": n, "kappa": kappa, "p_o": p_o, "p_e": p_e, "categories": [repr(c) for c in cats]}
    if set(cats) <= {True, False}:
        both_yes = sum(1 for x, y in zip(a, b) if x and y)
        both_no = sum(1 for x, y in zip(a, b) if (not x) and (not y))
        a_yes = sum(1 for x in a if x)
        b_yes = sum(1 for y in b if y)
        out["pabak"] = 2.0 * p_o - 1.0
        out["positive_agreement"] = (2 * both_yes / (a_yes + b_yes)) if (a_yes + b_yes) else None
        a_no, b_no = n - a_yes, n - b_yes
        out["negative_agreement"] = (2 * both_no / (a_no + b_no)) if (a_no + b_no) else None
        out["prevalence_index"] = (both_yes - both_no) / n
        out["bias_index"] = (a_yes - b_yes) / n
    return out


# ---------------------------------------------------------------------------------------------
# Cluster bootstrap


def cluster_bootstrap(
    clusters: dict[str, list],
    statistic: Callable[[list], float | None],
    *,
    resamples: int = 2000,
    seed: int,
    level: float = 0.95,
) -> dict:
    """Percentile interval of `statistic` over `resamples` resamples of whole clusters (with
    replacement). `clusters` maps a cluster id to its list of units; `statistic` receives the
    concatenated units of one resample. Resamples where the statistic is undefined are counted and
    left out. Deterministic for a given seed and cluster order (sorted by id)."""
    keys = sorted(clusters)
    if not keys:
        return {"resamples": 0, "undefined": 0, "interval": None}
    rng = random.Random(seed)
    values = []
    undefined = 0
    for _ in range(resamples):
        units: list = []
        for _k in keys:
            units.extend(clusters[keys[rng.randrange(len(keys))]])
        v = statistic(units)
        if v is None:
            undefined += 1
        else:
            values.append(v)
    if not values:
        return {"resamples": resamples, "undefined": undefined, "interval": None}
    values.sort()
    alpha = (1.0 - level) / 2.0

    def q(p: float) -> float:
        idx = p * (len(values) - 1)
        lo = math.floor(idx)
        hi = math.ceil(idx)
        return values[lo] + (values[hi] - values[lo]) * (idx - lo)

    return {"resamples": resamples, "undefined": undefined, "interval": [q(alpha), q(1.0 - alpha)]}


def mean(xs: Iterable[float]) -> float | None:
    xs = list(xs)
    return sum(xs) / len(xs) if xs else None
