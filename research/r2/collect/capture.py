#!/usr/bin/env python3
"""R2 capture tool: page -> probe fragment + scene + screenshot, stored in a content-addressed corpus folder.

Local pages only in this round: http(s) inputs are refused unless --allow-live (never exercised here).
See README.md (Arabic) for formats and the fingerprint normalisation.
"""
import argparse
import datetime
import hashlib
import json
import os
import re
import shutil
import subprocess
import sys
import tempfile
from pathlib import Path
from urllib.parse import unquote, urlparse

CAPTURE_PY_VERSION = "0.1.0"
FORMAT = "tastir.r2.capture/0.1"
REPO_ROOT = Path(__file__).resolve().parents[3]

# Fields of fragment.json that change between two runs on identical input.
# They are excluded from the fingerprint (and only from it) by normalising a copy.
# Each entry is a path of JSON keys.
FRAGMENT_VOLATILE = [["diagnostics", "elapsed_ms"]]

EXIT_OK, EXIT_FAIL, EXIT_USAGE = 0, 1, 2


class UsageError(Exception):
    pass


def sha256_bytes(b):
    return hashlib.sha256(b).hexdigest()


def sha256_file(p):
    h = hashlib.sha256()
    with open(p, "rb") as f:
        for chunk in iter(lambda: f.read(1 << 20), b""):
            h.update(chunk)
    return h.hexdigest()


def normalise_fragment(raw):
    """Bytes of fragment.json with the volatile fields removed, canonical JSON."""
    obj = json.loads(raw.decode("utf-8"))
    for path in FRAGMENT_VOLATILE:
        cur = obj
        for k in path[:-1]:
            cur = cur.get(k) if isinstance(cur, dict) else None
            if cur is None:
                break
        if isinstance(cur, dict):
            cur.pop(path[-1], None)
    return json.dumps(obj, sort_keys=True, ensure_ascii=False, separators=(",", ":")).encode("utf-8")


def fingerprint_digest(name, path):
    """sha256 used in the fingerprint for one content file."""
    if name == "fragment.json":
        with open(path, "rb") as f:
            return sha256_bytes(normalise_fragment(f.read()))
    return sha256_file(path)


def capture_id(digests):
    """digests: {name: sha256}. First 16 hex chars of sha256 over sorted '<name> <sha256>\\n' lines."""
    text = "".join("%s %s\n" % (n, digests[n]) for n in sorted(digests))
    return sha256_bytes(text.encode("utf-8"))[:16]


def content_files(root):
    """Relative names (posix) of the content files in a capture folder (not capture.json)."""
    out = []
    for dirpath, _, files in os.walk(root):
        for fn in files:
            rel = Path(dirpath, fn).relative_to(root).as_posix()
            if rel != "capture.json":
                out.append(rel)
    return sorted(out)


def slugify(text):
    s = re.sub(r"[^a-z0-9]+", "-", text.lower()).strip("-")
    return s[:60].strip("-") or "page"


def classify_input(arg):
    """Returns (kind, value): ('live', url) or ('local', Path)."""
    u = urlparse(arg)
    if u.scheme in ("http", "https"):
        return "live", arg
    if u.scheme == "file":
        return "local", Path(unquote(u.path))
    if u.scheme and len(u.scheme) > 1:
        raise UsageError("unsupported input scheme %r: %s" % (u.scheme, arg))
    return "local", Path(arg)


def slug_for(kind, value):
    if kind == "live":
        u = urlparse(value)
        return slugify(u.netloc + u.path)
    return slugify(value.stem if value.suffix else value.name)


