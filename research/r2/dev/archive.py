"""Locate the (untracked, read-only) research archive and load its modules without writing to it.

The archive lives in research/ of the main checkout. It is found at $TASTIR_RESEARCH_ROOT, else at
<repository>/research when that has archive/ in it. Nothing here writes to the archive: bytecode
writing is disabled before any archived module is imported.
"""
from __future__ import annotations

import hashlib
import importlib.util
import json
import os
import sys
from pathlib import Path

sys.dont_write_bytecode = True

R2 = Path(__file__).resolve().parents[1]
REPO = R2.parents[1]


def research_root() -> Path:
    env = os.environ.get('TASTIR_RESEARCH_ROOT')
    cands = [Path(env)] if env else []
    cands.append(REPO / 'research')
    for c in cands:
        if (c / 'archive').is_dir():
            return c.resolve()
    raise SystemExit('research archive not found: set TASTIR_RESEARCH_ROOT to the research/ folder '
                     'that holds archive/ (the main checkout: /Volumes/iSltanXx/Projects/Lutea/research)')


def fr_experiments() -> Path:
    return research_root() / 'archive/final-review/experiments'


def load_module(name: str, path: Path):
    """Import a single archived file as a module (its own directory is not put on sys.path)."""
    spec = importlib.util.spec_from_file_location(name, path)
    mod = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(mod)
    return mod


def sha256(path: Path) -> str:
    return hashlib.sha256(Path(path).read_bytes()).hexdigest()


def write_json(path: Path, data) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(json.dumps(data, indent=1, ensure_ascii=False, sort_keys=True) + '\n')


def provenance(*files: Path) -> dict:
    """sha256 of every archived input a result was computed from."""
    root = research_root()
    return {str(Path(f).resolve().relative_to(root)): sha256(f) for f in files}
