"""Step 1 of the development analysis: re-run X1 and X2 from the archive and compare with the
archived results before anything new is computed.

The archive is read-only, so the final review's experiments/ folder is copied into a scratch
directory and run there with the research environment's Python, as research/reproduce.sh does.
Output: results/dev/reproduction.json (PASS/FAIL per file, with sha256 of the archived originals).

Run from the repository root (about 4 minutes, X1 uses 8 processes):
    PY="$(git rev-parse --show-toplevel)/research/.venv/bin/python"
    $PY research/r2/dev/reproduce_archive.py
"""
from __future__ import annotations

import json
import shutil
import subprocess
import sys
import tempfile
import time
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import archive  # noqa: E402

OUT = archive.R2 / 'results/dev/reproduction.json'


def main() -> int:
    src = archive.fr_experiments()
    res = {}
    with tempfile.TemporaryDirectory(prefix='r2-repro-') as tmp:
        work = Path(tmp) / 'experiments'
        shutil.copytree(src, work, ignore=shutil.ignore_patterns('__pycache__'))
        for p in work.rglob('*'):
            p.chmod(0o755 if p.is_dir() else 0o644)
        ind = work / 'independent'
        for name, script, result in (('X1', 'x1_scale_realism.py', 'x1_scale_realism.json'),
                                     ('X2', 'x2_analyze.py', 'x2_analysis.json')):
            t0 = time.time()
            proc = subprocess.run([sys.executable, '-I', script], cwd=ind, capture_output=True, text=True,
                                  env={'PYTHONDONTWRITEBYTECODE': '1', 'PATH': '/usr/bin:/bin'})
            original = src / 'independent/results' / result
            fresh = ind / 'results' / result
            same = proc.returncode == 0 and json.loads(fresh.read_text()) == json.loads(original.read_text())
            res[name] = dict(script=f'archive/final-review/experiments/independent/{script}',
                             result=f'archive/final-review/experiments/independent/results/{result}',
                             original_sha256=archive.sha256(original),
                             fresh_sha256=archive.sha256(fresh) if fresh.exists() else None,
                             returncode=proc.returncode, identical_json=same,
                             seconds=round(time.time() - t0, 1),
                             stderr_tail=proc.stderr[-400:] if proc.returncode else '')
            print(f"{'PASS' if same else 'FAIL'}  {name}  ({res[name]['seconds']} s)")
    res['python'] = sys.version.split()[0]
    archive.write_json(OUT, res)
    return 0 if all(v['identical_json'] for k, v in res.items() if k in ('X1', 'X2')) else 1


if __name__ == '__main__':
    raise SystemExit(main())
