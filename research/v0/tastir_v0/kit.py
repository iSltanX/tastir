"""Blinded packets for the two raters (PREREGISTRATION §6) and the sealed key.

An item is one question about one place on one page: "is there a defect of this class here?", the
element(s) outlined on the page's screenshot. Items come from four sources that the packet does not
reveal: natural alarms (violations on the original pages), a sample of passes (the same question
where Tastir saw nothing), manipulation-check plants (a planted defect, on its mutant page) and
decoys (random elements with a random question). Every rater gets the same items in an order of
their own. Pages are renamed to opaque ids; the packet carries no rule id, no finding, no number
Tastir measured, no contract and no source. The key that maps items back is written to `sealed/`,
which is not given to raters; its SHA-256 is in each packet so the analysis can check the pairing.
"""

from __future__ import annotations

import os
import shutil
import struct
from collections import defaultdict
from pathlib import Path

from .common import (
    RULE_TYPES,
    SCRIPTS,
    V0_ROOT,
    SceneIndex,
    h,
    h_unit,
    read_json,
    seeded_order,
    sha256_file,
    write_json,
)

PACKET_FORMAT = "tastir-v0.packet/0.1"
KEY_FORMAT = "tastir-v0.key/0.1"

QUESTIONS = {
    "align-edge": "هل حافة {edge} لهذا العنصر منحرفة عن المحاذاة التي يقصدها التصميم (عمود الشبكة أو مجموعته)؟",
    "size-in-tokens": "هل حجم خط هذا النص خارج سلّم الأحجام الذي تتبعه الصفحة؟",
    "spacing": "هل المسافة {axis} بين العنصرين المحدّدين لا تتّسق مع نظام المسافات في الصفحة؟",
    "center": "هل محتوى العنصر المحدّد غير موسَّط {axis} كما يقصد التصميم؟",
    "no-overflow": "هل يخرج العنصر المحدّد عن حاويته أو يُقصّ منه شيء؟",
    "font-identity": "هل هذا النص بخط غير الخط الذي يقصده التصميم لهذا الموضع؟",
}
AXIS_AR = {"inline": "أفقيًّا", "block": "رأسيًّا", None: ""}
EDGE_AR = {
    "inline-start": "البداية",
    "inline-end": "النهاية",
    "block-start": "الأعلى",
    "block-end": "الأسفل",
    None: "البداية",
}


def question(rule_type: str, axis: str | None, edge: str | None) -> str:
    return QUESTIONS[rule_type].format(axis=AXIS_AR.get(axis, ""), edge=EDGE_AR.get(edge, "البداية")).replace("  ", " ")


def png_size(path: Path) -> tuple[int, int]:
    with open(path, "rb") as f:
        head = f.read(24)
    if head[:8] != b"\x89PNG\r\n\x1a\n":
        raise ValueError(f"{path}: not a PNG")
    w, hgt = struct.unpack(">II", head[16:24])
    return w, hgt


