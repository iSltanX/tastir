"""Contract-writing time log (CONTRACT-AUTHORING.md §4): one JSON line per event, written by the
author while writing. Active time is the sum of start/resume → pause/stop intervals."""

from __future__ import annotations

import json
import time
from pathlib import Path

TIMELOG_FORMAT = "tastir-v0.timelog/0.1"
EVENTS = ("start", "pause", "resume", "stop", "note")


def append(log: str, template: str, action: str, author: str | None = None, text: str | None = None,
           now: float | None = None) -> dict:
    ev = {"format": TIMELOG_FORMAT, "template": template, "event": action,
          "at": time.strftime("%Y-%m-%dT%H:%M:%S%z", time.localtime(now if now is not None else time.time())),
          "t": now if now is not None else time.time()}
    if author:
        ev["author"] = author
    if text:
        ev["text"] = text
    Path(log).parent.mkdir(parents=True, exist_ok=True)
    with open(log, "a", encoding="utf-8") as f:
        f.write(json.dumps(ev, ensure_ascii=False) + "\n")
    return ev


def read(log: str, template: str | None = None) -> list[dict]:
    out = []
    p = Path(log)
    if not p.exists():
        return out
    for line in p.read_text(encoding="utf-8").splitlines():
        if line.strip():
            ev = json.loads(line)
            if template is None or ev.get("template") == template:
                out.append(ev)
    return out


def active_minutes(events: list[dict]) -> dict:
    """Active minutes and the problems of a template's events (an interval left open, an event out of
    order). An open interval is not closed by guessing: it is reported."""
    total, open_at, problems = 0.0, None, []
    state = "idle"
    for ev in events:
        e = ev["event"]
        if e in ("start", "resume"):
            if state == "running":
                problems.append(f"{e} while running at {ev['at']}")
                continue
            if e == "start" and state != "idle":
                problems.append(f"start after {state} at {ev['at']}")
            open_at, state = ev["t"], "running"
        elif e in ("pause", "stop"):
            if state != "running":
                problems.append(f"{e} while {state} at {ev['at']}")
            else:
                total += ev["t"] - open_at
            open_at, state = None, ("stopped" if e == "stop" else "paused")
    if state == "running":
        problems.append("the last interval is still open (no pause or stop)")
    return {"minutes_active": round(total / 60.0, 2), "state": state, "problems": problems}


def command(a) -> int:
    if a.action == "show":
        evs = read(a.log, a.template)
        res = active_minutes(evs)
        print(json.dumps({"template": a.template, "events": len(evs), **res}, ensure_ascii=False))
        return 0 if not res["problems"] else 1
    append(a.log, a.template, a.action, a.author, a.text)
    print(json.dumps({"template": a.template, "event": a.action, **active_minutes(read(a.log, a.template))},
                     ensure_ascii=False))
    return 0
