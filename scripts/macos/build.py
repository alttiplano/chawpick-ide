import os
import plistlib
import re
import shutil
import subprocess
import sys
import time
from pathlib import Path
from tempfile import TemporaryDirectory

from scripts.check_native import check_host, matches_header
from scripts.package_app import ROOT, app_metadata

BUNDLE_ID = "com.chawpick.ide"
CPUS = {"x86_64": "x86_64", "aarch64": "arm64"}


def package_name(machine, version, arch):
    if arch not in CPUS or not re.fullmatch(r"[0-9]+\.[0-9]+\.[0-9]+", version):
        raise ValueError("Expected a native Mac architecture and a stable version")
    return f"{machine}-{version}-macos-{arch}.dmg"


def bundle_info(machine, name, version):
    return {
        "CFBundleIdentifier": BUNDLE_ID,
        "CFBundleName": name,
        "CFBundleDisplayName": name,
        "CFBundleExecutable": machine,
        "CFBundlePackageType": "APPL",
        "CFBundleInfoDictionaryVersion": "6.0",
        "CFBundleVersion": version,
        "CFBundleShortVersionString": version,
        "CFBundleIconFile": "app-icon.icns",
        "NSHighResolutionCapable": True,
        "NSPrincipalClass": "NSApplication",
    }


def stage_iconset(iconset, machine):
    iconset.mkdir()
    # Use existing SVG renders at their native resolution, up to 512 pixels.
    for size in (16, 32, 128, 256, 512):
        for scale in (1, 2):
            pixels = size * scale
            if pixels > 512:
                continue
            source = ROOT / f"assets/app-icon/hicolor/{pixels}x{pixels}/apps/{machine}.png"
            suffix = "@2x" if scale == 2 else ""
            shutil.copyfile(source, iconset / f"icon_{size}x{size}{suffix}.png")


def stage_app(app, info, binary):
    contents = app / "Contents"
    executable = contents / "MacOS" / info["CFBundleExecutable"]
    executable.parent.mkdir(parents=True)
    shutil.copyfile(binary, executable)
    executable.chmod(0o755)
    resources = contents / "Resources"
    resources.mkdir()
    for license_file in ("LICENSE", "LICENSE-GPL"):
        shutil.copyfile(ROOT / license_file, resources / license_file)
    shutil.copyfile(ROOT / "assets/icons/explorer-icons/LICENSE", resources / "LICENSE-Lynx-Theme-Pro")
    (contents / "Info.plist").write_bytes(plistlib.dumps(info))


def check_libraries(output):
    # This bundle has no embedded frameworks. Reject developer-machine dependencies.
    for line in output.splitlines()[1:]:
        library = line.strip().split(" (compatibility version", 1)[0]
        if not library.startswith(("/System/Library/", "/usr/lib/")):
            raise ValueError(f"Unexpected external library: {library}")


def check_app(app, info, arch):
    contents = app / "Contents"
    binary = contents / "MacOS" / info["CFBundleExecutable"]
    with binary.open("rb") as stream:
        if not matches_header(stream.read(64), f"{arch}-apple-darwin"):
            sys.exit(f"Unexpected Mach-O architecture in {binary}")
    subprocess.run(["lipo", binary, "-verify_arch", CPUS[arch]], check=True)
    libraries = subprocess.check_output(["otool", "-L", binary], text=True)
    print(libraries)
    check_libraries(libraries)
    if plistlib.loads((contents / "Info.plist").read_bytes()) != info:
        sys.exit("Unexpected bundle metadata")
    icon = contents / "Resources" / info["CFBundleIconFile"]
    if icon.read_bytes()[:4] != b"icns":
        sys.exit("Missing ICNS icon")
    subprocess.run(["codesign", "--verify", "--strict", "--verbose=2", app], check=True)
    expected = f"{info['CFBundleName']} {info['CFBundleShortVersionString']} (dmg)"
    actual = subprocess.check_output([binary, "--version"], cwd=app.parent, text=True, timeout=30).strip()
    if actual != expected:
        sys.exit(f"Expected {expected!r}, got {actual!r}")
    print(f"Verified {actual} for {arch} in {app}")


def create_image(volume, name, image):
    # Only retry a busy device. Keep partial images inside the disposable workspace.
    delays = (0, 2, 5)
    for attempt, delay in enumerate(delays, start=1):
        if delay:
            print(f"DMG resource busy. Retrying in {delay}s (attempt {attempt}/{len(delays)}).", flush=True)
            time.sleep(delay)
        destination = image if attempt == 1 else image.with_name(f"{attempt}-{image.name}")
        result = subprocess.run(
            ["hdiutil", "create", "-srcfolder", volume, "-volname", name,
             "-fs", "HFS+", "-format", "UDZO", destination],
            stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True, errors="replace",
        )
        print(result.stdout, end="", flush=True)
        if result.returncode == 0:
            return destination
        if attempt == len(delays) or "hdiutil: create failed - Resource busy" not in result.stdout.splitlines():
            result.check_returncode()


def check_image(image, work, info, arch):
    mount = work / "mounted"
    mount.mkdir()
    subprocess.run(["hdiutil", "verify", image], check=True)
    subprocess.run(["hdiutil", "attach", "-readonly", "-nobrowse", "-noautoopen",
                    "-mountpoint", mount, image], check=True)
    try:
        if os.readlink(mount / "Applications") != "/Applications":
            sys.exit("Invalid Applications link")
        name = info["CFBundleName"] + ".app"
        installed = work / "test install" / name
        installed.parent.mkdir()
        subprocess.run(["ditto", mount / name, installed], check=True)
    finally:
        subprocess.run(["hdiutil", "detach", mount], check=True)
    check_app(installed, info, arch)


def build(arch):
    if os.environ.get("CARGO_BUILD_TARGET"):
        sys.exit("Use native Cargo defaults without CARGO_BUILD_TARGET")
    check_host(f"{arch}-apple-darwin")
    machine, name, version, target = app_metadata()
    filename = package_name(machine, version, arch)
    info = bundle_info(machine, name, version)
    output = target / "macos/rehearsal"
    output.mkdir(parents=True, exist_ok=True)
    subprocess.run(["cargo", "build", "--release", "--locked", "-p", machine], cwd=ROOT,
                   env={**os.environ, "CHAWPICK_PACKAGE": "dmg"}, check=True)
    with TemporaryDirectory(dir=output) as temp:
        work = Path(temp)
        volume = work / "volume"
        app = volume / (name + ".app")
        stage_app(app, info, target / "release" / machine)
        iconset = work / "app-icon.iconset"
        stage_iconset(iconset, machine)
        icon = app / "Contents/Resources" / info["CFBundleIconFile"]
        subprocess.run(["iconutil", "-c", "icns", "-o", icon, iconset], check=True)
        subprocess.run(["plutil", "-lint", app / "Contents/Info.plist"], check=True)
        subprocess.run(["codesign", "--force", "--sign", "-", "--timestamp=none", app], check=True)
        check_app(app, info, arch)
        (volume / "Applications").symlink_to("/Applications")
        image = create_image(volume, name, work / filename)
        check_image(image, work, info, arch)
        image.replace(output / filename)
        print(f"Ad hoc rehearsal only: {output / filename}")


if __name__ == "__main__":
    if sys.platform != "darwin" or len(sys.argv) != 2 or sys.argv[1] not in CPUS:
        sys.exit("Usage on macOS: python3 -m scripts.macos.build <x86_64|aarch64>")
    build(sys.argv[1])
