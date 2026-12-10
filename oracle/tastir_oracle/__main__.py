"""Protocol loop: JSON Lines on stdin/stdout.

  {"kind": "capabilities"}                 -> {"kinds": [...]}
  {"id", "kind", "input"}                  -> {"id", "output": {...}}
                                           or {"id", "unsupported": "<reason>"}
                                           or {"id", "error": "<message>"}   (a crash: counts as a failure)
"""
import json
import sys

from .check import Unsupported, check
from .fragment import fragment_scene
from .moments import outline_moments
from .plan import plan
from .text import glyph_bounds, mark_split, measure_text, predict_ink, script_ink

HANDLERS = {
    "measure-text": measure_text,
    "ink-prediction": predict_ink,
    "glyph-bounds": glyph_bounds,
    "mark-split": mark_split,
    "script-ink": script_ink,
    "check": check,
    "outline-moments": outline_moments,
    "plan": plan,
    "fragment-scene": fragment_scene,
}


def handle(request):
    if request.get("kind") == "capabilities":
        return {"kinds": sorted(HANDLERS)}
    case_id = request.get("id")
    handler = HANDLERS.get(request.get("kind"))
    if handler is None:
        return {"id": case_id, "unsupported": f"kind {request.get('kind')!r}"}
    try:
        return {"id": case_id, "output": handler(request["input"])}
    except Unsupported as e:
        return {"id": case_id, "unsupported": str(e)}
    except Exception as e:  # noqa: BLE001 - a crash is reported to the runner, not hidden
        return {"id": case_id, "error": f"{type(e).__name__}: {e}"}


def main():
    for line in sys.stdin:
        if line.strip():
            sys.stdout.write(json.dumps(handle(json.loads(line)), ensure_ascii=False) + "\n")
            sys.stdout.flush()


if __name__ == "__main__":
    main()
