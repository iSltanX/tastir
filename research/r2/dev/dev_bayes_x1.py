"""Development analysis for F-5 on the archived X1 design (and X2's sizes). EXPLORATORY: the design
has seen X1 and X2. Nothing here decides F-5.

In order:
 1. Re-draws X1's samples with X1's seed and order of random draws, re-runs Study B's factor on them,
    and checks every acceptance count and median against the archived x1_scale_realism.json.
 2. On the same samples: the rounding-aware factor (tastir_r2.bayes, default parameters fixed before
    this run: sigma 0.12 px, cells on whole px then half px, pi 0.1, ratio 1.05-1.70, accept at
    log10 BF >= 1). Recall on modular scales by n and noise regime; acceptance on random sets;
    acceptance on published design-system ramps (only the mod*_int and mod1.25_exact ramps are
    geometric; acceptance on the others is a false positive for a *scale* proposal).
 3. Threshold-free comparison on the regime that motivated F-5 (whole-px rounding): recall of each
    factor at the threshold where it accepts at most 2 % of random integer sets (the P3.3 bar).
 4. Sensitivity of the new factor to sigma and to the rounding grids.
 5. X2's 50 pages: scale acceptance, old vs new (no ground truth: counts only); and the linear
    variant (type step) on X2 and on the published ramps.

Run:  $PY research/r2/dev/dev_bayes_x1.py      (several minutes; 6 processes)
Output: research/r2/results/dev/bayes_x1.json
"""
from __future__ import annotations

import itertools
import json
import math
import os
import random
import statistics as st
import sys
from multiprocessing import get_context
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))
sys.path.insert(0, str(HERE.parent))
import archive  # noqa: E402
import numpy as np  # noqa: E402
from tastir_r2 import bayes  # noqa: E402
from tastir_r2 import lattice_b as B  # noqa: E402

LABEL = 'exploratory, on data the design has seen (X1 design, X2 archive); not a test of F-5'
X1_SEED = 20270101
ACCEPT = bayes.ACCEPT_LOG10_BF
PROCS = int(os.environ.get('R2_PROCS', '6'))

# X1's published ramps, verbatim (archive/final-review/experiments/independent/x1_scale_realism.py)
SYSTEMS = {
    'tailwind': [12, 14, 16, 18, 20, 24, 30, 36, 48, 60, 72, 96, 128],
    'material3': [11, 12, 14, 16, 22, 24, 28, 32, 36, 45, 57],
    'bootstrap5': [14, 16, 20, 24, 28, 32, 40],
    'apple_hig_ios': [11, 12, 13, 15, 16, 17, 20, 22, 28, 34],
    'carbon': [12, 14, 16, 18, 20, 24, 28, 32, 36, 42, 48, 54, 60],
    'primer': [12, 14, 16, 20, 32, 40],
    'classic_pt': [8, 9, 10, 11, 12, 14, 16, 18, 21, 24, 36, 48, 60, 72],
    'mod1.25_int': [round(16 * 1.25 ** k) for k in range(-2, 6)],
    'mod1.333_int': [round(16 * (4 / 3) ** k) for k in range(-2, 5)],
    'mod1.2_int': [round(16 * 1.2 ** k) for k in range(-2, 7)],
    'mod1.5_int': [round(16 * 1.5 ** k) for k in range(-1, 5)],
    'mod1.25_exact': [16 * 1.25 ** k for k in range(-2, 6)],
}
TRUTH = {'mod1.25_int': 1.25, 'mod1.333_int': 4 / 3, 'mod1.2_int': 1.2, 'mod1.5_int': 1.5, 'mod1.25_exact': 1.25}

