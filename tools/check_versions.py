"""Every package carries the one version of the workspace (`[workspace.package] version`).

The sources that cannot inherit it (the Python binding is a workspace of its own, the npm packages
are JSON) repeat it, and this check refuses any that differs, with the Cargo lock files. So do the
documents a reader installs from (the READMEs, the guides): every release link and file name in them
is this version's. And docs/releases/<version>.md exists, with a title that names the version: it
becomes the title of the release page.

  python3 tools/check_versions.py            check (exit 1 on a difference)
  python3 tools/check_versions.py --print    print the version, after the check

Standard library only (no tomllib: it needs Python 3.11).
"""
import json
import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
# Where a reader copies an install command or follows a link to the sources of the release.
DOCUMENTS = ("README.md", "examples/README.md", "docs/guide/*/*.md", "packages/*/README.md", "crates/*/README.md")
# tastir/blob/v0.1.0/…, tastir-0.1.0-…, tastir-core-0.1.0.tgz
RELEASED = re.compile(r"(?:iSltanX/tastir/(?:blob|tree|releases/(?:tag|download))/v|\btastir-(?:core-|probe-)?)(\d+\.\d+\.\d+)")


def table(text, header):
    """The lines of a TOML table, up to the next table."""
    match = re.search(rf"^\[{re.escape(header)}\]\n(.*?)(?=^\[|\Z)", text, re.M | re.S)
    return match.group(1) if match else ""


def toml_version(path, header):
    match = re.search(r'^version\s*=\s*"([^"]+)"', table((ROOT / path).read_text(encoding="utf-8"), header), re.M)
    return match.group(1) if match else None


def lock_versions(path):
    """The version of every `tastir*` package a Cargo.lock records."""
    text = (ROOT / path).read_text(encoding="utf-8")
    return re.findall(r'^name = "(tastir[^"]*)"\nversion = "([^"]+)"', text, re.M)


def load(path):
    return json.loads((ROOT / path).read_text(encoding="utf-8"))


def main():
    version = toml_version("Cargo.toml", "workspace.package")
    if not version:
        sys.exit("Cargo.toml has no [workspace.package] version")
    found = [("crates/tastir-py/Cargo.toml", toml_version("crates/tastir-py/Cargo.toml", "package"))]
    for path in ("packages/core/package.json", "probe/package.json", "probe/package-lock.json"):
        found.append((path, load(path).get("version")))
    found.append(("probe/package-lock.json (packages.\"\")", load("probe/package-lock.json")["packages"][""].get("version")))
    for path in ("Cargo.lock", "crates/tastir-py/Cargo.lock"):
        entries = lock_versions(path)
        if not entries:
            sys.exit(f"{path} records no tastir package")
        found += [(f"{path}: {name}", v) for name, v in entries]
    # Every crate of the workspace inherits the version instead of writing one.
    for manifest in sorted(ROOT.glob("crates/*/Cargo.toml")):
        if manifest.parent.name != "tastir-py" and not re.search(r"^version\.workspace\s*=\s*true", manifest.read_text(encoding="utf-8"), re.M):
            found.append((str(manifest.relative_to(ROOT)), "(does not inherit version.workspace)"))
    # A published crate names its siblings by version; they are released together, so exactly.
    siblings = re.findall(r'^(tastir-[a-z]+)\s*=\s*\{[^}\n]*\bpath\s*=[^}\n]*\}',
                          table((ROOT / "Cargo.toml").read_text(encoding="utf-8"), "workspace.dependencies"), re.M)
    if not siblings:
        sys.exit("Cargo.toml: no tastir path dependency in [workspace.dependencies]")
    for name in siblings:
        line = re.search(rf'^{name}\s*=.*$', (ROOT / "Cargo.toml").read_text(encoding="utf-8"), re.M).group(0)
        pinned = re.search(r'\bversion\s*=\s*"=([^"]+)"', line)
        found.append((f"Cargo.toml: the dependency {name}", pinned.group(1) if pinned else "(no exact version)"))
    for pattern in DOCUMENTS:
        for path in sorted(ROOT.glob(pattern)):
            for number, line in enumerate(path.read_text(encoding="utf-8").splitlines(), 1):
                found += [(f"{path.relative_to(ROOT).as_posix()}:{number}", v) for v in RELEASED.findall(line)]
    notes = ROOT / "docs/releases" / f"{version}.md"
    title = re.search(r"^# (.+)$", notes.read_text(encoding="utf-8"), re.M) if notes.is_file() else None
    named = title and re.search(r"\d+\.\d+\.\d+", title.group(1))
    found.append((f"docs/releases/{version}.md: its title", named.group(0) if named else "(no title that names the version)"))
    bad = [f"{where}: {v}" for where, v in found if v != version]
    if bad:
        print(f"versions differ from the workspace's {version}:", *bad, sep="\n  ", file=sys.stderr)
        sys.exit(1)
    if "--print" in sys.argv:
        print(version)
    else:
        print(f"versions: {len(found)} places agree on {version}")


if __name__ == "__main__":
    main()
