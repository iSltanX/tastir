import os
import sys
from pathlib import Path

COLLECT = Path(__file__).resolve().parents[1]
REPO_ROOT = COLLECT.parents[2]
sys.path.insert(0, str(COLLECT))
PAGES = REPO_ROOT / "conformance" / "probe-pages" / "pages"
MIRROR = REPO_ROOT / "examples" / "mirror"


def find_tastir():
    env = os.environ.get("TASTIR_BIN")
    if env and Path(env).is_file():
        return Path(env)
    for base in [REPO_ROOT, *REPO_ROOT.parents]:
        p = base / "target" / "release" / "tastir"
        if p.is_file():
            return p
    return None


TASTIR = find_tastir()
