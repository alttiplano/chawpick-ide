import os
import platform
import subprocess
import sys
from pathlib import Path
from struct import unpack_from


def check_host(target):
    arch = target.split("-")[0]
    runner = {"x86_64": "X64", "aarch64": "ARM64"}[arch]
    machine = platform.machine().lower()
    cpu = {"amd64": "x86_64", "arm64": "aarch64"}.get(machine, machine)
    compiler = subprocess.check_output(["rustc", "-vV"], text=True)
    print(f"Runner: {platform.system()} {machine}\n{compiler}")
    if cpu != arch or os.environ.get("RUNNER_ARCH", runner) != runner:
        sys.exit(f"Expected a native {runner} runner")
    if f"host: {target}" not in compiler.splitlines():
        sys.exit(f"Expected Rust host {target}")


def matches_header(data, target):
    arch, system = target.split("-", 1)
    arm = arch == "aarch64"
    if len(data) < 64 or arch not in ("x86_64", "aarch64"):
        return False
    if system == "unknown-linux-gnu":
        return (data.startswith(b"\x7fELF\x02\x01")
                and unpack_from("<H", data, 18)[0] == (0xB7 if arm else 0x3E))
    if system == "apple-darwin":
        return (data.startswith(b"\xcf\xfa\xed\xfe")
                and unpack_from("<I", data, 4)[0] == (0x100000C if arm else 0x1000007))
    if system == "pc-windows-msvc":
        offset = unpack_from("<I", data, 60)[0]
        return (data.startswith(b"MZ") and data.startswith(b"PE\0\0", offset)
                and len(data) >= offset + 26
                and unpack_from("<H", data, offset + 4)[0] == (0xAA64 if arm else 0x8664)
                and unpack_from("<H", data, offset + 24)[0] == 0x20B)
    return False


def check_elf(target, path):
    with open(path, "rb") as stream:
        if not target.endswith("-unknown-linux-gnu") or not matches_header(stream.read(64), target):
            sys.exit(f"Expected a {target} ELF file: {path}")


def check_binary(target):
    filename = "chawpick-ide.exe" if os.name == "nt" else "chawpick-ide"
    binary = Path("target", "debug", filename)
    with binary.open("rb") as stream:
        if not matches_header(stream.read(4096), target):
            sys.exit(f"Unexpected executable header for {target}")
    version = subprocess.check_output([binary, "--version"], text=True, timeout=20).strip()
    print(f"{target}: {version}")
    if not version.startswith("Chawpick IDE "):
        sys.exit("Unexpected version response")


if __name__ == "__main__":
    mode, triple, *args = sys.argv[1:]
    {"host": check_host, "binary": check_binary, "elf": check_elf}[mode](triple, *args)
