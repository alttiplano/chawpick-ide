"""Build the next patch in a disposable checkout for the native installer tests."""

import os
from pathlib import Path
import shutil
import subprocess
import sys
from tempfile import TemporaryDirectory

from scripts.package_app import ROOT, app_metadata
from scripts.release.release import require
from scripts.release.release_assets import stable


def prepare(root, work, version):
    major, minor, patch = stable(version)
    next_version = f"{major}.{minor}.{patch + 1}"
    for name in ("apps", "crates", "assets", "packaging", "scripts"):
        shutil.copytree(root / name, work / name)
    for name in ("Cargo.lock", "LICENSE", "LICENSE-GPL"):
        shutil.copyfile(root / name, work / name)
    manifest = (root / "Cargo.toml").read_text(encoding="utf-8")
    original = f'version = "{version}"'
    require(manifest.splitlines().count(original) == 1, "Ambiguous workspace version")
    (work / "Cargo.toml").write_text(manifest.replace(original, f'version = "{next_version}"', 1),
                                    encoding="utf-8")
    return next_version


def main():
    require(os.environ.get("GITHUB_ACTIONS") == "true" and os.environ.get("UPGRADE_RUNNER") == "github-hosted",
            "Only run on a disposable hosted runner")
    system, ext, folder = {"win32": ("windows", "exe", "windows"),
                           "darwin": ("macos", "dmg", "macos/rehearsal")}[sys.platform]
    machine, _, version, target = app_metadata()
    arch = os.environ["ARCH"]
    require(arch in ("aarch64", "x86_64"), "Unexpected CPU")
    env = dict(os.environ, CARGO_TARGET_DIR=str(target))
    env.pop("GITHUB_OUTPUT", None)
    with TemporaryDirectory() as tmp:
        work = Path(tmp)
        replacement = prepare(ROOT, work, version)
        subprocess.run(["cargo", "update", "--offline", "-p", machine], cwd=work, env=env, check=True)
        subprocess.run([sys.executable, "-B", "-m", f"scripts.{system}.build", arch], cwd=work, env=env, check=True)
        for label, value in (("ORIGINAL", version), ("REPLACEMENT", replacement)):
            package = target / folder / f"{machine}-{value}-{system}-{arch}.{ext}"
            require(package.is_file() and not package.is_symlink(), f"Missing {label} installer")
            env[f"TEST_{label}"] = str(package)
        env["TEST_REPLACEMENT_VERSION"] = replacement
        subprocess.run(["cargo", "test", "--locked", "-p", "app-update", "native::tests::packaged_upgrade",
                        "--", "--ignored", "--exact"], cwd=ROOT, env=env, check=True)


if __name__ == "__main__":
    main()
