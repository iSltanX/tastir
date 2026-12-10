"""The raters' labels (`tastir-v0.labels/0.1`, schema in annotators/labels.schema.json): reading,
validating against the packet, and the binary reading used by the analysis (PREREGISTRATION §6.4).
"""

from __future__ import annotations

from pathlib import Path

from .common import read_json

LABELS_FORMAT = "tastir-v0.labels/0.1"
ANSWERS = ("yes", "no", "other", "cannot-judge")
VISIBILITY = ("visible", "zoom-only")
REASONS = ("deliberate", "no-deviation", "not-applicable")


def validate(doc: dict, packet: dict | None = None) -> list[str]:
    """Problems with a labels document (empty list: valid). With the packet, also checks that the
    labels belong to it and that every item is labelled exactly once."""
    p = []
    if doc.get("format") != LABELS_FORMAT:
        p.append(f"format: expected {LABELS_FORMAT}")
    if doc.get("created_by") not in ("human-rater", "synthetic", "consensus"):
        p.append("created_by: must be human-rater, consensus or synthetic")
    if doc.get("created_by") == "synthetic" and not doc.get("synthetic"):
        p.append("synthetic labels must carry synthetic: true")
    if not isinstance(doc.get("rater"), str) or not doc.get("rater"):
        p.append("rater: a pseudonym is required")
    seen = set()
    for i, lab in enumerate(doc.get("labels", [])):
        where = f"labels[{i}]"
        it = lab.get("item")
        if not isinstance(it, str):
            p.append(f"{where}: item missing")
            continue
        if it in seen:
            p.append(f"{where}: item {it} labelled twice")
        seen.add(it)
        a = lab.get("answer")
        if a not in ANSWERS:
            p.append(f"{where}: answer must be one of {ANSWERS}")
        if a == "yes" and lab.get("visibility") not in VISIBILITY:
            p.append(f"{where}: a yes needs visibility")
        if a == "no" and lab.get("reason") not in REASONS:
            p.append(f"{where}: a no needs a reason")
        if a in ("yes", "no", "other") and lab.get("confidence") not in (1, 2, 3):
            p.append(f"{where}: confidence must be 1, 2 or 3")
    if packet is not None:
        if (doc.get("packet") or {}).get("key_sha256") != packet.get("key_sha256"):
            p.append("packet: the labels were made on another packet (key_sha256 differs)")
        items = {x["item"] for x in packet["items"]}
        missing = items - seen
        extra = seen - items
        if missing:
            p.append(f"{len(missing)} item(s) not labelled")
        if extra:
            p.append(f"{len(extra)} label(s) for items not in the packet")
    return p


def check_file(packet_dir: str, labels_path: str) -> list[str]:
    packet = read_json(Path(packet_dir) / "packet.json")
    return validate(read_json(labels_path), packet)


def by_item(doc: dict) -> dict[str, dict]:
    return {lab["item"]: lab for lab in doc.get("labels", [])}


def binary(lab: dict | None) -> bool | None:
    """The binary judgement used for kappa and precision: True for "yes, this defect", False for
    "no" or "another defect", None for "cannot judge" or a missing label (left out of kappa)."""
    if lab is None:
        return None
    a = lab.get("answer")
    if a == "yes":
        return True
    if a in ("no", "other"):
        return False
    return None
