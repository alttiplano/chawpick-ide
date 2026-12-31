"""Provide the compiler for libghostty-vt on native CI runners."""

import hashlib
import os
from pathlib import Path
import shutil
import subprocess
import tempfile
import urllib.request

VERSION = "0.17.1"
# https://ziglang.org/download/index.json
ARCHIVES = {
    ("Linux", "X64"): ("x86_64-linux", "3581863e3cbcfd0fce0efc682ce7e9e93da96668a977791d356a26d2a7e9b17a"),
    ("Linux", "ARM64"): ("aarch64-linux", "a1546d5646eb184437918d6635ca6b762a0e889eac09cef720ee7a1ed3fe7795"),
    ("Windows", "X64"): ("x86_64-windows", "b03f477a1943673e02aca0f570e8030dffd536ce1f45cbc4d3326ec31159562e"),
    ("Windows", "ARM64"): ("aarch64-windows", "4789895bdb1e312a2ea73b2a7c0a0cc8d2ab62ba6976e834a7c54cf443377c15"),
}


def prepare():
    system = os.environ["RUNNER_OS"]
    target, expected = ARCHIVES[system, os.environ["RUNNER_ARCH"]]
    folder = f"zig-{target}-{VERSION}"
    dest = Path(tempfile.mkdtemp(prefix="zig-", dir=os.environ["RUNNER_TEMP"]))
    archive = dest / (folder + (".zip" if system == "Windows" else ".tar.xz"))
    url = f"https://ziglang.org/download/{VERSION}/{archive.name}"
    with urllib.request.urlopen(url, timeout=120) as response, archive.open("wb") as stream:
        shutil.copyfileobj(response, stream)
    with archive.open("rb") as stream:
        if hashlib.file_digest(stream, "sha256").hexdigest() != expected:
            raise SystemExit("Unexpected Zig archive checksum")
    if system == "Windows":
        shutil.unpack_archive(archive, dest)
    else:
        shutil.unpack_archive(archive, dest, filter="data")
    binary = dest / folder / ("zig.exe" if system == "Windows" else "zig")
    if subprocess.check_output([binary, "version"], text=True).strip() != VERSION:
        raise SystemExit("Unexpected Zig version")
    with open(os.environ["GITHUB_PATH"], "a", encoding="utf-8") as paths:
        print(binary.parent, file=paths)


if __name__ == "__main__":
    prepare()
