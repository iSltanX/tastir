"""What is inside the built artifacts: checked before anything is installed.

  python3 tools/package/inspect.py <dist-dir> <extract-dir> <forbidden path>...

For each of the four artifacts: its SHA-256 matches SHA256SUMS; it carries LICENSE-MIT,
LICENSE-APACHE and THIRD-PARTY-NOTICES.md; the npm ones are still `"private": true`; and no file in
it contains any of the forbidden strings (the builder's home and checkout). Extracts each artifact
into <extract-dir>/<core|probe|wheel|cli>. Standard library only.
"""
import hashlib
import json
import sys
import tarfile
import zipfile
from pathlib import Path

REQUIRED = {"LICENSE-MIT", "LICENSE-APACHE", "THIRD-PARTY-NOTICES.md"}


def main():
    dist, out, forbidden = Path(sys.argv[1]), Path(sys.argv[2]), [s.encode() for s in sys.argv[3:] if s]
    problems = []
    sums = dict(reversed(line.split("  ", 1)) for line in (dist / "SHA256SUMS").read_text(encoding="utf-8").splitlines())
    files = {f.name for f in dist.iterdir() if f.name != "SHA256SUMS"}
    if files != set(sums):
        problems.append(f"SHA256SUMS names {sorted(sums)}, the directory holds {sorted(files)}")
    for name, digest in sums.items():
        if hashlib.sha256((dist / name).read_bytes()).hexdigest() != digest:
            problems.append(f"{name}: SHA-256 differs from SHA256SUMS")
    kinds = {"core": "tastir-core-*.tgz", "probe": "tastir-probe-*.tgz", "wheel": "tastir-*.whl", "cli": "tastir-*.tar.gz"}
    for kind, pattern in kinds.items():
        found = sorted(dist.glob(pattern))
        if len(found) != 1:
            problems.append(f"{kind}: expected one {pattern}, found {len(found)}")
            continue
        target = out / kind
        target.mkdir(parents=True)
        if found[0].suffix == ".whl":
            with zipfile.ZipFile(found[0]) as z:
                z.extractall(target)
        else:
            with tarfile.open(found[0]) as t:
                t.extractall(target, filter="data") if hasattr(tarfile, "data_filter") else t.extractall(target)
        inside = [f for f in target.rglob("*") if f.is_file()]
        missing = REQUIRED - {f.name for f in inside}
        if missing:
            problems.append(f"{kind}: missing {sorted(missing)}")
        for f in inside:
            data = f.read_bytes()
            for s in forbidden:
                if s in data:
                    problems.append(f"{kind}: {f.relative_to(target)} contains the local path {s.decode()}")
        if kind in ("core", "probe"):
            manifest = json.loads((target / "package" / "package.json").read_text(encoding="utf-8"))
            if manifest.get("private") is not True:
                problems.append(f"{kind}: package.json is not private")
        print(f"{kind}: {found[0].name}, {len(inside)} files, licenses and notices present")
    if problems:
        print(*problems, sep="\n", file=sys.stderr)
        sys.exit(1)


if __name__ == "__main__":
    main()
