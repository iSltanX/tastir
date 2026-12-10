"""Development analysis for F-4 on the archived X2 capture. EXPLORATORY: X2 was seen by the design.

Labels in every output: "exploratory, on data the design has seen". Nothing here decides F-4.

What it does, in order:
 1. Re-derives X2's own alignment numbers with Study B's detector (lattice_b, verbatim copy) on the
    same jittered samples X2 drew (same seed, same order of random draws), and checks them page by
    page against the archived x2_analysis.json.
 2. On those very samples, runs the factorial  null {uniform, local} x control {NFA eps=1 per page,
    BH within page, BH across pages, BY across pages}  and counts false lines per page (every line
    found on a jittered page is false by construction: jitter destroys exact alignment).
 3. Sensitivity (fresh seeds): jitter half-widths 4, 8, 16 px; local window scales.
 4. Simulation (labelled as such): plant one exact line of k members on a jittered page; recall.
 5. Real (unjittered) pages: how many lines each method reports, and overlap with the old method.
 6. The RTL mirror of every real page: every method must give the same lines (checked, not assumed).
 7. The Arabic pages of X2 (4 of 50) reported apart.

Run:  $PY research/r2/dev/dev_nfa_x2.py      (about a minute)
Output: research/r2/results/dev/nfa_x2.json
"""
from __future__ import annotations

import json
import math
import random
import statistics as st
import sys
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))
sys.path.insert(0, str(HERE.parent))
import archive  # noqa: E402
import numpy as np  # noqa: E402
from tastir_r2 import edges, nfa  # noqa: E402
from tastir_r2 import lattice_b as B  # noqa: E402

LABEL = 'exploratory, on data the design has seen (X2 archive); not a test of F-4'
TOL = 0.5
Q = 0.05
X2_SEED = 20270102            # X2's own seed (x2_analyze.py)
R2_SEED = 20261210            # this analysis' seed for fresh samples
SCALES = nfa.DEFAULT_SCALES
ARABIC = {'ar.wikipedia.org/wiki/طباعة', 'www.aljazeera.net', 'mawdoo3.com', 'www.bbc.com/arabic'}

# controls: NFA eps=1 per page; BH within page and across pages at q = 0.05 (first run) and at
# q = 0.02 (added in the second run: the level P3.3's 2 % bar implies, not a value read off the data);
# BY across pages at 0.05
CONTROLS = {'nfa': None, 'bh_page': 0.05, 'bh_all': 0.05, 'by_all': 0.05, 'bh_page_q02': 0.02, 'bh_all_q02': 0.02}
METHODS = [(null, ctl) for null in ('uniform', 'local') for ctl in CONTROLS]


def load_pages():
    src = archive.fr_experiments() / 'independent/results/x2_pages.json'
    pages = [p for p in json.load(open(src))['pages'] if p.get('ok') and len(p['rows']) >= 20]
    out = []
    for p in pages:
        W = p['w']
        se = edges.start_edges(p['rows'], W)
        out.append(dict(site=p['site'], W=W, idx=[i for i, _ in se], xs=[e for _, e in se], rows=p['rows'],
                        rtl_rows=sum(r.get('dir') == 'rtl' for r in p['rows'])))
    return src, out


def x2_samples(pages):
    """X2's jittered samples, drawn in X2's exact order (alignment nulls, then the grid null)."""
    rng = random.Random(X2_SEED)
    samples = []
    for p in pages:
        xs = p['xs']
        reps = [[x + rng.uniform(-8, 8) for x in xs] for _ in range(20)]
        if len({round(x) for x in xs}) >= 4:          # X2's grid null consumes one draw per edge
            for x in xs:
                rng.uniform(-8, 8)
        samples.append(reps)
    return samples


def detect(pages_xs, W_list, null, ctl, scales=SCALES):
    """Lines per page for one method on a list of pages.

    The extent is [0, W] for a real page. Jitter can push an edge up to 8 px outside it; clipping
    would pile those edges onto 0 or W and manufacture alignments, so the extent is widened to the
    sample's own range instead (for the uniform null this lowers 2 tol / W by at most 16 / W).
    """
    tests, ns = [], []
    for xs, W in zip(pages_xs, W_list):
        x = np.asarray(xs, float)
        ext = (min(0.0, float(x.min())), max(float(W), float(x.max())))
        tests.append(nfa.tests(x, ext, TOL, null, scales))
        ns.append(len(x))
    q = CONTROLS[ctl]
    if ctl == 'nfa':
        return [nfa.select_lines([t for t in ts if n * t.p < 1.0]) for ts, n in zip(tests, ns)]
    if ctl.startswith('bh_page'):
        return [nfa.lines_fdr([ts], [n], q)[0] for ts, n in zip(tests, ns)]
    if ctl.startswith('bh_all'):
        return nfa.lines_fdr(tests, ns, q, 'bh')
    if ctl == 'by_all':
        return nfa.lines_fdr(tests, ns, q, 'by')
    raise ValueError(ctl)


