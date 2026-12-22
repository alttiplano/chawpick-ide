"""Stage one CI package in an offline, disposable signed release directory."""

import shutil
import sys
from pathlib import Path

from scripts.release import release_assets as release


def stage(folder, package, version):
    release.stable(version)
    product = release.brand("MACHINE_NAME")
    names = {f"{product}-{version}-linux-x86_64.{ext}" for ext in ("AppImage", "deb")}
    release.require(package.name in names, "Expected the exact versioned Linux package")
    release.bounded(package, release.MAX_PACKAGE)
    folder.mkdir()
    shutil.copyfile(package, folder / package.name)
    # Jobs build independently. The client must never fetch the other format.
    (folder / (names - {package.name}).pop()).write_bytes(b"unused format")
    sums, data = release.expected(folder, version)
    (folder / release.SUMS).write_bytes(sums)
    (folder / release.MANIFEST).write_bytes(data)
    public = release.sign_test(folder, version)
    release.verify(folder, version, public)
    release.require(len(public) == 44, "Expected Ed25519 public key")
    (folder / "public.der").write_bytes(public)


if __name__ == "__main__":
    stage(Path(sys.argv[1]), Path(sys.argv[2]), sys.argv[3])
