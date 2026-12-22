"""Assemble release metadata, verify packages and rehearse with a disposable key."""

import argparse
import base64
import hashlib
import json
import os
import re
import subprocess
import sys
import tempfile
from pathlib import Path

from scripts.release.release import release_notes, require, validate_version

SUMS = "SHA256SUMS.txt"
MANIFEST = "update.json"
SIGNATURE = "update.json.sig"
MANIFEST_V2 = "update-v2.json"
SIGNATURE_V2 = "update-v2.json.sig"
MAX_PACKAGE = 512 * 1024 * 1024
MAX_METADATA = 64 * 1024


def stable(version):
    require(re.fullmatch(r"(?:0|[1-9][0-9]*)(?:\.(?:0|[1-9][0-9]*)){2}", version),
            "Expected a stable version")
    return tuple(map(int, version.split(".")))


def brand(name):
    source = Path("crates/brand/src/lib.rs").read_text()
    matches = re.findall(rf'^pub const {name}: &str = "([^"]+)";', source, re.M)
    require(len(matches) == 1, f"Missing brand value: {name}")
    return matches[0]


def bounded(path, limit):
    require(path.is_file() and not path.is_symlink(), f"Missing or invalid {path.name}")
    size = path.stat().st_size
    require(0 < size <= limit, f"Invalid size for {path.name}")
    return size


def metadata(path, limit=MAX_METADATA):
    size = bounded(path, limit)
    with path.open("rb") as source:
        data = source.read(limit + 1)
    require(len(data) == size, f"Changed while reading {path.name}")
    return data


def package(path, fmt, *, system="linux", arch="x86_64"):
    size = bounded(path, MAX_PACKAGE)
    digest = hashlib.sha256()
    with path.open("rb") as source:
        remaining = size
        while remaining:
            chunk = source.read(min(remaining, 1024 * 1024))
            require(chunk, f"Truncated {path.name}")
            digest.update(chunk)
            remaining -= len(chunk)
        require(not source.read(1), f"Unexpected data in {path.name}")
    return dict(os=system, arch=arch, format=fmt, filename=path.name,
                size=size, sha256=digest.hexdigest())


def expected(folder, version):
    stable(version)
    product = brand("MACHINE_NAME")
    packages = []
    for fmt, extension in (("appimage", "AppImage"), ("deb", "deb")):
        path = folder / f"{product}-{version}-linux-x86_64.{extension}"
        packages.append(package(path, fmt))
    sums = "".join(f"{p['sha256']}  {p['filename']}\n" for p in packages)
    manifest = dict(schema=1, product=product, channel="stable", version=version,
                    tag=f"v{version}", packages=packages)
    return sums.encode(), (json.dumps(manifest, indent=2) + "\n").encode()


def release_targets(profile):
    """Select an explicit release set independently of the files on disk."""
    counts = {"linux-x64": 2, "linux-windows-x64": 3, "linux-windows": 6, "all": 8}
    require(profile in counts, "Unknown release profile")
    targets = json.loads(Path("packaging/targets.json").read_text())
    identities = {(t["os"], t["arch"], t["format"]) for t in targets}
    require(len(identities) == len(targets), "Duplicate package target")
    if profile == "linux-x64":
        targets = [t for t in targets if (t["os"], t["arch"]) == ("linux", "x86_64")]
    elif profile == "linux-windows-x64":
        targets = [t for t in targets if t["os"] in ("linux", "windows") and t["arch"] == "x86_64"]
    elif profile == "linux-windows":
        targets = [t for t in targets if t["os"] in ("linux", "windows")]
    require(len(targets) == counts[profile], "Incomplete release profile")
    return targets


