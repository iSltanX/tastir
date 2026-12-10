"""A .tar.gz of one directory that says nothing about the machine that made it.

  python3 tools/package/archive.py <directory> <out.tar.gz>

Entries are sorted, owned by 0:0 without user or group names, dated 1970, with mode 755 for the
executable and the directory and 644 for the rest. (The system `tar` of macOS records the
builder's user name and extended attributes.) Standard library only.
"""
import gzip
import sys
import tarfile
from pathlib import Path


def main():
    if len(sys.argv) != 3:
        sys.exit("usage: archive.py <directory> <out.tar.gz>")
    directory, out = Path(sys.argv[1]), Path(sys.argv[2])

    def clean(info):
        info.uid = info.gid = 0
        info.uname = info.gname = ""
        info.mtime = 0
        executable = info.isdir() or Path(info.name).name in ("tastir", "tastir.exe")
        info.mode = 0o755 if executable else 0o644
        return info

    with open(out, "wb") as raw, gzip.GzipFile(filename="", mode="wb", fileobj=raw, mtime=0, compresslevel=9) as gz, \
            tarfile.open(fileobj=gz, mode="w", format=tarfile.PAX_FORMAT) as tar:
        tar.add(directory, arcname=directory.name, recursive=False, filter=clean)
        for f in sorted(directory.iterdir()):
            tar.add(f, arcname=f"{directory.name}/{f.name}", filter=clean)
    print(f"archive: {out}")


if __name__ == "__main__":
    main()