ALL_VARIANTS = {   # new factor: default first; the sensitivity grid was fixed before the first run
    'new': dict(),
    'new_sigma0.06': dict(abs_sigma_px=0.06),
    'new_sigma0.25': dict(abs_sigma_px=0.25),
    'new_grid1': dict(rounding=(1.0,)),
    # Second run (added after the first run showed the pure cell model losing precise integers):
    # a value on a grid is rounded with probability 0.5 and exact otherwise. The rule that decides
    # between it and the pure cell model was written down before this run (DEV-ANALYSIS.md, 2.3).
    'new_mix0.5': dict(rounding_mix=0.5),
}
# Run 1 (results/dev/bayes_x1.json): new, new_sigma0.06, new_sigma0.25, new_grid1.
# Run 2 (results/dev/bayes_x1_mix.json): R2_VARIANTS=new,new_mix0.5 R2_OUT=bayes_x1_mix.json
_sel = os.environ.get('R2_VARIANTS', 'new,new_sigma0.06,new_sigma0.25,new_grid1').split(',')
VARIANTS = {k: ALL_VARIANTS[k] for k in _sel}
OUT_NAME = os.environ.get('R2_OUT', 'bayes_x1.json')


def draw_x1():
    """X1's samples in X1's order of random draws (design-system subsets, regimes, sensitivity)."""
    rng = random.Random(X1_SEED)
    subsets = {}
    for name, ramp in SYSTEMS.items():
        combos = list(itertools.combinations(ramp, 5)); rng.shuffle(combos)
        subsets[name] = [list(c) for c in combos[:150]]

    def gen(kind, n, noise):
        base = rng.choice((12, 14, 16, 18)); r = rng.choice((1.125, 1.2, 1.25, 4 / 3, 1.5))
        if kind == 'modular': v = [base * r ** k for k in range(n)]
        elif kind == 'random_cont': v = sorted(rng.uniform(12, 50) for _ in range(n)); r = None
        elif kind == 'random_int': v = sorted(rng.sample(range(10, 73), n)); r = None
        if noise == 'round': v = [float(round(x)) for x in v]
        elif noise == 'half': v = [round(x * 2) / 2 for x in v]
        elif noise != 'int': v = [round(x + rng.gauss(0, noise), 2) for x in v]
        return r, v

    regimes = []
    for n in (3, 4, 5, 7):
        for noise in (0.0, 0.12, 0.3, 'half', 'round'):
            for _ in range(120):
                t, v = gen('modular', n, noise); regimes.append(((n, str(noise), 'modular'), t, v))
        for _ in range(120):
            t, v = gen('random_cont', n, 0.0); regimes.append(((n, '-', 'random_cont'), t, v))
        for _ in range(120):
            t, v = gen('random_int', n, 'int'); regimes.append(((n, '-', 'random_int'), t, v))
    return subsets, regimes


def job(args):
    """(tag, values) -> log10 BF and MAP ratio for the old factor and every new variant."""
    tag, v, which = args
    out = {}
    if 'old' in which:
        r = B.type_scale(v); out['old'] = (float(r['log10_bf']), float(r['ratio_map']))
    for name, kw in ALL_VARIANTS.items():
        if name in which:
            r = bayes.type_scale(v, **kw); out[name] = (float(r['log10_bf']), float(r['ratio_map']))
    if 'step' in which:
        r = bayes.type_step(v); out['step'] = (float(r['log10_bf']), float(r['p_map']))
    return tag, out


def wilson(k, n, z=1.959964):
    if n == 0:
        return (None, None)
    p = k / n; d = 1 + z * z / n; c = p + z * z / (2 * n); h = z * math.sqrt(p * (1 - p) / n + z * z / (4 * n * n))
    return (round((c - h) / d, 4), round((c + h) / d, 4))


def recall_at_fp(pos, neg, fp_max=0.02):
    """Recall on `pos` at the lowest threshold that accepts at most fp_max of `neg` (ties count)."""
    negs = sorted(neg, reverse=True)
    allowed = math.floor(fp_max * len(negs))
    thr = negs[allowed] if allowed < len(negs) else -math.inf      # accept strictly above this
    return dict(threshold=round(thr, 4), fp=sum(x > thr for x in neg) / len(neg),
                recall=sum(x > thr for x in pos) / len(pos))