def summarise(counts_per_page):
    """counts_per_page: list over pages of a list over replicates of false-line counts."""
    means = [st.mean(c) for c in counts_per_page]
    return dict(mean_per_page=round(st.mean(means), 4), median_per_page=round(st.median(means), 4),
                max_page_mean=round(max(means), 3), pages_mean_ge1=sum(m >= 1 for m in means),
                frac_page_reps_with_any=round(sum(sum(1 for v in c if v > 0) for c in counts_per_page)
                                              / sum(len(c) for c in counts_per_page), 4))


def null_study(pages, reps_per_page, scales=SCALES):
    """False lines per page for every method on given jittered replicates."""
    W = [p['W'] for p in pages]
    n_rep = len(reps_per_page[0])
    out = {}
    for null, ctl in METHODS:
        counts = [[0] * n_rep for _ in pages]
        for r in range(n_rep):
            lines = detect([reps_per_page[i][r] for i in range(len(pages))], W, null, ctl, scales)
            for i, ls in enumerate(lines):
                counts[i][r] = len(ls)
        out[f'{null}/{ctl}'] = dict(all=summarise(counts),
                                    arabic=summarise([c for c, p in zip(counts, pages) if p['site'] in ARABIC]),
                                    latin=summarise([c for c, p in zip(counts, pages) if p['site'] not in ARABIC]),
                                    per_page=[round(st.mean(c), 3) for c in counts])
    return out


def jitter(pages, width, n_rep, seed):
    rng = random.Random(seed)
    return [[[x + rng.uniform(-width, width) for x in p['xs']] for _ in range(n_rep)] for p in pages]


def plant(pages, base_reps, ks, n_trials, seed):
    """Simulation: one exact line of k members planted on a jittered page; recall per method."""
    rng = random.Random(seed)
    res = {}
    for k in ks:
        hits = {f'{n}/{c}': 0 for n, c in METHODS}; other = {f'{n}/{c}': 0 for n, c in METHODS}; trials = 0
        for t in range(n_trials):
            batch_xs, planted = [], []
            for i, p in enumerate(pages):
                xs = list(base_reps[i][t % len(base_reps[i])])
                if len(xs) < k + 1:
                    batch_xs.append(xs); planted.append(None); continue
                members = rng.sample(range(len(xs)), k)
                anchor = rng.choice([j for j in range(len(xs)) if j not in members])
                c = xs[anchor]
                for j in members:
                    xs[j] = c
                batch_xs.append(xs); planted.append(frozenset(members))
            W = [p['W'] for p in pages]
            for n_, c_ in METHODS:
                lines = detect(batch_xs, W, n_, c_)
                for ls, pm in zip(lines, planted):
                    if pm is None:
                        continue
                    found = any(len(l.members & pm) / len(l.members | pm) >= 0.5 for l in ls)
                    hits[f'{n_}/{c_}'] += found
                    other[f'{n_}/{c_}'] += sum(1 for l in ls if len(l.members & pm) / len(l.members | pm) < 0.5)
            trials += sum(pm is not None for pm in planted)
        res[str(k)] = dict(trials=trials, recall={m: round(h / trials, 4) for m, h in hits.items()},
                           other_lines_per_page={m: round(o / trials, 4) for m, o in other.items()})
    return res


