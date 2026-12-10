"""Write simulation/README.md from simulation/results/simulation.json (SIMULATION, NOT DATA).

    research/.venv/bin/python -m r1.simreport            (from research/r1/)
    research/.venv/bin/python -m r1.simreport --check
"""
from __future__ import annotations

import argparse
import json
import sys
from pathlib import Path

R1 = Path(__file__).resolve().parents[1]
SRC = R1 / "simulation" / "results" / "simulation.json"
OUT = R1 / "simulation" / "README.md"

DEFAULTS = ("ink-default", "band-default", "box-best")
EXPECTED = {
    "ink": "ink-default", "ink-noisy": "ink-default", "ink-shared-bias": "ink-default", "ink-bar-bias": "ink-default",
    "band": "band-default", "box": "box-best", "band-shared-bias": "band-default",
}
AR = {
    "ink": "الحبر", "band": "نطاق الأسنان", "box": "الصندوق", "mass": "مركز المساحة (استكشافي)",
    "ink-band-half": "منتصف الطريق بين الحبر والنطاق", "ink-box-half": "منتصف الطريق بين الحبر والصندوق",
    "hetero-ink-band": "نصفهم حبر ونصفهم نطاق", "ink-noisy": "الحبر، بضجيج كبير و10% غير منتبهين",
    "ink-shared-bias": "الحبر، وكل شكل يُرى أعلى بـ1px (الكتابة والشريط)",
    "ink-bar-bias": "الحبر، والشريط وحده يُرى أعلى بـ1px",
    "band-shared-bias": "النطاق، وكل شكل يُرى أسفل بـ1px (نحو الصندوق)",
}
OUTCOME_AR = {"ink-default": "الحبر افتراضيًّا", "band-default": "النطاق افتراضيًّا", "box-best": "الصندوق أفضل",
              "conditional": "مشروط", "equivalent": "متكافئة", "inconclusive": "غير حاسم",
              "insufficient": "عدد غير كافٍ", "too-few-included": "مقبولون أقل من N"}


def pct(x: float) -> str:
    return f"{round(100 * x)}%"


def ok(name: str, dist: dict) -> float:
    """Probability of the right call: the expected default, or no default where none is right."""
    if name in EXPECTED:
        return dist.get(EXPECTED[name], 0.0)
    return sum(v for k, v in dist.items() if k not in DEFAULTS)


def wrong(name: str, dist: dict) -> float:
    """Probability of a default rule that the truth does not support."""
    right = EXPECTED.get(name)
    return sum(v for k, v in dist.items() if k in DEFAULTS and k != right)


def short(dist: dict) -> str:
    """A mark where some replications had fewer than N included participants (the simulation
    generates a fixed number per replication; exclusions can leave fewer than N)."""
    v = dist.get("too-few-included", 0.0)
    return f" (†{pct(v)})" if v else ""


