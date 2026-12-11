"""The sources the crates of crates.io are packaged from: a copy of the workspace with licenses.

  python3 tools/package/stage_crates.py <out-dir>          what `cargo publish` runs in
  python3 tools/package/stage_crates.py <out-dir> --open   the same, with publishing opened, for a
                                                           rehearsal (`cargo publish --dry-run`)
  python3 tools/package/stage_crates.py --list             the published crates, dependencies first

A crate carries only files of its own directory, so LICENSE-MIT and LICENSE-APACHE are copied into
each published crate here, and the repository holds one copy of each (as for the wheel and the
npm packages). The copy keeps every member of the workspace, so `Cargo.lock` fits it unchanged.

`--open` rewrites `publish = false` of `[workspace.package]` in the copy only. In the repository it
stays closed until the launch (ADR-0022). Standard library only.
"""
import shutil
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
# In the order cargo must publish them: each depends only on the ones before it.
PUBLISHED = ("tastir-core", "tastir-conformance", "tastir-surface", "tastir-cli")
# Members of the workspace that are never published, copied so that the lock file fits.
OTHERS = ("tastir-wasm",)
LICENSES = ("LICENSE-MIT", "LICENSE-APACHE")
CLOSED = "\npublish = false\n"


def main():
    args = sys.argv[1:]
    if args == ["--list"]:
        print(*PUBLISHED)
        return
    opened = "--open" in args
    args = [a for a in args if a != "--open"]
    if len(args) != 1 or args[0].startswith("-"):
        sys.exit("usage: stage_crates.py <out-dir> [--open] | --list")
    out = Path(args[0])
    if out.exists() and any(out.iterdir()):
        sys.exit(f"{out} is not empty")
    for crate in PUBLISHED + OTHERS:
        shutil.copytree(ROOT / "crates" / crate, out / "crates" / crate,
                        ignore=shutil.ignore_patterns("target", "__pycache__"))
    for name in ("Cargo.toml", "Cargo.lock", "rust-toolchain.toml"):
        shutil.copy(ROOT / name, out)
    # The command line's `readme` (crates/tastir-cli/Cargo.toml) lies outside its directory.
    (out / "packages/cli").mkdir(parents=True)
    shutil.copy(ROOT / "packages/cli/README.md", out / "packages/cli")
    for crate in PUBLISHED:
        for name in LICENSES:
            shutil.copy(ROOT / name, out / "crates" / crate / name)

    if opened:
        manifest = out / "Cargo.toml"
        text = manifest.read_text(encoding="utf-8")
        # Already open (the launch commit) is not an error.
        if text.count(CLOSED) == 1:
            manifest.write_text(text.replace(CLOSED, "\npublish = true\n"), encoding="utf-8")
        elif "\npublish = true\n" not in text:
            sys.exit("Cargo.toml: neither `publish = false` nor `publish = true` in [workspace.package]")
    print(f"crate sources: {len(PUBLISHED)} crates with their licenses, in {out}"
          + (" (publishing opened in this copy only)" if opened else ""))


if __name__ == "__main__":
    main()
