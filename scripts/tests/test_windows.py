import base64
import json
import subprocess
import struct
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

from scripts.release.catalog import restore
from scripts.windows import build as windows


class WindowsPackaging(unittest.TestCase):
    def test_architectures_and_installer_names_match_contract(self):
        targets = json.loads((windows.ROOT / "packaging/targets.json").read_text())
        packages = [t for t in targets if t["os"] == "windows"]
        self.assertEqual({t["arch"] for t in packages}, set(windows.ARCHES))
        self.assertEqual(windows.ARCHES, {"x86_64": "x64os", "aarch64": "arm64"})
        machine = windows.brand("MACHINE_NAME")
        for package in packages:
            arch = package["arch"]
            base = windows.installer_name(machine, "0.0.2", arch)
            self.assertEqual(f"{base}.exe", f"{machine}-0.0.2-windows-{arch}.{package['extension']}")

    def test_catalog_is_required_and_restored_byte_for_byte(self):
        with tempfile.TemporaryDirectory() as temp:
            for bad in ("", "!!"):
                with self.assertRaises(ValueError):
                    restore(temp, bad)
            raw = b'{"example":true}\n'
            root = restore(temp, base64.b64encode(raw))
            self.assertEqual((root / "windows-x86_64-msvc/catalog.json").read_bytes(), raw)

    @patch("scripts.windows.build.subprocess.run")
    def test_optional_signing_verifies_and_propagates_failure(self, run):
        with self.assertRaises(ValueError):
            windows.sign("app.exe", "signtool", "")
        run.assert_not_called()
        run.side_effect = [None, subprocess.CalledProcessError(1, "verify")]
        with self.assertRaises(subprocess.CalledProcessError):
            windows.sign("app.exe", "signtool", "A" * 40)
        self.assertEqual([call.args[0][1] for call in run.call_args_list], ["sign", "verify"])
        for call in run.call_args_list:
            self.assertTrue(call.kwargs["check"])
            self.assertEqual(call.args[0][-1], "app.exe")

    def test_invalid_inputs(self):
        for version, arch in [("v1.0.0", "x86_64"), ("1.0.65536", "aarch64"), ("1.0.0", "arm")]:
            with self.assertRaises(ValueError):
                windows.installer_name("example", version, arch)

    def test_window_png_outside_resources_does_not_count_as_explorer_icon(self):
        machine = windows.brand("MACHINE_NAME")
        icon = (windows.ROOT / f"assets/app-icon/hicolor/256x256/apps/{machine}.png").read_bytes()
        image = bytearray(512)
        image[:2] = b"MZ"
        struct.pack_into("<I", image, 60, 128)
        struct.pack_into("<4sHH12xH", image, 128, b"PE\0\0", 0xAA64, 1, 240)
        struct.pack_into("<H66xH", image, 152, 0x20B, 2)
        target = "aarch64-pc-windows-msvc"
        with tempfile.TemporaryDirectory() as path:
            binary = Path(path) / "test.exe"
            for section in (b".rdata", b".rsrc"):
                struct.pack_into("<8s8xII", image, 392, section, len(icon), len(image))
                binary.write_bytes(image + icon)
                if section == b".rdata":
                    with self.assertRaisesRegex(SystemExit, "icon"):
                        windows.verify_resources(binary, target, machine)
                else:
                    windows.verify_resources(binary, target, machine)
                    with self.assertRaisesRegex(SystemExit, "native"):
                        windows.verify_resources(binary, "x86_64-pc-windows-msvc", machine)

    def test_resources_preserve_icon_frames_and_version(self):
        machine = windows.brand("MACHINE_NAME")
        name = windows.brand("DISPLAY_NAME")
        with tempfile.TemporaryDirectory() as path:
            work = Path(path)
            windows.resources(work, machine, name, "0.1.2")
            icon = (work / "app.ico").read_bytes()
            rc = (work / "app.rc").read_text()
        self.assertIn("FILEVERSION 0,1,2,0", rc)
        self.assertIn(name, rc)
        self.assertEqual(struct.unpack_from("<HHH", icon), (0, 1, 6))
        for index, size in enumerate((16, 32, 48, 64, 128, 256)):
            width, height, length, offset = struct.unpack_from("<BB6xII", icon, 6 + 16 * index)
            self.assertEqual((width or 256, height or 256), (size, size))
            path = windows.ROOT / f"assets/app-icon/hicolor/{size}x{size}/apps/{machine}.png"
            self.assertEqual(icon[offset:offset+length], path.read_bytes())


if __name__ == "__main__":
    unittest.main()
