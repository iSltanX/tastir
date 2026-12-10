"""Command line of the V0 tooling (see research/v0/v0.py for the synopsis)."""

from __future__ import annotations

import json
import sys
from pathlib import Path

from .common import RULE_TYPES, SceneIndex, read_json, write_json


def _tools(a):
    from . import pipeline

    t = pipeline.Tools()
    if getattr(a, "tastir", None):
        t.tastir = a.tastir
    if getattr(a, "no_system_fonts", False):
        t.system_fonts = False
    return t


def main(argv: list[str], argparse) -> int:
    p = argparse.ArgumentParser(prog="v0.py", description="Gate V0 tooling")
    sub = p.add_subparsers(dest="cmd", required=True)

    r = sub.add_parser("run", help="measure, check and plant on a corpus (label-free part)")
    r.add_argument("--corpus", required=True)
    r.add_argument("--out", required=True)
    r.add_argument("--split", default="eval", choices=["eval", "dev", "all"])
    r.add_argument("--seed", default="tastir-v0")
    r.add_argument("--target", type=int, default=96)
    r.add_argument("--workers", type=int, default=2)
    r.add_argument("--max-attempts", type=int, default=5)
    r.add_argument("--manipulation-rate", type=float, default=0.125)
    r.add_argument("--tastir")
    r.add_argument("--no-system-fonts", action="store_true")
    r.add_argument("--label")

    pl = sub.add_parser("plant", help="plant defects in one page (writes mutants and ground truth)")
    for k in ("html", "scene", "fragment", "findings", "contract", "out"):
        pl.add_argument(f"--{k}", required=True)
    pl.add_argument("--template", default="page")
    pl.add_argument("--seed", default="tastir-v0")
    pl.add_argument("--per-rule", type=int, default=3)
    pl.add_argument("--measure", action="store_true", help="also measure, check and verify each mutant")
    pl.add_argument("--tastir")
    pl.add_argument("--no-system-fonts", action="store_true")

    k = sub.add_parser("kit", help="blinded packets for the raters, and the sealed key")
    k.add_argument("--run", required=True)
    k.add_argument("--out", required=True)
    k.add_argument("--seed", default="tastir-v0-kit")
    k.add_argument("--raters", type=int, default=2)
    k.add_argument("--decoy-rate", type=float, default=0.10)
    k.add_argument("--alarm-cap", type=int, default=150)
    k.add_argument("--pass-min", type=int, default=40)

    kc = sub.add_parser("kit-consensus", help="the reconciliation packet: the items the raters disagree on")
    kc.add_argument("--kit", required=True)
    kc.add_argument("--labels", nargs=2, required=True)
    kc.add_argument("--out", required=True)

    an = sub.add_parser("analyze", help="metrics and verdicts from labels")
    an.add_argument("--run", required=True)
    an.add_argument("--key", required=True)
    an.add_argument("--labels", nargs=2, required=True)
    an.add_argument("--consensus")
    an.add_argument("--contract-meta")
    an.add_argument("--out", required=True)
    an.add_argument("--markdown")
    an.add_argument("--seed", default="tastir-v0-analysis")
    an.add_argument("--exploratory", action="store_true",
                    help="allow a run that is not the frozen evaluation run (results marked exploratory)")

    sy = sub.add_parser("synthetic", help="a SYNTHETIC run, key and labels with known parameters")
    sy.add_argument("--out", required=True)
    sy.add_argument("--seed", default="tastir-v0-synthetic")

    pw = sub.add_parser("power", help="the power and sample-size tables")
    pw.add_argument("--markdown", action="store_true")

    tl = sub.add_parser("timelog", help="contract-writing time log")
    tl.add_argument("action", choices=["start", "pause", "resume", "stop", "note", "show"])
    tl.add_argument("--log", required=True)
    tl.add_argument("--template", required=True)
    tl.add_argument("--author")
    tl.add_argument("--text")

    lc = sub.add_parser("labels-check", help="validate a rater's labels file against a packet")
    lc.add_argument("--packet", required=True)
    lc.add_argument("labels")

    a = p.parse_args(argv)

    if a.cmd == "run":
        from . import evaluate

        res = evaluate.run(
            a.corpus, a.out, _tools(a), split=a.split, seed=a.seed, target=a.target,
            max_attempts=a.max_attempts, manipulation_rate=a.manipulation_rate, workers=a.workers,
            label=a.label,
        )
        print(json.dumps({"originals": res["summary"]["originals"], "plants": res["summary"]["plants"]["states"]},
                         ensure_ascii=False))
        return 0

    if a.cmd == "plant":
        return _plant(a)

    if a.cmd == "kit":
        from . import kit

        info = kit.build(a.run, a.out, seed=a.seed, raters=a.raters, decoy_rate=a.decoy_rate,
                         alarm_cap=a.alarm_cap, pass_min=a.pass_min)
        print(json.dumps(info, ensure_ascii=False, indent=1))
        return 0

    if a.cmd == "kit-consensus":
        from . import kit

        print(json.dumps(kit.consensus(a.kit, a.labels[0], a.labels[1], a.out), ensure_ascii=False))
        return 0

    if a.cmd == "analyze":
        from . import analyze

        res = analyze.analyze(a.run, a.key, a.labels, consensus=a.consensus, contract_meta=a.contract_meta,
                              seed=a.seed, exploratory=a.exploratory)
        write_json(a.out, res)
        if a.markdown:
            Path(a.markdown).write_text(analyze.markdown(res), encoding="utf-8")
        print(json.dumps({r: v["verdict"] for r, v in res["rules"].items()}, ensure_ascii=False))
        return 0

    if a.cmd == "synthetic":
        from . import synthetic

        print(json.dumps(synthetic.generate(a.out, a.seed), ensure_ascii=False, indent=1))
        return 0

    if a.cmd == "power":
        from . import power

        print(power.markdown() if a.markdown else json.dumps(power.tables(), indent=1))
        return 0

    if a.cmd == "timelog":
        from . import timelog

        return timelog.command(a)

    if a.cmd == "labels-check":
        from . import labels

        problems = labels.check_file(a.packet, a.labels)
        for x in problems:
            print(x)
        print("labels: ok" if not problems else f"labels: {len(problems)} problem(s)")
        return 0 if not problems else 1
    return 2


