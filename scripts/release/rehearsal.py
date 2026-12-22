"""Collect native CI outputs and rehearse both manifests without publishing."""

import json
import os
import shutil
import subprocess
import sys
from pathlib import Path

from scripts.check_native import matches_header
from scripts.package_app import app_metadata
from scripts.release.release import require
from scripts.release.release_assets import (
    MANIFEST_V2, MAX_PACKAGE, SUMS, bounded, brand, metadata, package, rehearse_both, release_targets, stable,
)

# Each producer runs only after its native binary and installation checks pass.
# The two Linux ARM64 formats share a runner, but have distinct package identities.
PRODUCERS = {
    "deb": ("linux", "x86_64", ("deb",)),
    "appimage": ("linux", "x86_64", ("appimage",)),
    "linux_arm64_packages": ("linux", "aarch64", ("deb", "appimage")),
    "windows_x64_packages": ("windows", "x86_64", ("exe",)),
    "windows_arm64_packages": ("windows", "aarch64", ("exe",)),
    "macos_intel_packages": ("macos", "x86_64", ("dmg",)),
    "macos_silicon_packages": ("macos", "aarch64", ("dmg",)),
}
DIRECTORIES = {"deb": "deb", "appimage": "appimage", "exe": "windows", "dmg": "macos/rehearsal"}


def layout(version, profile):
    require(profile in ("linux-windows", "all"), "Unknown rehearsal profile")
    stable(version)
    product = brand("MACHINE_NAME")
    groups = {}
    for target in release_targets(profile):
        system, arch, fmt = target["os"], target["arch"], target["format"]
        job, = [key for key, (platform, cpu, formats) in PRODUCERS.items()
                if (platform, cpu) == (system, arch) and fmt in formats]
        name = f"{product}-{version}-{system}-{arch}.{target['extension']}"
        groups.setdefault(job, {})[name] = target
    return groups


def inspect(path, target):
    arch, fmt = target["arch"], target["format"]
    record = package(path, fmt, system=target["os"], arch=arch)
    if fmt == "deb":
        actual = subprocess.check_output(["dpkg-deb", "-f", path, "Architecture"], text=True).strip()
        require(actual == {"x86_64": "amd64", "aarch64": "arm64"}[arch], "Wrong Debian CPU")
    elif fmt == "appimage":
        with path.open("rb") as stream:
            header = stream.read(64)
        require(header[8:11] == b"AI\x02" and matches_header(header, f"{arch}-unknown-linux-gnu"),
                "Wrong AppImage runtime")
    # Inno Setup and DMG are containers. Their installed payloads were checked
    # on the native runners. Bind those checks to the exact transferred bytes.
    return record


def stage(target_dir, folder, version, profile, job, sha):
    system, arch, _ = PRODUCERS[job]
    require(os.environ["RUNNER_OS"].lower() == system and
            os.environ["RUNNER_ARCH"] == {"x86_64": "X64", "aarch64": "ARM64"}[arch],
            "Wrong native runner")
    folder.mkdir()
    records = []
    for name, target in layout(version, profile)[job].items():
        source = target_dir / DIRECTORIES[target["format"]] / name
        records.append(inspect(source, target))
        shutil.copyfile(source, folder / name)
    (folder / "verified.json").write_text(json.dumps({"commit": sha, "packages": records}))


def combine(inputs, output, version, profile, sha):
    groups = layout(version, profile)
    require({p.name for p in inputs.iterdir()} == {"rehearsal-" + job for job in groups},
            "Unexpected or missing native artifacts")
    output.mkdir()
    verified = []
    for job, files in groups.items():
        folder = inputs / ("rehearsal-" + job)
        require(folder.is_dir() and not folder.is_symlink(), "Invalid artifact directory")
        require({p.name for p in folder.iterdir()} == set(files) | {"verified.json"},
                f"Unexpected contents for {job}")
        records = []
        for name, target in files.items():
            bounded(folder / name, MAX_PACKAGE)
            shutil.copyfile(folder / name, output / name)
            records.append(inspect(output / name, target))
        require(json.loads(metadata(folder / "verified.json")) == {"commit": sha, "packages": records},
                f"Native verification mismatch for {job}")
        verified.extend(records)

    public = rehearse_both(output, version, profile)
    packages = json.loads(metadata(output / MANIFEST_V2))["packages"]
    require(sorted(verified, key=lambda p: p["filename"]) == sorted(packages, key=lambda p: p["filename"]),
            "Signed manifest differs from native packages")
    sums = "".join(f"{p['sha256']}  {p['filename']}\n" for p in packages)
    (output / SUMS).write_text(sums)
    subprocess.run(["sha256sum", "--check", "--strict", SUMS], cwd=output, check=True)
    (output / "public.der").write_bytes(public)
    return sums


if __name__ == "__main__":
    _, _, version, target_dir = app_metadata()
    profile, sha = os.environ["PROFILE"], os.environ["GITHUB_SHA"]
    if sys.argv[1:] == ["stage"]:
        stage(target_dir, Path("verified-packages"), version, profile, os.environ["GITHUB_JOB"], sha)
    elif sys.argv[1:] == ["combine"]:
        sums = combine(Path("native-inputs"), Path("combined"), version, profile, sha)
        with open(os.environ["GITHUB_STEP_SUMMARY"], "a") as summary:
            print(f"### Disposable rehearsal · {profile} · {sha}\n\n```\n{sums}```", file=summary)
    else:
        sys.exit("Expected stage or combine")
