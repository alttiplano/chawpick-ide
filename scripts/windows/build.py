import json
import mmap
import os
import re
import shutil
import struct
import subprocess
import sys
from pathlib import Path
from string import Template
from tempfile import TemporaryDirectory

from scripts.check_native import check_host, matches_header
from scripts.package_app import ROOT, app_metadata, brand

WINDOWS = ROOT / "packaging/windows"
ARCHES = {"x86_64": "x64os", "aarch64": "arm64"}


def installer_name(machine, version, arch):
    if arch not in ARCHES or not re.fullmatch(r"[0-9]+\.[0-9]+\.[0-9]+", version):
        raise ValueError("Expected a supported Windows CPU and a stable version")
    if any(int(part) > 65535 for part in version.split(".")):
        raise ValueError("Windows version fields must fit in 16 bits")
    return f"{machine}-{version}-windows-{arch}"


def resources(work, machine, name, version):
    # ICO can store PNG frames directly. Reuse the approved renders from the master SVG.
    sizes = (16, 32, 48, 64, 128, 256)
    table = bytearray(struct.pack("<HHH", 0, 1, len(sizes)))
    data = bytearray()
    for size in sizes:
        path = ROOT / f"assets/app-icon/hicolor/{size}x{size}/apps/{machine}.png"
        png = path.read_bytes()
        if png[:8] != b"\x89PNG\r\n\x1a\n" or struct.unpack_from(">II", png, 16) != (size, size):
            raise ValueError(f"Invalid icon frame: {path}")
        side = size % 256
        offset = 6 + 16 * len(sizes) + len(data)
        table.extend(struct.pack("<BBBBHHII", side, side, 0, 0, 1, 32, len(png), offset))
        data.extend(png)
    (work / "app.ico").write_bytes(table + data)
    template = Template((WINDOWS / "app.rc.in").read_text(encoding="ascii"))
    rc = template.substitute(machine=machine, name=name, version=version, numbers=version.replace(".", ",") + ",0")
    (work / "app.rc").write_text(rc, encoding="ascii")


def resource_compiler(arch):
    import winreg

    with winreg.OpenKey(winreg.HKEY_LOCAL_MACHINE, r"SOFTWARE\Microsoft\Windows Kits\Installed Roots") as key:
        root = Path(winreg.QueryValueEx(key, "KitsRoot10")[0])
    host = "arm64" if arch == "aarch64" else "x64"
    for cpu in (host, "x86"):
        tools = list((root / "bin").glob(f"10.0.*/{cpu}/rc.exe"))
        if tools:
            return max(tools, key=lambda path: tuple(map(int, path.parents[1].name.split("."))))
    sys.exit("Windows SDK rc.exe not found")


def verify_resources(binary, target, machine):
    with binary.open("rb") as stream:
        header = stream.read(4096)
    if not matches_header(header, target):
        sys.exit(f"Expected a native PE32+ executable for {target}")
    pe = struct.unpack_from("<I", header, 60)[0]
    if struct.unpack_from("<H", header, pe + 24 + 68)[0] != 2:
        sys.exit("Expected the Windows GUI subsystem")
    icon = ROOT / f"assets/app-icon/hicolor/256x256/apps/{machine}.png"
    # The window also embeds a PNG in ordinary program data. Explorer needs the resource section.
    sections = struct.unpack_from("<H", header, pe + 6)[0]
    table = pe + 24 + struct.unpack_from("<H", header, pe + 20)[0]
    with binary.open("rb") as stream, mmap.mmap(stream.fileno(), 0, access=mmap.ACCESS_READ) as image:
        for index in range(sections):
            section, size, offset = struct.unpack_from("<8s8xII", image, table + 40 * index)
            if section.rstrip(b"\0") == b".rsrc" and image.find(icon.read_bytes(), offset, offset + size) >= 0:
                return
    sys.exit("Missing embedded 256px application icon")


def verify_app(binary, target, machine, expected):
    verify_resources(binary, target, machine)
    actual = subprocess.check_output([binary, "--version"], text=True, timeout=30).strip()
    if actual != expected:
        sys.exit(f"Expected {expected!r}, got {actual!r}")
    print(f"Verified {target}: {actual}")


def sign(path, tool, thumbprint):
    if not re.fullmatch(r"[0-9A-Fa-f]{40}", thumbprint):
        raise ValueError("Expected a Windows certificate thumbprint")
    subprocess.run([tool, "sign", "/sha1", thumbprint, "/fd", "SHA256",
                    "/tr", "http://timestamp.digicert.com", "/td", "SHA256", path], check=True)
    subprocess.run([tool, "verify", "/pa", "/all", path], check=True)


def build(arch, iscc):
    target = f"{arch}-pc-windows-msvc"
    check_host(target)
    machine, name, version, target_dir = app_metadata()
    output = installer_name(machine, version, arch)
    directory = target_dir / "windows"
    directory.mkdir(parents=True, exist_ok=True)
    with TemporaryDirectory(dir=directory) as temp:
        work = Path(temp)
        resources(work, machine, name, version)
        (work / "current.txt").write_bytes(version.encode("ascii"))
        rc = resource_compiler(arch)
        thumbprint = os.environ.get("CHAWPICK_WINDOWS_CERT_SHA1")
        subprocess.run([rc, "/nologo", "/fo", "app.res", "app.rc"], cwd=work, check=True)
        # Use Cargo's reported executable, never a previous build from a guessed path.
        result = subprocess.check_output([
            "cargo", "rustc", "--locked", "--release", "-p", machine, "--bin", machine,
            "--message-format=json-render-diagnostics", "--", "-C", f"link-arg={work / 'app.res'}",
        ], cwd=ROOT, env={**os.environ, "CHAWPICK_PACKAGE": "exe"})
        binary, = [Path(msg["executable"]) for msg in map(json.loads, result.splitlines())
                   if msg.get("executable") and msg["target"]["name"] == machine]
        verify_app(binary, target, machine, f"{name} {version} (exe)")
        payload = binary
        if thumbprint is not None:
            payload = work / binary.name
            shutil.copyfile(binary, payload)
            sign(payload, rc.with_name("signtool.exe"), thumbprint)
        subprocess.run([
            iscc, "/Qp", f"/O{work}", f"/DMachineName={machine}", f"/DDisplayName={name}",
            f"/DAppVer={version}", f"/DNativeArch={ARCHES[arch]}", f"/DOutputName={output}",
            f"/DIconFile={work / 'app.ico'}", f"/DAppFile={payload}",
            f"/DVersionFile={work / 'current.txt'}", WINDOWS / "installer.iss",
        ], cwd=ROOT, check=True)
        installer = directory / f"{output}.exe"
        if thumbprint is not None:
            sign(work / installer.name, rc.with_name("signtool.exe"), thumbprint)
        (work / installer.name).replace(installer)
        print(f"Built {installer}")
        if os.environ.get("GITHUB_OUTPUT"):
            with open(os.environ["GITHUB_OUTPUT"], "a", encoding="utf-8") as out:
                for key, value in dict(installer=installer, binary=binary, machine=machine,
                                       name=name, version=version).items():
                    print(f"{key}={value}", file=out)


if __name__ == "__main__":
    if len(sys.argv) != 2 or sys.argv[1] not in ARCHES or os.name != "nt":
        sys.exit("Usage on Windows: python -m scripts.windows.build <x86_64|aarch64>")
    compiler = os.environ.get("ISCC") or shutil.which("ISCC.exe")
    if not compiler:
        sys.exit("Set ISCC to the path of the Inno Setup compiler")
    build(sys.argv[1], compiler)