def _plant(a) -> int:
    from . import plant as P
    from . import pipeline

    ctx = P.Context(
        template=a.template,
        html=Path(a.html),
        scene=read_json(a.scene),
        fragment=read_json(a.fragment),
        findings=read_json(a.findings),
        contract=read_json(a.contract),
        contract_path=a.contract,
    )
    out = Path(a.out)
    out.mkdir(parents=True, exist_ok=True)
    tools = _tools(a) if a.measure else None
    plants = []
    for rt in RULE_TYPES:
        cands = P.ordered_sites(ctx, rt, a.seed)
        made = 0
        for i, site in enumerate(cands):
            if made >= a.per_rule:
                break
            level = "single" if rt == "font-identity" else P.LEVELS[made % 3]
            pid = f"{a.template}-{rt}-{made:03d}"
            pl = P.build(ctx, site, level, a.seed, pid)
            if pl is None:
                continue
            html_path = out / f"{pid}.html"
            html_path.write_text(P.mutant_html(ctx.html.read_text(encoding="utf-8"), ctx.html, pl["css"], pid),
                                 encoding="utf-8")
            pl["mutant_html"] = html_path.name
            if tools:
                from .evaluate import root_viewport

                m = pipeline.measure(html_path, out, pid, tools, viewport=root_viewport(ctx.scene))
                if m.ok:
                    c = pipeline.check(m.scene, a.contract, out / f"{pid}.findings.json", tools)
                    pl["verification"] = P.verify(pl, ctx.idx, SceneIndex(read_json(m.scene)))
                    if c.ok:
                        pl["detection"] = P.detection(pl, read_json(c.findings))
                else:
                    pl["error"] = m.error
            plants.append(pl)
            made += 1
    write_json(out / "plants.json", {"format": P.PLANTS_FORMAT, "seed": a.seed, "template": a.template,
                                     "plants": plants})
    print(f"{len(plants)} plant(s) -> {out / 'plants.json'}", file=sys.stderr)
    return 0
