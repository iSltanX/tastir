#!/usr/bin/env python3
"""Gate V0 tooling (research/v0/README.md). Standard library only; run with `python3 -I`.

  v0.py run       --corpus corpus.json --out DIR [--split eval|dev|all] [--seed S] [--target N]
                  [--workers N] [--tastir PATH] [--no-system-fonts] [--label TEXT]
  v0.py plant     --html page.html --scene s.json --fragment f.json --findings f.json
                  --contract c.json --out DIR [--seed S] [--per-rule N] [--template ID]
  v0.py kit       --run DIR --out DIR [--seed S] [--raters 2] [--decoy-rate R] [--alarm-cap N]
  v0.py analyze   --run DIR --key KEY.json --labels A.json B.json [--consensus C.json]
                  [--contract-meta DIR] --out results.json [--markdown results.md]
  v0.py synthetic --out DIR [--seed S]          (data marked SYNTHETIC, for testing the analysis)
  v0.py power     [--markdown]                   (the tables of PREREGISTRATION §9)
  v0.py timelog   start|pause|resume|stop|note|show --log FILE --template ID [--text T]
  v0.py labels-check --packet DIR LABELS.json   (validate a rater's labels against the packet)
"""

from __future__ import annotations

import argparse
import os
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

from tastir_v0 import cli  # noqa: E402

if __name__ == "__main__":
    sys.exit(cli.main(sys.argv[1:], argparse))
