"""Running Tastir on a page: the probe (fragment and screenshot), `tastir measure --fragment`, then
`tastir check`. The fragment is kept because the planting tool reads its computed styles.

Nothing here interprets results; it runs the frozen tools and records what they said, how long they
took and whether they failed. A failure is a result (recorded), never a silent skip.
"""

from __future__ import annotations

import json
import os
import subprocess
import time
from dataclasses import dataclass, field
from pathlib import Path

from .common import REPO_ROOT, read_json


@dataclass
class Tools:
    tastir: str = str(REPO_ROOT / "target" / "debug" / "tastir")
    node: str = "node"
    probe_cli: str = str(REPO_ROOT / "probe" / "src" / "cli.ts")
    viewport: tuple[int, int] = (1280, 2400)
    dpr: int = 2
    system_fonts: bool = True
    timeout_s: int = 300
    extra_env: dict = field(default_factory=dict)

    def describe(self) -> dict:
        return {
            "tastir": self.tastir,
            "probe_cli": self.probe_cli,
            "viewport": list(self.viewport),
            "dpr": self.dpr,
            "system_fonts": self.system_fonts,
        }


@dataclass
class Measured:
    ok: bool
    scene: str | None
    fragment: str | None
    screenshot: str | None
    seconds: float
    error: str | None = None


def _run(cmd: list[str], tools: Tools, cwd: Path | None = None) -> subprocess.CompletedProcess:
    env = dict(os.environ)
    env.update(tools.extra_env)
    return subprocess.run(
        cmd,
        cwd=str(cwd or REPO_ROOT),
        capture_output=True,
        text=True,
        timeout=tools.timeout_s,
        env=env,
    )


def measure(
    html: str | os.PathLike,
    out_dir: str | os.PathLike,
    stem: str,
    tools: Tools,
    *,
    viewport: tuple[int, int] | None = None,
    screenshot: bool = False,
) -> Measured:
    """Probe `html` and build its scene into out_dir/<stem>.{fragment,scene}.json (and .png)."""
    out = Path(out_dir)
    out.mkdir(parents=True, exist_ok=True)
    frag = out / f"{stem}.fragment.json"
    fonts = out / f"{stem}.fonts"
    scene = out / f"{stem}.scene.json"
    png = out / f"{stem}.png"
    vw, vh = viewport or tools.viewport
    t0 = time.monotonic()
    cmd = [
        tools.node,
        tools.probe_cli,
        str(Path(html).resolve()),
        "--out",
        str(frag),
        "--fonts-dir",
        str(fonts),
        "--viewport",
        f"{vw}x{vh}",
        "--dpr",
        str(tools.dpr),
    ]
    if not tools.system_fonts:
        cmd.append("--no-system-fonts")
    if screenshot:
        cmd += ["--screenshot", str(png)]
    try:
        p = _run(cmd, tools)
    except subprocess.TimeoutExpired:
        return Measured(False, None, None, None, time.monotonic() - t0, "probe timeout")
    if p.returncode != 0 or not frag.exists():
        return Measured(False, None, None, None, time.monotonic() - t0, "probe: " + p.stderr.strip()[-2000:])
    try:
        q = _run(
            [tools.tastir, "measure", "--fragment", str(frag), "--fonts-dir", str(fonts), "--out", str(scene)],
            tools,
        )
    except subprocess.TimeoutExpired:
        return Measured(False, None, str(frag), None, time.monotonic() - t0, "measure timeout")
    if q.returncode != 0 or not scene.exists():
        return Measured(False, None, str(frag), None, time.monotonic() - t0, "measure: " + q.stderr.strip()[-2000:])
    return Measured(
        True, str(scene), str(frag), str(png) if screenshot and png.exists() else None, time.monotonic() - t0
    )


@dataclass
class Checked:
    ok: bool
    findings: str | None
    summary: dict | None
    error: str | None = None
    notes: str | None = None


def check(scene: str | os.PathLike, contract: str | os.PathLike, out: str | os.PathLike, tools: Tools) -> Checked:
    """`tastir check scene contract` → out (findings JSON). Exit 0 and 1 are both a finished check."""
    try:
        p = _run([tools.tastir, "check", str(scene), str(contract)], tools)
    except subprocess.TimeoutExpired:
        return Checked(False, None, None, "check timeout")
    if p.returncode not in (0, 1):
        return Checked(False, None, None, "check: " + (p.stderr.strip() or p.stdout.strip())[-2000:])
    Path(out).parent.mkdir(parents=True, exist_ok=True)
    Path(out).write_text(p.stdout, encoding="utf-8")
    try:
        doc = json.loads(p.stdout)
    except ValueError as exc:
        return Checked(False, None, None, f"check: output is not JSON ({exc})")
    return Checked(True, str(out), doc.get("summary"), None, p.stderr.strip()[-4000:] or None)


def validate(paths: list[str], tools: Tools) -> tuple[bool, str]:
    p = _run([tools.tastir, "validate", *paths], tools)
    return p.returncode == 0, (p.stdout + p.stderr).strip()


def load(path: str | None):
    return read_json(path) if path else None
