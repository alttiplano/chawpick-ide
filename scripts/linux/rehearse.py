"""Stage one CI package in an offline, disposable signed release directory."""

import platform
import shutil
import sys
from pathlib import Path

from scripts.release import release_assets as release


def stage(folder, package, version):
    release.stable(version)
    product = release.brand("MACHINE_NAME")
    arch = platform.machine()
    profile = {"x86_64": "linux-x64", "aarch64": "linux-windows"}[arch]
    names = {f"{product}-{version}-linux-{arch}.{ext}" for ext in ("AppImage", "deb")}
    release.require(package.name in names, "Expected the exact versioned Linux package")
    release.bounded(package, release.MAX_PACKAGE)
    folder.mkdir()
    shutil.copyfile(package, folder / package.name)
    # Jobs build independently. The client must never fetch the other format.
    for target in release.release_targets(profile):
        name = f"{product}-{version}-{target['os']}-{target['arch']}.{target['extension']}"
        if name != package.name:
            (folder / name).write_bytes(b"unused format")
    public = release.rehearse_both(folder, version, profile)
    release.require(len(public) == 44, "Expected Ed25519 public key")
    (folder / "public.der").write_bytes(public)


if __name__ == "__main__":
    stage(Path(sys.argv[1]), Path(sys.argv[2]), sys.argv[3])