def main() -> int:
    src, pages = load_pages()
    out = dict(label=LABEL, inputs=archive.provenance(src, archive.fr_experiments() / 'independent/results/x2_analysis.json'),
               params=dict(tol=TOL, q=Q, scales=list(SCALES), x2_seed=X2_SEED, r2_seed=R2_SEED,
                           min_members=nfa.MIN_MEMBERS, arabic_pages=sorted(ARABIC)),
               n_pages=len(pages))

    # 1. X2's own numbers, re-derived with Study B's detector, compared page by page with the archive
    archived = {r['site']: r for r in json.load(open(archive.fr_experiments() / 'independent/results/x2_analysis.json'))['pages']}
    samples = x2_samples(pages)
    mism = []
    for p, reps in zip(pages, samples):
        real = len(B.meaningful_alignments(p['xs'], p['W'], TOL))
        null_mean = st.mean(len(B.meaningful_alignments(j, p['W'], TOL)) for j in reps)
        a = archived[p['site']]
        if real != a['align_real'] or abs(null_mean - a['align_clustered_null_mean']) > 1e-12:
            mism.append(p['site'])
    out['reproduce_x2'] = dict(
        pages_checked=len(pages), mismatches=mism,
        align_clustered_null_mean_archived=round(st.mean(r['align_clustered_null_mean'] for r in archived.values()), 4),
        study_b_on_x2_samples=summarise([[len(B.meaningful_alignments(j, p['W'], TOL)) for j in reps]
                                         for p, reps in zip(pages, samples)]))

    # 2. the factorial on X2's own jittered samples
    out['null_x2_samples'] = null_study(pages, samples)

    # 3. sensitivity: fresh jitter of 4, 8, 16 px; local scales
    out['null_fresh'] = {str(w): null_study(pages, jitter(pages, w, 20, R2_SEED + w))
                         for w in (4, 8, 16)}
    for v in out['null_fresh'].values():
        for m in v.values():
            m.pop('per_page')
    sens = {}
    for scales in ((8.0, 16.0, 32.0), (16.0, 32.0, 64.0), (32.0, 64.0, 128.0), (16.0,), (64.0,)):
        s = null_study(pages, samples, scales)
        sens['/'.join(str(int(h)) for h in scales)] = {m: v['all']['mean_per_page'] for m, v in s.items() if m.startswith('local')}
    out['scales_sensitivity_x2_samples'] = sens

    # 4. simulation: planted lines
    out['simulation_planted'] = dict(note='simulation: one exact line planted on a jittered page (X2 samples)',
                                     result=plant(pages, samples, (3, 4, 6, 10), 20, R2_SEED + 1))

    # 5. real pages
    real = {}
    W = [p['W'] for p in pages]
    old_lines = [B.meaningful_alignments(p['xs'], p['W'], TOL) for p in pages]
    for n_, c_ in METHODS:
        lines = detect([p['xs'] for p in pages], W, n_, c_)
        overlap = 0; old_total = 0
        for ls, ol, p in zip(lines, old_lines, pages):
            old_sets = [frozenset(p['idx'][j] for j in m) for _, m, _ in ol]
            new_sets = [frozenset(p['idx'][j] for j in l.members) for l in ls]
            old_total += len(old_sets)
            overlap += sum(1 for o in old_sets if any(len(o & s) / len(o | s) >= 0.5 for s in new_sets))
        counts = [len(ls) for ls in lines]
        real[f'{n_}/{c_}'] = dict(lines_total=sum(counts), lines_median=st.median(counts),
                                  old_lines_kept=overlap, old_lines_total=old_total,
                                  arabic_lines=[c for c, p in zip(counts, pages) if p['site'] in ARABIC])
    out['real_pages'] = real

    # 6. RTL mirror of every real page: identical member sets for every method
    mirror_diff = {}
    for n_, c_ in METHODS:
        a = detect([p['xs'] for p in pages], W, n_, c_)
        mx = []
        for p in pages:
            mr = edges.mirror_rows(p['rows'], p['W'])
            se = edges.start_edges(mr, p['W'])
            assert [i for i, _ in se] == p['idx']
            mx.append([e for _, e in se])
        b = detect(mx, W, n_, c_)
        mirror_diff[f'{n_}/{c_}'] = sum(sorted(sorted(l.members) for l in la) != sorted(sorted(l.members) for l in lb)
                                         for la, lb in zip(a, b))
    out['mirror_pages_with_different_lines'] = mirror_diff

    out['arabic_rows'] = {p['site']: dict(rows=len(p['rows']), rtl_rows=p['rtl_rows']) for p in pages if p['site'] in ARABIC}
    archive.write_json(archive.R2 / 'results/dev/nfa_x2.json', out)

    print(LABEL)
    print('X2 reproduction mismatches:', mism or 'none', '| archived null mean', out['reproduce_x2']['align_clustered_null_mean_archived'])
    print(f"{'method':18} {'false/page (X2 samples)':>24} {'j4':>7} {'j8 fresh':>9} {'j16':>7} {'real lines':>11} {'old kept':>9}")
    for n_, c_ in METHODS:
        m = f'{n_}/{c_}'
        print(f"{m:18} {out['null_x2_samples'][m]['all']['mean_per_page']:>24} "
              f"{out['null_fresh']['4'][m]['all']['mean_per_page']:>7} {out['null_fresh']['8'][m]['all']['mean_per_page']:>9} "
              f"{out['null_fresh']['16'][m]['all']['mean_per_page']:>7} {real[m]['lines_total']:>11} "
              f"{real[m]['old_lines_kept']:>5}/{real[m]['old_lines_total']}")
    print('planted recall:', json.dumps({k: v['recall'] for k, v in out['simulation_planted']['result'].items()}, indent=0))
    print('scales sensitivity:', json.dumps(sens))
    print('mirror differences:', mirror_diff)
    return 0 if not mism and not any(mirror_diff.values()) else 1


if __name__ == '__main__':
    raise SystemExit(main())