def text(d: dict) -> str:
    sc = d["scenarios"]
    ns = [str(n) for n in d["ns"] if n >= 20]   # below 20 the rule itself answers "insufficient"
    L = []
    L.append("# R1 — المحاكاة\n")
    L.append("> **محاكاة بمراقبين اصطناعيين، لا بيانات بشرية.** تختبر تقارب QUEST+ وقوة قاعدة القرار في "
             "`PREREGISTRATION.md` §6 تحت حقائق مفترضة. ولا تقول شيئًا عمّا يراه القرّاء فعلًا.\n")
    L.append(f"المصدر: `simulation/results/simulation.json` (يولّده `python -m r1.simulate --reps {d['reps']}`، "
             f"البذرة {d['seed']}، و{d['participants_generated']} مراقبًا في كل تكرار يؤخذ منهم أول N مقبولًا، "
             f"و{d['seconds']} ثانية). ونموذج المراقب في docstring `r1/simulate.py` وفي التسجيل المسبق §8.\n")

    L.append("## 1. تقارب QUEST+\n")
    L.append("خطأ نقطة التساوي المقدَّرة (المتوسط اللاحق) عن الحقيقية، لكل الخلايا عند المراقبين المنتبهين، "
             "في سيناريوهَي `ink` و`ink-noisy`:\n")
    L.append("| المحاولات لكل خلية | الخلايا | الانحياز (px) | جذر متوسط المربع (px) | تغطية ±1.96 انحرافًا لاحقًا | σ 0.4–0.8 | σ 0.8–1.6 | σ 1.6–3.2 |")
    L.append("|---|---|---|---|---|---|---|---|")
    for t, r in d["questplus_convergence"].items():
        bs = r["by_sigma"]
        cell = lambda k: f"{bs[k]['rmse']:.2f} ({pct(bs[k]['coverage95'])})" if k in bs else "—"
        L.append(f"| {t} | {r['staircases']} | {r['bias']:+.3f} | {r['rmse']:.2f} | {pct(r['coverage95'])} | "
                 f"{cell('0.4-0.8')} | {cell('0.8-1.6')} | {cell('1.6-3.2')} |")
    L.append("\n(في أعمدة σ: جذر متوسط مربع الخطأ، وبين القوسين التغطية.)\n")

    L.append("## 2. احتمال القرار الصحيح، بـ20 محاولة لكل خلية\n")
    L.append("(أقل من 20 مقبولًا تجيب القاعدة نفسها «عدد غير كافٍ»، فلا تُعرض.)\n")
    L.append("«الصحيح»: القاعدة الافتراضية التي تطابق الحقيقة المفترضة، أو «لا قاعدة» حيث لا هدف صحيح "
             "(الوسطى، والمختلطة، ومركز المساحة).\n")
    L.append("| السيناريو (الحقيقة المفترضة) | المطلوب | " + " | ".join(f"N={n}" for n in ns) + " |")
    L.append("|---|---|" + "---|" * len(ns))
    for name, s in sc.items():
        want = OUTCOME_AR[EXPECTED[name]] if name in EXPECTED else "لا قاعدة"
        L.append(f"| {AR.get(name, name)} (`{name}`) | {want} | " +
                 " | ".join(pct(ok(name, s["outcomes"]["20"][n])) + short(s["outcomes"]["20"][n]) for n in ns) + " |")

    L.append("\n(†: نسبة التكرارات التي لم يبلغ فيها المقبولون N، لأن المحاكاة تولّد "
             f"{d['participants_generated']} مراقبًا في التكرار ويُستبعد منهم بعضهم. هذه حدود المحاكاة، "
             "لا ضعف القاعدة: في الجمع الحقيقي يُستبدل المستبعَد حتى يكتمل العدد.)\n")
    L.append("\n## 3. احتمال قاعدة افتراضية خاطئة، بـ20 محاولة لكل خلية\n")
    L.append("| السيناريو | " + " | ".join(f"N={n}" for n in ns) + " |")
    L.append("|---|" + "---|" * len(ns))
    for name, s in sc.items():
        L.append(f"| `{name}` | " + " | ".join(pct(wrong(name, s["outcomes"]["20"][n])) for n in ns) + " |")

    L.append("\n## 4. أثر عدد المحاولات، بـN = 24\n")
    trials = [str(t) for t in d["trials"]]
    L.append("| السيناريو | " + " | ".join(f"{t} محاولة" for t in trials) + " |")
    L.append("|---|" + "---|" * len(trials))
    for name, s in sc.items():
        L.append(f"| `{name}` | " + " | ".join(pct(ok(name, s["outcomes"][t]["24"])) for t in trials) + " |")

    L.append("\n## 5. توزيع النتائج، بـN = 24 و20 محاولة\n")
    L.append("| السيناريو | النتائج | متوسط الميل | المستبعدون في التكرار (من المولَّدين) |")
    L.append("|---|---|---|---|")
    for name, s in sc.items():
        dist = s["outcomes"]["20"]["24"]
        txt = "، ".join(f"{OUTCOME_AR.get(k, k)} {pct(v)}" for k, v in sorted(dist.items(), key=lambda kv: -kv[1]))
        L.append(f"| `{name}` | {txt} | {s['slope_mean']['20']['24']:.2f} | {s['excluded_mean']:.1f} |")
    L.append("")
    return "\n".join(L)


def main(argv=None) -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--check", action="store_true")
    args = ap.parse_args(argv)
    t = text(json.loads(SRC.read_text(encoding="utf-8")))
    if args.check:
        if not OUT.exists() or OUT.read_text(encoding="utf-8") != t:
            print(f"STALE {OUT}")
            return 1
        print("simulation report: up to date")
        return 0
    OUT.write_text(t, encoding="utf-8")
    print(f"wrote {OUT}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