def expected_v2(folder, version, profile, *, sidecars=()):
    require(max(stable(version)) < 2**64, "Version component exceeds u64")
    product = brand("MACHINE_NAME")
    selected = {}
    for target in release_targets(profile):
        name = f"{product}-{version}-{target['os']}-{target['arch']}.{target['extension']}"
        require(name not in selected, "Duplicate package filename")
        selected[name] = target
    actual = {path.name for path in folder.iterdir()} - set(sidecars)
    require(not selected.keys() - actual, "Missing release files")
    require(not actual - selected.keys(), "Unexpected release files")
    packages = [package(folder / name, t["format"], system=t["os"], arch=t["arch"])
                for name, t in selected.items()]
    manifest = dict(schema=2, product=product, channel="stable", version=version,
                    tag=f"v{version}", packages=packages)
    data = (json.dumps(manifest, indent=2) + "\n").encode()
    require(len(data) <= MAX_METADATA, "Oversized manifest")
    return data


def release_body(manifest):
    """Use the verified package list for both the rehearsal preview and the public page."""
    base = f"https://github.com/{brand('GITHUB_REPO')}/releases/download/{manifest['tag']}"
    notes = release_notes(Path.cwd(), manifest["version"]).strip()
    lines = ["## What's new", "", notes, "", "## Downloads", "",
             "| Platform | Architecture | Download |", "| --- | --- | --- |"]
    for package in sorted(manifest["packages"], key=lambda item: item["format"] != "deb"):
        platform = {"linux": "Linux", "windows": "Windows", "macos": "macOS"}[package["os"]]
        arch = {"x86_64": "x64", "aarch64": "ARM64"}[package["arch"]]
        filename = package["filename"]
        label = Path(filename).suffix
        lines.append(f"| {platform} | {arch} | [{label}]({base}/{filename}) |")
    lines.extend(["", "## Verification", "",
                  f"- [SHA-256 checksums]({base}/{SUMS})",
                  f"- [Update manifest]({base}/{MANIFEST})",
                  f"- [Ed25519 signature]({base}/{SIGNATURE})"])
    if manifest["schema"] == 2:
        lines.extend([f"- [Update manifest v2]({base}/{MANIFEST_V2})",
                      f"- [Ed25519 signature v2]({base}/{SIGNATURE_V2})"])
    return "\n".join(lines) + "\n"


def check_files(folder, version):
    # Regenerate from the two expected files, never from paths supplied by the manifest.
    sums, data = expected(folder, version)
    require(metadata(folder / SUMS) == sums, "Package checksum mismatch")
    require(metadata(folder / MANIFEST) == data, "Manifest does not match release assets")
    return data


def openssl(*args):
    return subprocess.run(["openssl", *args], check=True, stdout=subprocess.PIPE).stdout


def sign_test(folder, version):
    return _sign_test((check_files(folder, version), folder / SIGNATURE))


def rehearse_both(folder, version, profile):
    """Sign both views of the same local assets with one disposable key."""
    data = expected_v2(folder, version, profile)
    _, legacy = expected(folder, version)
    packages = json.loads(data)["packages"]
    linux = [p for p in packages if (p["os"], p["arch"]) == ("linux", "x86_64")]
    original = json.loads(legacy)["packages"]
    require(sorted(linux, key=lambda p: p["format"]) == sorted(original, key=lambda p: p["format"]),
            "Linux x64 packages differ between manifests")
    (folder / MANIFEST).write_bytes(legacy)
    (folder / MANIFEST_V2).write_bytes(data)
    return _sign_test((legacy, folder / SIGNATURE), (data, folder / SIGNATURE_V2))


def _sign_test(*pairs):
    with tempfile.TemporaryDirectory() as directory:
        key = Path(directory) / "temporary.pem"
        openssl("genpkey", "-algorithm", "ED25519", "-out", key)
        public = openssl("pkey", "-in", key, "-pubout", "-outform", "DER")
        message = Path(directory) / MANIFEST
        for data, output in pairs:
            message.write_bytes(data)
            signature = openssl("pkeyutl", "-sign", "-rawin", "-inkey", key, "-in", message)
            output.write_bytes(signature)
    return public