def auc(pos, neg):
    s = 0.0
    for a in pos:
        for b in neg:
            s += 1.0 if a > b else 0.5 if a == b else 0.0
    return s / (len(pos) * len(neg))


def main() -> int:
    subsets, regimes = draw_x1()
    all_methods = ['old'] + list(VARIANTS)
    jobs = []
    for i, (key, t, v) in enumerate(regimes):
        jobs.append((('reg', i), v, all_methods))
    for name, subs in subsets.items():
        jobs.append((('sys_full', name), SYSTEMS[name], all_methods + ['step']))
        for j, v in enumerate(subs):
            jobs.append((('sys_sub', name, j), v, all_methods))
    x2 = json.load(open(archive.fr_experiments() / 'independent/results/x2_analysis.json'))['pages']
    for r in x2:
        if len(r['sizes']) >= 3:
            jobs.append((('x2', r['site']), r['sizes'], all_methods + ['step']))

    with get_context('spawn').Pool(PROCS) as pool:
        res = dict(pool.map(job, jobs, chunksize=4))

    out = dict(label=LABEL,
               inputs=archive.provenance(archive.fr_experiments() / 'independent/x1_scale_realism.py',
                                         archive.fr_experiments() / 'independent/results/x1_scale_realism.json',
                                         archive.fr_experiments() / 'independent/results/x2_analysis.json'),
               params=dict(accept_log10_bf=ACCEPT, x1_seed=X1_SEED, variants={k: v for k, v in VARIANTS.items()},
                           new_defaults=dict(abs_sigma_px=0.12, rounding=list(bayes.DEFAULT_ROUNDING), pi=0.1,
                                             ratio_range=[1.05, 1.70])))

    # 1. reproduce X1's regime table with the old factor on the re-drawn samples
    arch = json.load(open(archive.fr_experiments() / 'independent/results/x1_scale_realism.json'))
    tab = {}
    for i, (key, t, v) in enumerate(regimes):
        k = '|'.join(map(str, key))
        s = tab.setdefault(k, dict(n=0, truth=[], **{m: [] for m in all_methods}))
        s['n'] += 1; s['truth'].append(t)
        for m in all_methods:
            s[m].append(res[('reg', i)][m])
    mism = []
    for k, s in tab.items():
        a = arch['regimes'][k]
        acc = sum(bf >= ACCEPT for bf, _ in s['old'])
        ok = sum(bool(t) and bf >= ACCEPT and abs(r - t) < 0.02 for (bf, r), t in zip(s['old'], s['truth']))
        med = round(float(np.median([bf for bf, _ in s['old']])), 2)
        if (acc, ok, med) != (a['bf_acc'], a['bf_ok'], a['bf_median']):
            mism.append(dict(regime=k, fresh=(acc, ok, med), archived=(a['bf_acc'], a['bf_ok'], a['bf_median'])))
    out['reproduce_x1_regimes'] = dict(cells=len(tab), mismatches=mism)

    # 2. regimes: old vs new (accepted with the right ratio for modular; any acceptance for random)
    reg = {}
    for k, s in tab.items():
        row = {}
        for m in all_methods:
            acc = sum(bf >= ACCEPT for bf, _ in s[m])
            ok = sum(bool(t) and bf >= ACCEPT and abs(r - t) < 0.02 for (bf, r), t in zip(s[m], s['truth']))
            row[m] = dict(acc=acc, ok=ok, median=round(float(np.median([bf for bf, _ in s[m]])), 2),
                          acc_wilson95=wilson(acc, s['n']))
        reg[k] = dict(n=s['n'], **row)
    out['regimes'] = reg

    # 3. threshold-free: modular rounded to whole px vs random integer sets, per n; and pooled
    thr = {}
    for n in (3, 4, 5, 7):
        pos_key, neg_key = f'{n}|round|modular', f'{n}|-|random_int'
        row = {}
        for m in all_methods:
            # recall counts only acceptances with the right ratio
            pos = [bf if abs(r - t) < 0.02 else -math.inf for (bf, r), t in zip(tab[pos_key][m], tab[pos_key]['truth'])]
            neg = [bf for bf, _ in tab[neg_key][m]]
            row[m] = dict(auc=round(auc(pos, neg), 4), at_fp2=recall_at_fp(pos, neg))
        thr[str(n)] = row
    out['round_vs_random_int'] = thr

    # 4. design systems: full ramps and 5-subsets
    ds = {}
    for name in SYSTEMS:
        full = res[('sys_full', name)]
        sub = [res[('sys_sub', name, j)] for j in range(len(subsets[name]))]
        t = TRUTH.get(name)
        d = dict(geometric=t is not None, n_subsets=len(sub),
                 full={m: dict(bf=round(full[m][0], 3), ratio=round(full[m][1], 3)) for m in full})
        for m in all_methods:
            d[f'subsets_acc_{m}'] = sum(x[m][0] >= ACCEPT for x in sub)
            if t:
                d[f'subsets_ok_{m}'] = sum(x[m][0] >= ACCEPT and abs(x[m][1] - t) < 0.02 for x in sub)
        ds[name] = d
    non_geo = [n for n in SYSTEMS if n not in TRUTH]
    geo_int = [n for n in TRUTH if n.endswith('_int')]
    out['design_systems'] = ds
    out['design_systems_summary'] = {
        m: dict(non_geometric_subsets_accepted=sum(ds[n][f'subsets_acc_{m}'] for n in non_geo),
                non_geometric_subsets=sum(ds[n]['n_subsets'] for n in non_geo),
                non_geometric_full_accepted=sum(ds[n]['full'][m]['bf'] >= ACCEPT for n in non_geo),
                rounded_geometric_subsets_ok=sum(ds[n][f'subsets_ok_{m}'] for n in geo_int),
                rounded_geometric_subsets=sum(ds[n]['n_subsets'] for n in geo_int))
        for m in all_methods}
    for m, s in out['design_systems_summary'].items():
        s['non_geometric_acc_wilson95'] = wilson(s['non_geometric_subsets_accepted'], s['non_geometric_subsets'])

    # 5. X2 pages (no ground truth)
    x2r = {site: r for (tag, site), r in ((k, v) for k, v in res.items() if k[0] == 'x2')}
    out['x2_pages'] = dict(pages=len(x2r),
                           old_acc=sum(r['old'][0] >= ACCEPT for r in x2r.values()),
                           acc={m: sum(r[m][0] >= ACCEPT for r in x2r.values()) for m in all_methods},
                           step_acc=sum(r['step'][0] >= ACCEPT for r in x2r.values()),
                           accepted={site: {m: [round(r[m][0], 2), round(r[m][1], 3)] for m in r}
                                     for site, r in x2r.items() if any(r[m][0] >= ACCEPT for m in r)})
    out['run'] = dict(variants=list(VARIANTS), out=OUT_NAME)
    archive.write_json(archive.R2 / 'results/dev' / OUT_NAME, out)

    print(LABEL)
    print('X1 reproduction (old factor, re-drawn samples):', 'mismatches', mism or 'none', 'of', len(tab), 'cells')
    print(f"{'regime':22} " + ' '.join(f'{m:>14}' for m in all_methods))
    for k in reg:
        print(f'{k:22} ' + ' '.join(f"{reg[k][m]['ok' if 'modular' in k else 'acc']:>14}" for m in all_methods))
    print('round vs random_int, recall at FP<=2% (AUC):')
    for n, row in thr.items():
        print(f'  n={n} ' + '  '.join(f"{m}={row[m]['at_fp2']['recall']:.3f}({row[m]['auc']:.3f})" for m in all_methods))
    print('design systems:', json.dumps(out['design_systems_summary']))
    print('X2 pages:', {k: v for k, v in out['x2_pages'].items() if k != 'accepted'})
    return 0 if not mism else 1


if __name__ == '__main__':
    raise SystemExit(main())
