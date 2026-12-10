"""The power and sample-size tables of PREREGISTRATION §9, computed (not typed): exact binomial
probabilities of each criterion passing for a range of true values and sample sizes."""

from __future__ import annotations

from . import stats

PREC_NS = (35, 50, 75, 100, 150, 200, 300)
PREC_TRUE = (0.90, 0.93, 0.95, 0.97, 0.99)
REC_NS = (32, 40, 64, 80, 100, 128)
REC_TRUE = (0.60, 0.65, 0.70, 0.75, 0.80, 0.85)


def tables() -> dict:
    lb = stats.lb_at_least(0.90)
    pt = stats.point_at_least(0.90)
    rc = stats.point_at_least(0.70)
    return {
        "n_min_zero_errors_lb_090": stats.min_n_zero_errors(0.90),
        "max_errors_for_lb_090": {n: stats.max_errors_for_lb(n, 0.90) for n in PREC_NS},
        "wilson_lb_at_point_090": {n: stats.wilson(round(0.9 * n), n)[0] for n in PREC_NS},
        "power_precision_lb": {p: {n: stats.power(n, p, lb) for n in PREC_NS} for p in PREC_TRUE},
        "power_precision_point": {p: {n: stats.power(n, p, pt) for n in PREC_NS} for p in PREC_TRUE},
        "power_recall_point": {p: {n: stats.power(n, p, rc) for n in REC_NS} for p in REC_TRUE},
        "deff_examples": {f"m={m},icc={icc}": 1 + (m - 1) * icc for m in (4, 8, 12) for icc in (0.02, 0.05, 0.10)},
    }


def _row(label, values, fmt="{:.2f}"):
    return "| " + label + " | " + " | ".join(fmt.format(v) for v in values) + " |"


def markdown() -> str:
    t = tables()
    out = ["**أ. أقل حجم:** حد Wilson الأدنى لـ n/n يبلغ 0.90 عند n = "
           f"{t['n_min_zero_errors_lb_090']}.", "",
           "**ب. أكثر عدد أخطاء يُبقي الحد الأدنى ≥ 0.90، والحد الأدنى عند دقة نقطية 0.90:**", "",
           "| n | " + " | ".join(str(n) for n in PREC_NS) + " |", "|---|" + "---|" * len(PREC_NS),
           "| أقصى أخطاء | " + " | ".join(str(t["max_errors_for_lb_090"][n]) for n in PREC_NS) + " |",
           _row("حد Wilson عند 0.90", [t["wilson_lb_at_point_090"][n] for n in PREC_NS], "{:.3f}"), "",
           "**ج. قوة معيار الدقة (حد Wilson الأدنى ≥ 0.90)، باحتمال النجاح لكل دقة حقيقية وعدد إنذارات:**", "",
           "| الدقة الحقيقية \\ n | " + " | ".join(str(n) for n in PREC_NS) + " |", "|---|" + "---|" * len(PREC_NS)]
    for p in PREC_TRUE:
        out.append(_row(f"{p:.2f}", [t["power_precision_lb"][p][n] for n in PREC_NS]))
    out += ["", "**د. للمقارنة: القراءة الحرفية (الدقة النقطية ≥ 0.90) بالأعداد نفسها:**", "",
            "| الدقة الحقيقية \\ n | " + " | ".join(str(n) for n in PREC_NS) + " |", "|---|" + "---|" * len(PREC_NS)]
    for p in PREC_TRUE:
        out.append(_row(f"{p:.2f}", [t["power_precision_point"][p][n] for n in PREC_NS]))
    out += ["", "**هـ. قوة معيار الاسترجاع (التقدير النقطي ≥ 0.70) بعدد العيوب المزروعة الصالحة:**", "",
            "| الاسترجاع الحقيقي \\ n | " + " | ".join(str(n) for n in REC_NS) + " |", "|---|" + "---|" * len(REC_NS)]
    for p in REC_TRUE:
        out.append(_row(f"{p:.2f}", [t["power_recall_point"][p][n] for n in REC_NS]))
    out += ["", "**و. أثر التصميم (DEFF = 1 + (m − 1)·ICC) لأمثلة من حجم العنقود m وارتباطه:** "
            + "، ".join(f"{k}: {v:.2f}" for k, v in t["deff_examples"].items()), ""]
    return "\n".join(out)