def verify(folder, version, public, installed=None):
    if installed is not None:
        require(stable(version) > stable(installed), "Update must be newer")
    data = metadata(folder / MANIFEST)
    verify_signature(data, folder / SIGNATURE, public)
    require(check_files(folder, version) == data, "Manifest changed during verification")


def verify_signature(data, path, public):
    signature = metadata(path, 64)
    require(len(signature) == 64, "Invalid signature length")
    with tempfile.TemporaryDirectory() as directory:
        root = Path(directory)
        (root / "public.der").write_bytes(public)
        (root / MANIFEST).write_bytes(data)
        (root / SIGNATURE).write_bytes(signature)
        openssl("pkeyutl", "-verify", "-rawin", "-pubin", "-keyform", "DER",
                "-inkey", root / "public.der", "-in", root / MANIFEST, "-sigfile", root / SIGNATURE)


PAIRS = ((MANIFEST, SIGNATURE), (MANIFEST_V2, SIGNATURE_V2))


def release_metadata(folder, version, profile, sidecars):
    # Derive both views from the same exact package bytes.
    data = expected_v2(folder, version, profile, sidecars=sidecars)
    legacy = json.loads(data)
    packages = sorted(legacy["packages"], key=lambda p: p["format"])
    sums = "".join(f"{p['sha256']}  {p['filename']}\n" for p in packages)
    legacy["schema"] = 1
    legacy["packages"] = [p for p in packages if (p["os"], p["arch"]) == ("linux", "x86_64")]
    require([p["format"] for p in legacy["packages"]] == ["appimage", "deb"], "Missing legacy packages")
    return {SUMS: sums.encode(), MANIFEST: (json.dumps(legacy, indent=2) + "\n").encode(), MANIFEST_V2: data}


def checked_manifests(folder, version, public=None, *, profile="linux-x64"):
    sidecars = {SUMS, MANIFEST, MANIFEST_V2}
    if public is not None:
        sidecars.update([SIGNATURE, SIGNATURE_V2])
    files = release_metadata(folder, version, profile, sidecars)
    for name, data in files.items():
        require(metadata(folder / name) == data, f"Package or metadata mismatch: {name}")
    if public is not None:
        for name, signature in PAIRS:
            verify_signature(files[name], folder / signature, public)
    return files


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("stage", choices=["checksums", "manifest", "sign", "draft"])
    parser.add_argument("folder", type=Path)
    parser.add_argument("version")
    args = parser.parse_args()
    folder, version = args.folder, args.version
    validate_version(Path.cwd(), f"v{version}")
    if args.stage == "checksums":
        files = release_metadata(folder, version, "linux-x64", ())
        (folder / SUMS).write_bytes(files[SUMS])
    elif args.stage == "manifest":
        files = release_metadata(folder, version, "linux-x64", [SUMS])
        require(metadata(folder / SUMS) == files[SUMS], "Package changed after checksums")
        for name, _ in PAIRS:
            (folder / name).write_bytes(files[name])
    elif args.stage == "sign":
        files = checked_manifests(folder, version)
        public = _sign_test(*[(files[name], folder / sig) for name, sig in PAIRS])
        print(base64.b64encode(public).decode("ascii"))
    else:
        public = base64.b64decode(os.environ["REHEARSAL_PUBLIC_KEY"], validate=True)
        manifest = json.loads(checked_manifests(folder, version, public)[MANIFEST_V2])
        repo = brand("GITHUB_REPO")
        review = folder.parent / "REVIEW.md"
        review.write_text(f"# Test draft v{version} — do not publish\n\n"
                          "Links below refer to the future public release.\n\n" + release_body(manifest))
        (folder.parent / "test-public.der").write_bytes(public)
        print(f"Verified test draft v{version} for {repo}")


if __name__ == "__main__":
    try:
        main()
    except (ValueError, OSError, subprocess.CalledProcessError) as error:
        sys.exit(f"Release rehearsal failed: {error}")
