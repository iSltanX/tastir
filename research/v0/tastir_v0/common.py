"""Shared helpers for gate V0: deterministic choice, JSON I/O, scripts of elements, provenance.

Determinism does not rely on `random` (whose algorithms may change between Python versions):
every choice is an ordering by SHA-256 of a seed string and the candidate's key.
"""

from __future__ import annotations

import hashlib
import json
import os
import subprocess
import unicodedata
from pathlib import Path
from typing import Any, Iterable, Sequence, TypeVar

T = TypeVar("T")

V0_ROOT = Path(__file__).resolve().parent.parent  # research/v0
REPO_ROOT = V0_ROOT.parent.parent

RULE_TYPES = ("align-edge", "size-in-tokens", "spacing", "center", "no-overflow", "font-identity")
SCRIPTS = ("arabic", "latin")


# ---------------------------------------------------------------------------------------------
# Deterministic choice


def h(*parts: Any) -> str:
    """SHA-256 hex of the parts joined by U+001F (unambiguous for strings without it)."""
    return hashlib.sha256("\x1f".join(str(p) for p in parts).encode("utf-8")).hexdigest()


def h_int(*parts: Any) -> int:
    return int(h(*parts)[:16], 16)


def h_unit(*parts: Any) -> float:
    """A number in [0, 1) determined by the parts."""
    return h_int(*parts) / float(1 << 64)


def seeded_order(items: Iterable[T], seed: str, key=lambda x: x) -> list[T]:
    """The items ordered by SHA-256(seed, key(item)): a reproducible random permutation."""
    return sorted(items, key=lambda x: h(seed, key(x)))


def seeded_sign(*parts: Any) -> int:
    return 1 if h_int(*parts) % 2 == 0 else -1


# ---------------------------------------------------------------------------------------------
# I/O


def read_json(path: str | os.PathLike) -> Any:
    with open(path, encoding="utf-8") as f:
        return json.load(f)


def write_json(path: str | os.PathLike, data: Any) -> None:
    Path(path).parent.mkdir(parents=True, exist_ok=True)
    tmp = Path(str(path) + ".tmp")
    with open(tmp, "w", encoding="utf-8") as f:
        json.dump(data, f, ensure_ascii=False, indent=1, sort_keys=False)
        f.write("\n")
    os.replace(tmp, path)


def sha256_file(path: str | os.PathLike) -> str:
    d = hashlib.sha256()
    with open(path, "rb") as f:
        for chunk in iter(lambda: f.read(1 << 20), b""):
            d.update(chunk)
    return d.hexdigest()


# ---------------------------------------------------------------------------------------------
# Scripts


def _is_arabic_cp(cp: int) -> bool:
    return (
        0x0600 <= cp <= 0x06FF
        or 0x0750 <= cp <= 0x077F
        or 0x0870 <= cp <= 0x08FF
        or 0xFB50 <= cp <= 0xFDFF
        or 0xFE70 <= cp <= 0xFEFF
        or 0x10E60 <= cp <= 0x10E7F
        or 0x1EE00 <= cp <= 0x1EEFF
    )


def text_script(text: str) -> str | None:
    """'arabic' when Arabic-script letters are at least half of the letters, 'latin' when there are
    letters and fewer Arabic ones, None without letters (digits and punctuation decide nothing)."""
    arabic = other = 0
    for ch in text:
        if not unicodedata.category(ch).startswith("L"):
            continue
        if _is_arabic_cp(ord(ch)):
            arabic += 1
        else:
            other += 1
    if arabic + other == 0:
        return None
    return "arabic" if arabic * 2 >= arabic + other else "latin"


class SceneIndex:
    """Elements of a scene by id, with parents, children and the script of each element."""

    def __init__(self, scene: dict):
        self.scene = scene
        self.by_id: dict[str, dict] = {e["id"]: e for e in scene.get("elements", [])}
        self.children: dict[str, list[str]] = {}
        for e in scene.get("elements", []):
            p = e.get("parent")
            if p is not None:
                self.children.setdefault(p, []).append(e["id"])
        self.root_dir = "ltr"
        for f in scene.get("frames", []):
            if f.get("id") == scene.get("root_frame") and f.get("direction"):
                self.root_dir = f["direction"]

    def get(self, el_id: str) -> dict | None:
        return self.by_id.get(el_id)

    def text_of(self, el_id: str, depth: int = 0) -> str:
        """The element's own text, or (without any) its descendants' text."""
        e = self.by_id.get(el_id)
        if e is None:
            return ""
        own = (e.get("text") or {}).get("content") or ""
        if own.strip() or depth > 6:
            return own
        return " ".join(self.text_of(c, depth + 1) for c in self.children.get(el_id, []))

    def script(self, el_id: str) -> str:
        """The script an element belongs to for the Arabic/Latin breakdown (PREREGISTRATION §7.4):
        the majority script of its text (own, else descendants'), else its direction (rtl → arabic)."""
        s = text_script(self.text_of(el_id))
        if s:
            return s
        e = self.by_id.get(el_id) or {}
        return "arabic" if (e.get("direction") or self.root_dir) == "rtl" else "latin"

    def layout(self, el_id: str) -> dict | None:
        e = self.by_id.get(el_id)
        if not e:
            return None
        g = (e.get("geometry") or {}).get("layout") or {}
        r = g.get("rect")
        return r if isinstance(r, dict) and "x0" in r else None

    def descendants(self, el_id: str) -> set[str]:
        out: set[str] = set()
        stack = list(self.children.get(el_id, []))
        while stack:
            c = stack.pop()
            if c in out:
                continue
            out.add(c)
            stack.extend(self.children.get(c, []))
        return out


def finding_key(f: dict) -> tuple:
    """Identity of a finding across two scenes of the same page: rule and elements."""
    return (f["rule"], tuple(f["elements"]))


def status(f: dict) -> str:
    return f["outcome"]["status"]


# ---------------------------------------------------------------------------------------------
# Provenance


def code_hashes() -> dict[str, str]:
    """SHA-256 of every source file of the V0 tooling, so a result names the code that made it."""
    out = {}
    for p in sorted((V0_ROOT / "tastir_v0").glob("*.py")):
        out[str(p.relative_to(REPO_ROOT))] = sha256_file(p)
    entry = V0_ROOT / "v0.py"
    if entry.exists():
        out[str(entry.relative_to(REPO_ROOT))] = sha256_file(entry)
    return out


def git_state() -> dict:
    def run(*args: str) -> str | None:
        try:
            return subprocess.run(
                ["git", *args], cwd=REPO_ROOT, capture_output=True, text=True, check=True
            ).stdout.strip()
        except (OSError, subprocess.CalledProcessError):
            return None

    dirty = run("status", "--porcelain", "--", "research/v0")
    return {"commit": run("rev-parse", "HEAD"), "research_v0_dirty": bool(dirty)}


def provenance() -> dict:
    return {"git": git_state(), "code_sha256": code_hashes()}


def chunks(seq: Sequence[T], n: int) -> list[list[T]]:
    return [list(seq[i : i + n]) for i in range(0, len(seq), n)]