def build(run_dir: str, out_dir: str, *, seed: str, raters: int = 2, decoy_rate: float = 0.10,
          alarm_cap: int = 150, pass_min: int = 40) -> dict:
    run = Path(run_dir)
    out = Path(out_dir)
    run_doc = read_json(run / "run.json")
    natural = read_json(run / "natural.json")
    plants = read_json(run / "plants.json")["plants"]
    synthetic = bool(run_doc.get("synthetic"))

    scenes: dict[str, SceneIndex] = {}

    def scene_of(path_rel: str) -> SceneIndex:
        if path_rel not in scenes:
            scenes[path_rel] = SceneIndex(read_json(run / path_rel))
        return scenes[path_rel]

    # One opaque page per item (§6.3): items never reveal which of them share a screenshot (a plant
    # is the only item on its mutant's screenshot; natural items share their template's). Files are
    # hard links to one copy where the file system allows it.
    pages: dict[str, dict] = {}  # opaque page id -> {"src": screenshot path, "dpr": n}
    items, key, dropped = [], {}, []

    def add(source: str, ref: dict, rule_type: str, axis, edge, elements: list[str], scene_rel: str,
            shot_rel: str, extra: dict) -> bool:
        idx = scene_of(scene_rel)
        root = next(f for f in idx.scene["frames"] if f["id"] == idx.scene["root_frame"])
        dpr = root.get("device_pixel_ratio") or 1.0
        rects = []
        for i, el in enumerate(elements):
            r = idx.layout(el)
            if r is None:
                dropped.append({"source": source, "rule_type": rule_type, "reason": f"no layout box for {el}",
                                **extra})
                return False
            rects.append({"x0": r["x0"], "y0": r["y0"], "x1": r["x1"], "y1": r["y1"],
                          "role": "subject" if i == 0 else "reference"})
        item_id = "i" + h(seed, "item", source, ref.get("uid") or ref.get("id"))[:12]
        if item_id in key:
            raise SystemExit(f"kit: duplicate item id {item_id} ({source} {ref.get('uid') or ref.get('id')})")
        pid = "p" + h(seed, "page", item_id)[:10]
        pages[pid] = {"src": shot_rel, "dpr": dpr}
        items.append({
            "item": item_id,
            "page": pid,
            "class": rule_type,
            "question": question(rule_type, axis, edge),
            "rects": rects,
        })
        key[item_id] = {"source": source, "rule_type": rule_type, **extra}
        return True

    originals = run_doc["originals"]

    # natural alarms and passes, per rule type and script ---------------------------------
    by = defaultdict(lambda: {"alarms": [], "passes": []})
    for a in natural["alarms"]:
        by[(a["rule_type"], a["script"])]["alarms"].append(a)
    for p in natural["passes"]:
        by[(p["rule_type"], p["script"])]["passes"].append(p)
    counts = {}
    for rt in RULE_TYPES:
        for sc in SCRIPTS:
            al = seeded_order(by[(rt, sc)]["alarms"], f"{seed}:alarms:{rt}:{sc}", key=lambda x: x["uid"])
            chosen_alarms = al[:alarm_cap]
            n_pass = max(pass_min, len(chosen_alarms))
            ps = seeded_order(by[(rt, sc)]["passes"], f"{seed}:passes:{rt}:{sc}", key=lambda x: x["uid"])[:n_pass]
            shown = {"natural-alarm": [], "natural-pass": []}
            for src, recs in (("natural-alarm", chosen_alarms), ("natural-pass", ps)):
                for rec in recs:
                    o = originals[rec["template"]]
                    extra = {"uid": rec["uid"], "template": rec["template"], "family": rec.get("family"),
                             "script": rec["script"], "rule": rec["rule"],
                             "sampled_from": len(al) if src == "natural-alarm" else len(by[(rt, sc)]["passes"])}
                    if add(src, rec, rt, rec.get("axis"), _edge(rec), rec["elements"], o["scene"],
                           o["screenshot"], extra):
                        shown[src].append(rec)
            # inverse sampling fraction of the stratum (§7.2): 1 when every alarm is in the packet
            weight = (len(al) / len(chosen_alarms)) if chosen_alarms else 1.0
            for rec in shown["natural-alarm"]:
                iid = "i" + h(seed, "item", "natural-alarm", rec["uid"])[:12]
                key[iid]["weight"] = weight
            counts[f"{rt}/{sc}"] = {"alarms_total": len(al), "alarms_sampled": len(chosen_alarms),
                                    "alarms_in_packet": len(shown["natural-alarm"]),
                                    "passes_in_packet": len(shown["natural-pass"]), "alarm_weight": weight}

    # manipulation-check plants -------------------------------------------------------------
    n_plants = 0
    for p in plants:
        if p.get("state") != "valid" or not p.get("manipulation_check") or not p.get("screenshot"):
            continue
        els = [p["subject"]] + ([p["other"]] if p.get("other") else [])
        if add("plant", p, p["rule_type"], p.get("axis") or p["site"].get("axis"), p["site"].get("edge"), els,
               p["scene"], p["screenshot"], {"plant": p["id"], "template": p["template"], "script": p["script"],
                                             "rule": p["rule"], "level": p["level"]}):
            n_plants += 1

    # decoys --------------------------------------------------------------------------------
    n_natural = sum(1 for v in key.values() if v["source"].startswith("natural"))
    n_decoys = int(round(decoy_rate * n_natural))
    decoy_classes = [rt for rt in RULE_TYPES if rt != "spacing"]
    tids = sorted(originals)
    made = 0
    attempt = 0
    while made < n_decoys and tids and attempt < n_decoys * 20:
        attempt += 1
        tid = tids[int(h_unit(seed, "decoy-t", attempt) * len(tids))]
        o = originals[tid]
        if not o.get("scene") or not o.get("screenshot"):
            continue
        idx = scene_of(o["scene"])
        els = [e["id"] for e in idx.scene["elements"] if idx.layout(e["id"])]
        if not els:
            continue
        el = els[int(h_unit(seed, "decoy-e", attempt) * len(els))]
        rt = decoy_classes[int(h_unit(seed, "decoy-c", attempt) * len(decoy_classes))]
        axis = "inline" if h_unit(seed, "decoy-a", attempt) < 0.5 else "block"
        # as many outlines as the class has on natural items: no-overflow and centring in the
        # parent outline the container too; centring in its own box does not
        parent = (idx.get(el) or {}).get("parent")
        with_parent = rt == "no-overflow" or (rt == "center" and h_unit(seed, "decoy-p", attempt) < 0.5)
        if with_parent and (parent is None or idx.layout(parent) is None):
            continue
        if add("decoy", {"id": f"decoy-{attempt}"}, rt, axis if rt == "center" else None, None,
               [el] + ([parent] if with_parent else []), o["scene"], o["screenshot"],
               {"template": tid, "script": idx.script(el), "element": el}):
            made += 1

    # write ---------------------------------------------------------------------------------
    sealed = out / "sealed"
    key_doc = {"format": KEY_FORMAT, "seed": seed, "synthetic": synthetic,
               "run": {"path": str(run.resolve()), "run_json_sha256": sha256_file(run / "run.json")},
               "items": key, "dropped": dropped}
    write_json(sealed / "key.json", key_doc)
    key_sha = sha256_file(sealed / "key.json")
    viewer = (V0_ROOT / "annotators" / "viewer.html").read_text(encoding="utf-8")
    info = {"items": len(items), "by_source": {}, "counts": counts, "plants": n_plants, "decoys": made,
            "dropped": len(dropped), "key_sha256": key_sha, "packets": []}
    for v in key.values():
        info["by_source"][v["source"]] = info["by_source"].get(v["source"], 0) + 1
    for r in range(raters):
        name = chr(ord("A") + r)
        d = out / f"rater-{name}"
        (d / "pages").mkdir(parents=True, exist_ok=True)
        page_meta = {}
        first: dict[str, Path] = {}
        for pid in sorted(pages):
            pg = pages[pid]
            dst = d / "pages" / f"{pid}.png"
            if not dst.exists():
                if pg["src"] in first:
                    try:
                        os.link(first[pg["src"]], dst)
                    except OSError:
                        shutil.copyfile(first[pg["src"]], dst)
                else:
                    shutil.copyfile(run / pg["src"], dst)
                    first[pg["src"]] = dst
            w, hh = png_size(dst)
            page_meta[pid] = {"file": f"pages/{pid}.png", "dpr": pg["dpr"], "width_px": w, "height_px": hh}
        order = seeded_order(items, f"{seed}:order:{name}", key=lambda x: x["item"])
        packet = {
            "format": PACKET_FORMAT,
            "packet": f"v0-{h(seed, 'packet')[:8]}-{name}",
            "rater": name,
            "synthetic": synthetic,
            "key_sha256": key_sha,
            "answers": {
                "answer": ["yes", "no", "other", "cannot-judge"],
                "visibility": ["visible", "zoom-only"],
                "reason": ["deliberate", "no-deviation", "not-applicable"],
                "confidence": [1, 2, 3],
            },
            "pages": page_meta,
            "items": order,
        }
        write_json(d / "packet.json", packet)
        import json as _json

        (d / "packet.js").write_text("window.PACKET = " + _json.dumps(packet, ensure_ascii=False) + ";\n",
                                     encoding="utf-8")
        (d / "index.html").write_text(viewer, encoding="utf-8")
        shutil.copyfile(V0_ROOT / "annotators" / "INSTRUCTIONS.md", d / "INSTRUCTIONS.md")
        info["packets"].append({"rater": name, "dir": str(d), "packet_sha256": sha256_file(d / "packet.json")})
    write_json(out / "kit.json", {"format": "tastir-v0.kit/0.1", **info})
    return info


