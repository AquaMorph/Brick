#!/usr/bin/env python3
"""Packs the firmware a release holds into one zip (B45).

    package.py OUT    write OUT/Brick-<version>-firmware.zip

The MOCO firmware must be built first, with `pio run` in brick-moco. The
pad's is not built here: it is the build that was tried on a pad, downloaded
from the release named in keychron-v0-ultra/tested.sha256 and checked against
the SHA-256 there. While that names none, the zip holds no pad firmware. It
needs Python 3.10 or later and nothing else.
"""

import configparser
import hashlib
import re
import sys
import urllib.request
import zipfile
from pathlib import Path

HERE = Path(__file__).resolve().parent
MOCO = HERE / "brick-moco"
PAD = HERE / "controllers/keychron-v0-ultra"
RELEASES = "https://github.com/AquaMorph/Brick/releases/download"
NOT_BOARDS = {"native", "test"}
PAD_FILES = {"brick-pad.bin", "licenses.txt"}

README = """\
Firmware for Brick {version}
https://github.com/AquaMorph/Brick

moco/
  Brick MOCO, for motion control rigs, a file for each board. Upload an
  Arduino's with avrdude, and a Teensy's with PJRC's Teensy Loader.
  https://github.com/AquaMorph/Brick/tree/main/firmware/brick-moco
{pad}
licenses/
  The licenses of Brick and of the code the firmware is built with.
"""
README_PAD = """
keychron-v0-ultra/
  For the Keychron V0 Ultra 8K number pad only. Flash it from Brick's website:
  https://brick.aquamorph.com/docs/controllers/keychron-v0-ultra/#flash-the-pad
"""


def version():
    text = (HERE.parent / "Cargo.toml").read_text(encoding="utf-8")
    if not (found := re.search(r'^version = "(.*)"$', text, re.MULTILINE)):
        sys.exit("Cargo.toml has no version")
    return found[1]


def boards():
    """The boards PlatformIO builds the firmware for unless told otherwise."""
    config = configparser.ConfigParser(interpolation=None)
    config.read(MOCO / "platformio.ini", encoding="utf-8")
    names = config["platformio"]["default_envs"].split(",")
    return [name for name in map(str.strip, names) if name not in NOT_BOARDS]


def tested(text):
    """The files a tested.sha256 names, as sha256sum writes them: the SHA-256,
    then the release's tag and the file's name."""
    found = {}
    for line in text.splitlines():
        if not line.strip() or line.startswith("#"):
            continue
        match = re.fullmatch(r"([0-9a-f]{64})  (pad-firmware-\d+)/([\w.-]+)", line)
        if not match:
            sys.exit(f"tested.sha256 has a line that names no file: {line}")
        found[match[3]] = (match[1], f"{RELEASES}/{match[2]}/{match[3]}")
    if found and found.keys() != PAD_FILES:
        sys.exit(f"tested.sha256 must name {' and '.join(sorted(PAD_FILES))}")
    return found


def download(sha256, url):
    with urllib.request.urlopen(url, timeout=60) as reply:
        data = reply.read()
    if hashlib.sha256(data).hexdigest() != sha256:
        sys.exit(f"{url} is not the file tested.sha256 names")
    return data


def main(out):
    files = {}
    for board in boards():
        image = MOCO / f".pio/build/{board}/firmware.hex"
        if not image.exists():
            sys.exit(f"{image} is missing: build it with `pio run`")
        files[f"moco/brick-moco-{board}.hex"] = image.read_bytes()
    files["licenses/Brick.txt"] = (HERE.parent / "LICENSE").read_bytes()
    for path in sorted((HERE / "licenses").iterdir()):
        files[f"licenses/{path.name}"] = path.read_bytes()

    pad = tested((PAD / "tested.sha256").read_text(encoding="utf-8"))
    if pad:
        files["keychron-v0-ultra/brick-pad.bin"] = download(*pad["brick-pad.bin"])
        files["licenses/keychron-v0-ultra.txt"] = download(*pad["licenses.txt"])
    else:
        print("No pad firmware: tested.sha256 names none")
    readme = README.format(version=version(), pad=README_PAD if pad else "")
    files["README.txt"] = readme.encode()

    out.mkdir(parents=True, exist_ok=True)
    path = out / f"Brick-{version()}-firmware.zip"
    with zipfile.ZipFile(path, "w", zipfile.ZIP_DEFLATED) as archive:
        for name, data in sorted(files.items()):
            # With no time of its own, so the same files make the same zip.
            entry = zipfile.ZipInfo(name)
            entry.compress_type = zipfile.ZIP_DEFLATED
            entry.external_attr = 0o644 << 16
            archive.writestr(entry, data)
            print(f"{len(data):>8}  {name}")
    print(f"{path}: {path.stat().st_size} bytes")


if __name__ == "__main__":
    if len(sys.argv) != 2 or sys.argv[1].startswith("-"):
        sys.exit(__doc__)
    main(Path(sys.argv[1]))
