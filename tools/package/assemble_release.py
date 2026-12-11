"""The files of one release, put together from what packages.yml built on each platform.

  python3 tools/package/assemble_release.py <artifacts-dir> <out-dir> --version 0.1.0 \\
      --commit <sha> [--notes <file>]

<artifacts-dir> holds one directory per target (`tastir-<target>/`, as the workflow's artifacts are
downloaded), each with the four packages of `scripts/package.sh` and their SHA256SUMS. <out-dir>
gets the command line archive and the wheel of every target, the two npm packages (the ones built
on Linux x86_64; they do not depend on the platform), SOURCE_COMMIT (the commit they were built
from: publish.yml refuses files of another one), and one SHA256SUMS over all of them.

A pre-release version is refused: maturin names its wheel by PEP 440 (`0.2.0rc1`), and no release
has needed that mapping yet.

A missing target, a missing or extra file, or a checksum that differs is an error: nothing partial
is released. `--notes` also writes the release page's text from docs/releases/<version>.md, with
its relative links made absolute on the tag (a release page does not resolve them).
Standard library only.
"""
import argparse
import hashlib
import posixpath
import re
import shutil
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
REPOSITORY = "https://github.com/iSltanX/tastir"
# Every released target, with the platform part of its wheel's name.
TARGETS = {
    "aarch64-apple-darwin": r"macosx_\d+_\d+_arm64",
    "x86_64-unknown-linux-gnu": r"manylinux_2_28_x86_64",
    "aarch64-unknown-linux-gnu": r"manylinux_2_28_aarch64",
    "x86_64-pc-windows-msvc": r"win_amd64",
}
NPM_FROM = "x86_64-unknown-linux-gnu"


def sha256(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def read_sums(directory):
    """{name: digest} of a SHA256SUMS, after checking it against exactly the files beside it."""
    sums_file = directory / "SHA256SUMS"
    if not sums_file.is_file():
        sys.exit(f"{directory.name}: no SHA256SUMS")
    sums = {}
    for line in sums_file.read_text(encoding="utf-8").splitlines():
        digest, name = line.split("  ", 1)
        sums[name] = digest
    present = {f.name for f in directory.iterdir() if f.name != "SHA256SUMS"}
    if present != set(sums):
        sys.exit(f"{directory.name}: SHA256SUMS names {sorted(sums)}, the directory holds {sorted(present)}")
    for name, digest in sums.items():
        if sha256(directory / name) != digest:
            sys.exit(f"{directory.name}/{name}: SHA-256 differs from SHA256SUMS")
    return sums


def one(names, pattern, where):
    found = [n for n in names if re.fullmatch(pattern, n)]
    if len(found) != 1:
        sys.exit(f"{where}: expected one file matching {pattern}, found {found}")
    return found[0]


def notes(version, tag):
    source = ROOT / "docs/releases" / f"{version}.md"
    text = source.read_text(encoding="utf-8")
    text = re.sub(r"\A\s*<!--.*?-->\s*", "", text, flags=re.S)  # instructions to the editor

    def absolute(match):
        link = match.group(1)
        if link.startswith("#") or re.match(r"[a-z][a-z0-9+.-]*:", link):
            return match.group(0)
        path, mark, anchor = link.partition("#")
        resolved = posixpath.normpath(posixpath.join("docs/releases", path))
        if resolved.startswith("..") or not (ROOT / resolved).exists():
            sys.exit(f"{source.name}: the link {link} names no file of the repository")
        return f"]({REPOSITORY}/blob/{tag}/{resolved}{mark}{anchor})"

    return re.sub(r"\]\(([^)\s]+)\)", absolute, text)


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("artifacts")
    ap.add_argument("out")
    ap.add_argument("--version", required=True)
    ap.add_argument("--commit", required=True)
    ap.add_argument("--notes")
    args = ap.parse_args()
    if not re.fullmatch(r"[0-9]+\.[0-9]+\.[0-9]+", args.version):
        sys.exit(f"not a release version (X.Y.Z): {args.version}")
    if not re.fullmatch(r"[0-9a-f]{40}", args.commit):
        sys.exit(f"not a commit: {args.commit}")
    version = re.escape(args.version)
    artifacts, out = Path(args.artifacts), Path(args.out)

    expected = {f"tastir-{t}" for t in TARGETS}
    present = {d.name for d in artifacts.iterdir() if d.is_dir()}
    if present != expected:
        sys.exit(f"{artifacts}: expected {sorted(expected)}, found {sorted(present)}")
    chosen = []
    for target, platform in TARGETS.items():
        directory = artifacts / f"tastir-{target}"
        names = read_sums(directory)
        if len(names) != 4:
            sys.exit(f"{directory.name}: expected four packages, found {sorted(names)}")
        chosen.append(directory / one(names, rf"tastir-{version}-{re.escape(target)}\.tar\.gz", directory.name))
        chosen.append(directory / one(names, rf"tastir-{version}-cp310-abi3-{platform}\.whl", directory.name))
        if target == NPM_FROM:
            chosen.append(directory / one(names, rf"tastir-core-{version}\.tgz", directory.name))
            chosen.append(directory / one(names, rf"tastir-probe-{version}\.tgz", directory.name))

    if out.exists() and any(out.iterdir()):
        sys.exit(f"{out} is not empty")
    out.mkdir(parents=True, exist_ok=True)
    for f in chosen:
        shutil.copyfile(f, out / f.name)
    (out / "SOURCE_COMMIT").write_bytes(f"{args.commit}\n".encode())
    lines = [f"{sha256(out / n)}  {n}\n" for n in sorted([f.name for f in chosen] + ["SOURCE_COMMIT"])]
    (out / "SHA256SUMS").write_bytes("".join(lines).encode())
    sys.stdout.write("".join(lines))
    print(f"release {args.version}: {len(chosen)} packages, SOURCE_COMMIT and SHA256SUMS in {out}")
    if args.notes:
        text = notes(args.version, f"v{args.version}")
        Path(args.notes).write_text(text, encoding="utf-8")
        print(f"release notes: {args.notes}")
        if re.search(r"^> \*\*(Draft|مسودة):\*\*", text, re.M):
            print(f"::warning::the release notes still say they are a draft: edit docs/releases/{args.version}.md "
                  "or the draft release before publishing it")


if __name__ == "__main__":
    main()