def utc_now():
    return datetime.datetime.now(datetime.timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ")


def run(cmd, timeout=300):
    return subprocess.run(cmd, capture_output=True, text=True, timeout=timeout)


def git_head():
    try:
        r = run(["git", "-C", str(REPO_ROOT), "rev-parse", "HEAD"], 30)
        return r.stdout.strip() if r.returncode == 0 else None
    except Exception:
        return None


def build_capture_json(args, cap_id, input_arg, kind, fragment, files, tastir_version):
    return {
        "format": FORMAT,
        "capture_id": cap_id,
        "input": input_arg,
        "final_uri": fragment.get("source", {}).get("uri"),
        "live": kind == "live",
        "document_sha256": fragment.get("source", {}).get("sha256"),
        "captured_at": utc_now(),
        "tools": {
            "adapter": fragment.get("adapter"),
            "tastir": tastir_version,
            "capture_py": CAPTURE_PY_VERSION,
            "repo_commit": git_head(),
        },
        "options": {
            "viewport": args.viewport,
            "dpr": int(args.dpr) if args.dpr == int(args.dpr) else args.dpr,
            "settle_ms": args.settle,
            "system_fonts": not args.no_system_fonts,
        },
        "fingerprint": {
            "algorithm": "sha256 of sorted lines '<name> <sha256>\\n', first 16 hex chars",
            "normalised": {"fragment.json": ["/".join(p) for p in FRAGMENT_VOLATILE]},
        },
        "files": files,
        "note": args.note,
    }


def dump_capture_json(obj):
    return json.dumps(obj, sort_keys=True, ensure_ascii=False, indent=1) + "\n"


def capture_one(args, input_arg, tastir, probe):
    """Returns (status, capture_id, dirname). Raises RuntimeError on failure."""
    kind, value = classify_input(input_arg)
    if kind == "local":
        if not value.is_file():
            raise RuntimeError("input file not found: %s" % value)
        probe_input = str(value.resolve())
    else:
        probe_input = value
    tmp = Path(tempfile.mkdtemp(prefix="r2-capture-"))
    try:
        cmd = ["node", str(probe), probe_input, "--out", "fragment.json", "--fonts-dir", "fonts",
               "--screenshot", "viewport.png", "--viewport", args.viewport, "--dpr", "%g" % args.dpr]
        if args.settle is not None:
            cmd += ["--settle", str(args.settle)]
        if args.no_system_fonts:
            cmd.append("--no-system-fonts")
        r = subprocess.run(cmd, cwd=tmp, capture_output=True, text=True, timeout=600)
        if r.returncode != 0:
            raise RuntimeError("probe failed (rc %d): %s" % (r.returncode, (r.stderr or r.stdout).strip()[-500:]))
        r = subprocess.run([str(tastir), "measure", "--fragment", "fragment.json", "--fonts-dir", "fonts",
                            "--out", "scene.json"], cwd=tmp, capture_output=True, text=True, timeout=300)
        if r.returncode != 0:
            raise RuntimeError("tastir measure failed (rc %d): %s" % (r.returncode, (r.stderr or r.stdout).strip()[-500:]))
        r = subprocess.run([str(tastir), "validate", "scene.json"], cwd=tmp, capture_output=True, text=True, timeout=300)
        if r.returncode != 0:
            raise RuntimeError("tastir validate failed (rc %d): %s" % (r.returncode, (r.stderr or r.stdout).strip()[-500:]))
        (tmp / "fonts").mkdir(exist_ok=True)

        names = content_files(tmp)
        digests = {n: fingerprint_digest(n, tmp / n) for n in names}
        cap_id = capture_id(digests)
        dirname = "%s--%s" % (slug_for(kind, value), cap_id)
        dest = Path(args.out) / dirname

        if dest.exists():
            problems = verify_dir(dest)
            if problems:
                raise RuntimeError("folder %s exists but does not verify: %s" % (dirname, "; ".join(problems)))
            return "unchanged", cap_id, dirname

        files = {n: {"sha256": sha256_file(tmp / n), "bytes": (tmp / n).stat().st_size} for n in names}
        with open(tmp / "fragment.json", "rb") as f:
            fragment = json.loads(f.read().decode("utf-8"))
        lv = run([str(tastir), "--version"], 30).stdout.strip()
        cj = build_capture_json(args, cap_id, input_arg, kind, fragment, files, lv)
        (tmp / "capture.json").write_text(dump_capture_json(cj), encoding="utf-8")
        Path(args.out).mkdir(parents=True, exist_ok=True)
        staging = Path(tempfile.mkdtemp(prefix=".staging-", dir=args.out))
        try:
            shutil.copytree(tmp, staging / "x")
            os.rename(staging / "x", dest)
        finally:
            shutil.rmtree(staging, ignore_errors=True)
        return "new", cap_id, dirname
    finally:
        shutil.rmtree(tmp, ignore_errors=True)


def verify_dir(d):
    """Problems (list of strings) for one capture folder."""
    problems = []
    cj_path = d / "capture.json"
    if not cj_path.is_file():
        return ["capture.json missing"]
    try:
        cj = json.loads(cj_path.read_text(encoding="utf-8"))
    except Exception as e:
        return ["capture.json unreadable: %s" % e]
    recorded = cj.get("files", {})
    on_disk = content_files(d)
    for n in sorted(set(recorded) - set(on_disk)):
        problems.append("missing file %s" % n)
    for n in sorted(set(on_disk) - set(recorded)):
        problems.append("unrecorded file %s" % n)
    digests = {}
    for n in sorted(set(recorded) & set(on_disk)):
        p = d / n
        if sha256_file(p) != recorded[n].get("sha256"):
            problems.append("sha256 mismatch %s" % n)
        if p.stat().st_size != recorded[n].get("bytes"):
            problems.append("byte count mismatch %s" % n)
        try:
            digests[n] = fingerprint_digest(n, p)
        except Exception as e:
            problems.append("cannot fingerprint %s: %s" % (n, e))
    if not problems:
        cid = capture_id(digests)
        if cid != cj.get("capture_id"):
            problems.append("capture_id %s does not match recomputed %s" % (cj.get("capture_id"), cid))
        if not d.name.endswith("--" + cid):
            problems.append("folder name %s does not end with --%s" % (d.name, cid))
    return problems


def verify_corpus(root):
    root = Path(root)
    if not root.is_dir():
        print("not a directory: %s" % root, file=sys.stderr)
        return EXIT_USAGE
    bad = 0
    n = 0
    for d in sorted(p for p in root.iterdir() if p.is_dir() and not p.name.startswith(".")):
        n += 1
        problems = verify_dir(d)
        if problems:
            bad += 1
            for p in problems:
                print("FAIL %s: %s" % (d.name, p))
        else:
            print("ok   %s" % d.name)
    print("%d folder(s), %d with problems" % (n, bad))
    return EXIT_FAIL if bad else EXIT_OK


def parse_args(argv):
    ap = argparse.ArgumentParser(prog="capture.py", description=__doc__)
    ap.add_argument("inputs", nargs="*", help="local HTML path or file:// URL")
    ap.add_argument("--out", help="corpus directory")
    ap.add_argument("--tastir")
    ap.add_argument("--probe")
    ap.add_argument("--viewport", default="1280x900")
    ap.add_argument("--dpr", type=float, default=1.0)
    ap.add_argument("--settle", type=int)
    ap.add_argument("--no-system-fonts", action="store_true")
    ap.add_argument("--note", default="")
    ap.add_argument("--allow-live", action="store_true")
    ap.add_argument("--verify", metavar="CORPUS_DIR")
    try:
        return ap.parse_args(argv)
    except SystemExit as e:
        raise UsageError("bad arguments") if e.code not in (0, None) else e


def main(argv=None):
    argv = sys.argv[1:] if argv is None else argv
    try:
        args = parse_args(argv)
    except UsageError:
        return EXIT_USAGE
    if args.verify:
        return verify_corpus(args.verify)
    if not args.inputs or not args.out:
        print("usage: capture.py --out <corpus-dir> [options] <input>...  |  --verify <corpus-dir>", file=sys.stderr)
        return EXIT_USAGE
    if not re.fullmatch(r"\d+x\d+", args.viewport):
        print("--viewport expects WxH", file=sys.stderr)
        return EXIT_USAGE
    # Refuse live inputs before anything else runs (no browser, no network).
    try:
        classified = [classify_input(i) for i in args.inputs]
    except UsageError as e:
        print(str(e), file=sys.stderr)
        return EXIT_USAGE
    if any(k == "live" for k, _ in classified) and not args.allow_live:
        print("refused: live http(s) input needs --allow-live (this round captures local pages only)", file=sys.stderr)
        return EXIT_USAGE
    tastir = Path(args.tastir or os.environ.get("TASTIR_BIN") or REPO_ROOT / "target" / "release" / "tastir")
    probe = Path(args.probe or REPO_ROOT / "probe" / "src" / "cli.ts")
    for label, p in (("tastir", tastir), ("probe", probe)):
        if not p.is_file():
            print("%s not found: %s" % (label, p), file=sys.stderr)
            return EXIT_USAGE
    out = Path(args.out)
    out.mkdir(parents=True, exist_ok=True)
    index = out / "index.jsonl"
    failed = 0
    for inp in args.inputs:
        entry = {"input": inp, "time": utc_now()}
        try:
            status, cid, dirname = capture_one(args, inp, tastir, probe)
            entry.update(id=cid, status=status, dir=dirname)
            print("%s %s %s" % (status, cid, dirname))
        except Exception as e:  # any failure is recorded, the next input still runs
            failed += 1
            entry.update(id=None, status="failed", reason=str(e))
            print("failed %s: %s" % (inp, e), file=sys.stderr)
        with open(index, "a", encoding="utf-8") as f:
            f.write(json.dumps(entry, sort_keys=True, ensure_ascii=False) + "\n")
    return EXIT_FAIL if failed else EXIT_OK


if __name__ == "__main__":
    sys.exit(main())