def _edge(rec: dict) -> str | None:
    return rec.get("edge")


def consensus(kit_dir: str, labels_a: str, labels_b: str, out_dir: str) -> dict:
    """The reconciliation packet (INSTRUCTIONS §8): the items the two raters answered differently
    (binary reading), or that either could not judge, in a packet of their own for rater
    `consensus`. Built from rater A's packet, so pages and questions are identical; the order is
    the packet's own and nothing says which answer each rater gave."""
    from . import labels as L

    kit = Path(kit_dir)
    pa = read_json(kit / "rater-A" / "packet.json")
    la, lb = L.by_item(read_json(labels_a)), L.by_item(read_json(labels_b))
    disputed = []
    for it in pa["items"]:
        a, b = L.binary(la.get(it["item"])), L.binary(lb.get(it["item"]))
        if a is None or b is None or a != b:
            disputed.append(it)
    out = Path(out_dir)
    (out / "pages").mkdir(parents=True, exist_ok=True)
    used = {it["page"] for it in disputed}
    for pid in used:
        shutil.copyfile(kit / "rater-A" / pa["pages"][pid]["file"], out / "pages" / f"{pid}.png")
    packet = {**pa, "packet": pa["packet"][:-2] + "-consensus", "rater": "consensus",
              "pages": {k: v for k, v in pa["pages"].items() if k in used}, "items": disputed}
    write_json(out / "packet.json", packet)
    import json as _json

    (out / "packet.js").write_text("window.PACKET = " + _json.dumps(packet, ensure_ascii=False) + ";\n",
                                   encoding="utf-8")
    (out / "index.html").write_text((V0_ROOT / "annotators" / "viewer.html").read_text(encoding="utf-8"),
                                    encoding="utf-8")
    shutil.copyfile(V0_ROOT / "annotators" / "INSTRUCTIONS.md", out / "INSTRUCTIONS.md")
    return {"items": len(disputed), "of": len(pa["items"]), "dir": str(out)}
