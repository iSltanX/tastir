"""THIRD-PARTY-NOTICES.md of one distributed artifact: every third-party crate compiled into it.

  python3 tools/package/notices.py --manifest Cargo.toml --package tastir-cli \\
      --target aarch64-apple-darwin --out <file>

The crates are those `--package` reaches through normal dependencies on `--target` (procedural
macros and build scripts run at build time and are not part of the artifact). Each is listed with
its license expression and the texts of its license files from the local cargo registry. The full
Apache-2.0 text is not repeated: the artifact ships it as LICENSE-APACHE.

The repository's own THIRD-PARTY-NOTICES.md (tools/check_licenses.py) names only the licenses that
ask more than MIT or Apache-2.0; an artifact that carries the compiled code also carries the MIT
copyright lines, which is what this file adds. A crate that is MIT alone and ships no license text
is an error. Standard library only.
"""
import argparse
import json
import re
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
LICENSE_FILE = re.compile(r"(?i)^(licen[cs]e|copying|notice|copyright|unlicense)")


def linked(meta, package):
    """The packages `package` compiles into its artifact."""
    nodes = {n["id"]: n for n in meta["resolve"]["nodes"]}
    by_id = {p["id"]: p for p in meta["packages"]}
    root = next((p["id"] for p in meta["packages"] if p["name"] == package and not p["source"]), None)
    if root is None:
        sys.exit(f"no local package {package}")
    seen, stack = set(), [root]
    while stack:
        pid = stack.pop()
        if pid in seen:
            continue
        if any("proc-macro" in t["kind"] for t in by_id[pid]["targets"]):
            continue
        seen.add(pid)
        for dep in nodes[pid]["deps"]:
            if any(k["kind"] is None for k in dep["dep_kinds"]):
                stack.append(dep["pkg"])
    return sorted((by_id[p] for p in seen if by_id[p]["source"]), key=lambda p: (p["name"], p["version"]))


def is_apache_text(text):
    return "Apache License" in text and "Version 2.0, January 2004" in text and "TERMS AND CONDITIONS" in text


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--manifest", required=True)
    ap.add_argument("--package", required=True)
    ap.add_argument("--target", required=True)
    ap.add_argument("--out", required=True)
    args = ap.parse_args()
    cmd = ["cargo", "metadata", "--format-version", "1", "--locked",
           "--manifest-path", args.manifest, "--filter-platform", args.target]
    meta = json.loads(subprocess.run(cmd, cwd=ROOT, check=True, capture_output=True, encoding="utf-8").stdout)
    crates = linked(meta, args.package)
    if not crates:
        sys.exit(f"{args.package}: no third-party crate found, which cannot be right")

    out = [
        "# Third-party notices\n\n",
        "Tastir is licensed `MIT OR Apache-2.0` (LICENSE-MIT, LICENSE-APACHE). This artifact\n",
        f"(`{args.package}`, built for `{args.target}`) has the {len(crates)} third-party Rust crates below\n",
        "compiled into it, and the Rust standard library (`MIT OR Apache-2.0`,\n",
        "https://github.com/rust-lang/rust). Their license texts are reproduced from each crate's own\n",
        "files; where a file is the unmodified Apache License 2.0, see LICENSE-APACHE.\n\n",
    ]
    out += [f"- {p['name']} {p['version']}: `{p.get('license')}`\n" for p in crates]
    missing = []
    for p in crates:
        directory = Path(p["manifest_path"]).parent
        files = sorted(f for f in directory.iterdir() if f.is_file() and LICENSE_FILE.match(f.name))
        out.append(f"\n## {p['name']} {p['version']}\n\n`{p.get('license')}` · {p.get('repository') or ''}\n")
        if p.get("authors"):
            out.append(f"\nAuthors: {', '.join(p['authors'])}\n")
        for f in files:
            text = f.read_text(encoding="utf-8", errors="replace").rstrip()
            if is_apache_text(text):
                out.append(f"\n{f.name}: the Apache License 2.0 (LICENSE-APACHE).\n")
            else:
                out.append(f"\n### {f.name}\n\n```text\n{text}\n```\n")
        if not files:
            if "Apache-2.0" not in (p.get("license") or ""):
                missing.append(f"{p['name']} {p['version']} ({p.get('license')})")
            out.append("\nThe crate ships no license file; it is used under the Apache License 2.0 (LICENSE-APACHE).\n")
    if missing:
        sys.exit("no license text to reproduce for: " + ", ".join(missing))
    Path(args.out).write_text("".join(out), encoding="utf-8")
    print(f"notices: {len(crates)} crates -> {args.out}")


if __name__ == "__main__":
    main()
