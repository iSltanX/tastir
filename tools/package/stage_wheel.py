"""The sources the wheel is built from: a copy under one workspace root.

  python3 tools/package/stage_wheel.py <out-dir>

In the repository `crates/tastir-py` is a workspace of its own, so the crates it depends on lie
outside its workspace root. Cargo then hashes their *absolute* path into every symbol name, and the
same commit built in another directory gives another extension, which no `--remap-path-prefix`
changes. In the staged copy the workspace root is above all four crates, so the paths Cargo hashes
are relative and the wheel is the same bytes wherever it is built.

The staged root manifest is the repository's, with these members, `tastir-py`'s release profile, and
`tastir-py`'s lock file. The members' dev-dependencies are removed (they would not be in that lock;
nothing here runs tests). `cargo --locked` fails if the lock no longer fits. Standard library only.
"""
import re
import shutil
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
CRATES = ("tastir-py", "tastir-core", "tastir-conformance", "tastir-surface")


def table(text, header):
    """The table `[header]` with its lines, up to the next table; empty when there is none."""
    match = re.search(rf"^\[{re.escape(header)}\]\n.*?(?=^\[|\Z)", text, re.M | re.S)
    return match.group(0) if match else ""


def main():
    if len(sys.argv) != 2:
        sys.exit("usage: stage_wheel.py <out-dir>")
    out = Path(sys.argv[1])
    for crate in CRATES:
        shutil.copytree(ROOT / "crates" / crate, out / "crates" / crate,
                        ignore=shutil.ignore_patterns("target", "*.so", "__pycache__"))
    shutil.copy(ROOT / "rust-toolchain.toml", out)
    shutil.copy(ROOT / "crates/tastir-py/Cargo.lock", out / "Cargo.lock")

    root = (ROOT / "Cargo.toml").read_text(encoding="utf-8")
    binding_path = out / "crates/tastir-py/Cargo.toml"
    binding = binding_path.read_text(encoding="utf-8")
    profile = table(binding, "profile.release")
    own_workspace = "\n[workspace]\n"
    if not profile or own_workspace not in binding:
        sys.exit("crates/tastir-py/Cargo.toml: expected its own [workspace] and [profile.release]")
    binding_path.write_text(binding.replace(own_workspace, "\n").replace(profile, ""), encoding="utf-8")

    members = ", ".join(f'"crates/{c}"' for c in CRATES)
    tables = [table(root, h) for h in ("workspace.package", "workspace.dependencies",
                                       "workspace.lints.rust", "workspace.lints.clippy")]
    if not all(tables):
        sys.exit("Cargo.toml: a [workspace.*] table the wheel's crates inherit is missing")
    (out / "Cargo.toml").write_text(
        f'[workspace]\nresolver = "3"\nmembers = [{members}]\n\n' + "".join(tables) + "\n" + profile,
        encoding="utf-8")

    for crate in CRATES:
        manifest = out / "crates" / crate / "Cargo.toml"
        text = manifest.read_text(encoding="utf-8")
        dev = table(text, "dev-dependencies")
        if dev:
            manifest.write_text(text.replace(dev, ""), encoding="utf-8")
    print(f"wheel sources: {len(CRATES)} crates under one workspace root, in {out}")


if __name__ == "__main__":
    main()
