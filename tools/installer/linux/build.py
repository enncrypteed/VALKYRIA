#!/usr/bin/env python3
"""Build a self-contained, per-user Linux installer from two native binaries."""
import argparse
import gzip
import hashlib
import io
import os
from pathlib import Path
import re
import tarfile
import tempfile
import tomllib

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[2]
BRIDGE = {
    "libxcb-xkb1": "libxcb-xkb.so.1",
    "libxkbcommon-x11-0": "libxkbcommon-x11.so.0",
}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--bin", type=Path, default=ROOT / "target/release")
    parser.add_argument("--out", type=Path, default=ROOT / "dist")
    parser.add_argument("--sysroot", type=Path, default=Path("/"),
                        help="Debian amd64 sysroot with X11 keyboard libraries and notices")
    args = parser.parse_args()
    version = tomllib.loads((ROOT / "crates/valkyria-launcher/Cargo.toml").read_text())["package"]["version"]
    args.out.mkdir(parents=True, exist_ok=True)
    name = "VALKYRIA-Setup-Linux-x86_64.run"
    destination = args.out / name
    notices = {
        "LICENSE": ROOT / "LICENSE",
        "LICENSE.ru.txt": ROOT / "LICENSE.ru.txt",
        "Radio-map.md": ROOT / "docs/Radio-map.md",
    }
    for crate, subdir in [("launcher", "ui/fonts"), ("ui", "assets")]:
        directory = ROOT / f"crates/valkyria-{crate}" / subdir
        for path in sorted(directory.glob("*.txt")):
            if "OFL" in path.name or "LICENSE" in path.name:
                notices[f"{crate}-{path.name}"] = path
    for package in BRIDGE:
        notice = args.sysroot / "usr/share/doc" / package / "copyright"
        notices[f"{package}.txt"] = notice
    for filename in notices:
        if not re.fullmatch(r"[a-zA-Z0-9._-]+", filename):
            raise ValueError(f"Unexpected notice filename: {filename}")

    with tempfile.TemporaryDirectory(dir=args.out) as temp:
        payload = Path(temp) / "bundle.tar.gz"
        with payload.open("wb") as target, gzip.GzipFile(filename="", fileobj=target, mode="wb", mtime=0, compresslevel=6) as stream, tarfile.open(fileobj=stream, mode="w|") as archive:
            def add(name, src, mode=0o644, elf=False):
                item = tarfile.TarInfo(name)
                item.mode = mode
                with (io.BytesIO(src) if isinstance(src, bytes) else src.open("rb")) as source:
                    if elf:
                        header = source.read(20)
                        if header[:6] != b"\x7fELF\x02\x01" or header[18:20] != b"\x3e\x00":
                            raise ValueError(f"{src} is not an x86_64 Linux binary")
                    item.size = source.seek(0, os.SEEK_END)
                    source.seek(0)
                    archive.addfile(item, source)
            for program in ("valkyria-muninn", "valkyria-launcher"):
                add(program, args.bin / program, 0o755, elf=True)
            add(".valkyria-v1", f"{version}\n".encode())
            add("icon.png", ROOT / "crates/valkyria-launcher/ui/app.png")
            add("valkyria", (HERE / "launch.sh").read_text(encoding="utf-8").encode(), 0o755)
            for soname in BRIDGE.values():
                add("lib/" + soname, args.sysroot / "usr/lib/x86_64-linux-gnu" / soname, elf=True)
            for filename, path in notices.items():
                add("licenses/" + filename, path)

        stub = (HERE / "setup.sh.in").read_text(encoding="utf-8")
        stub = stub.replace("@@VERSION@@", version).replace("@@NOTICE_FILES@@", " ".join(
            f'"$dir/licenses/{filename}"' for filename in notices))
        with payload.open("rb") as src:
            stub = stub.replace("@@HASH@@", hashlib.file_digest(src, "sha256").hexdigest())
        if not stub.endswith("\n"):
            raise ValueError("Installer stub must end in LF")
        stub = stub.replace("@@START@@", str(stub.count("\n") + 1))
        finished = Path(temp) / name
        with finished.open("wb") as dst, payload.open("rb") as src:
            dst.write(stub.encode())
            while block := src.read(1048576):
                dst.write(block)
        finished.chmod(0o755)
        finished.replace(destination)
    with destination.open("rb") as src:
        sha = hashlib.file_digest(src, "sha256").hexdigest()
    destination.with_suffix(".run.sha256").write_text(f"{sha}  {name}\n", encoding="ascii", newline="\n")
    print(f"{sha}  {destination}")


if __name__ == "__main__":
    main()
