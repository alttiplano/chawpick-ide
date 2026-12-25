import shutil
import subprocess
import tempfile
import unittest
from pathlib import Path
from struct import pack_into

from scripts.check_native import matches_header
from scripts.package_app import ROOT


class NativeUpgrade(unittest.TestCase):
    def test_bundled_assets_follow_the_checkout_with_a_shared_target(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            work = root / "first"
            for name in ("apps", "crates", "assets"):
                shutil.copytree(ROOT / name, work / name)
            for name in ("Cargo.toml", "Cargo.lock"):
                shutil.copyfile(ROOT / name, work / name)

            # Installer scenarios discard each checkout but reuse Cargo's build outputs.
            command = ["cargo", "test", "--locked", "-p", "app-assets", "--test", "assets",
                       "--target-dir", str(root / "target")]
            subprocess.run(command, cwd=work, check=True)
            moved = work.rename(root / "second")
            subprocess.run(command, cwd=moved, check=True)


class NativeHeaders(unittest.TestCase):
    def test_only_matching_target_is_accepted(self):
        headers = {}
        for arch, elf, pe, mach in (
            ("x86_64", 62, 0x8664, 0x01000007),
            ("aarch64", 183, 0xAA64, 0x0100000C),
        ):
            linux = bytearray(64)
            linux[:6] = b"\x7fELF\x02\x01"
            pack_into("<H", linux, 18, elf)
            headers[arch + "-unknown-linux-gnu"] = linux

            windows = bytearray(256)
            windows[:2] = b"MZ"
            pack_into("<I", windows, 60, 128)
            pack_into("<4sH", windows, 128, b"PE\0\0", pe)
            pack_into("<H", windows, 152, 0x20B)
            headers[arch + "-pc-windows-msvc"] = windows

            mac = bytearray(64)
            pack_into("<II", mac, 0, 0xFEEDFACF, mach)
            headers[arch + "-apple-darwin"] = mac

        for actual, header in headers.items():
            for expected in headers:
                with self.subTest(actual=actual, expected=expected):
                    self.assertEqual(matches_header(header, expected), actual == expected)
            self.assertFalse(matches_header(header[:32], actual))

    def test_truncated_pe_header(self):
        data = bytearray(128)
        data[:2] = b"MZ"
        pack_into("<I", data, 60, 124)
        data[124:] = b"PE\0\0"
        self.assertFalse(matches_header(data, "aarch64-pc-windows-msvc"))


if __name__ == "__main__":
    unittest.main()
