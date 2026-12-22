import io
import json
import os
import plistlib
import shutil
import struct
import subprocess
import tempfile
import unittest
from contextlib import redirect_stdout
from pathlib import Path
from unittest.mock import call, patch

from scripts.macos import build as mac
from scripts.package_app import ROOT, brand


class MacPackaging(unittest.TestCase):
    def setUp(self):
        directory = tempfile.TemporaryDirectory()
        self.addCleanup(directory.cleanup)
        self.work = Path(directory.name)
        self.machine = brand("MACHINE_NAME")
        self.name = brand("DISPLAY_NAME")
        self.info = mac.bundle_info(self.machine, self.name, "0.0.1")

    def test_names_match_both_targets(self):
        targets = json.loads((ROOT / "packaging/targets.json").read_text())
        packages = [item for item in targets if item["os"] == "macos"]
        self.assertEqual({item["arch"] for item in packages}, set(mac.CPUS))
        for item in packages:
            arch = item["arch"]
            self.assertEqual(mac.package_name(self.machine, "0.0.1", arch),
                             f"{self.machine}-0.0.1-macos-{arch}.{item['extension']}")
        for version, arch in [("v0.0.1", "x86_64"), ("0.0.1", "arm64")]:
            with self.assertRaises(ValueError):
                mac.package_name(self.machine, version, arch)

    def test_staged_app_and_icon_sizes(self):
        binary = self.work / self.machine
        binary.write_bytes(b"test payload")
        app = self.work / (self.name + ".app")
        mac.stage_app(app, self.info, binary)
        contents = app / "Contents"
        info = plistlib.loads((contents / "Info.plist").read_bytes())
        self.assertEqual(info["CFBundleIdentifier"], "com.chawpick.ide")
        self.assertEqual(info["CFBundleVersion"], "0.0.1")
        self.assertEqual(info["CFBundleDisplayName"], self.name)
        self.assertEqual(info["CFBundleIconFile"], "app-icon.icns")
        exe = contents / "MacOS" / info["CFBundleExecutable"]
        self.assertEqual(exe.read_bytes(), binary.read_bytes())
        self.assertTrue(os.access(exe, os.X_OK))
        iconset = self.work / "app-icon.iconset"
        mac.stage_iconset(iconset, self.machine)
        self.assertEqual(len(list(iconset.glob("*.png"))), 9)
        for icon in iconset.glob("*.png"):
            size = int(icon.stem.split("_")[1].split("x")[0])
            pixels = size * (2 if "@2x" in icon.stem else 1)
            self.assertEqual(struct.unpack_from(">II", icon.read_bytes(), 16), (pixels, pixels))

    def test_no_local_library_paths(self):
        mac.check_libraries("IDE:\n\t/usr/lib/libSystem.B.dylib\n\t/System/Library/Frameworks/AppKit.framework/AppKit")
        for library in ["/opt/homebrew/lib/libfoo.dylib", "@rpath/foo", "/usr/local/lib/foo"]:
            with self.assertRaisesRegex(ValueError, "external library"):
                mac.check_libraries("IDE:\n\t" + library)

    def test_wrong_cpu_stops_before_execution(self):
        binary = self.work / self.machine
        binary.write_bytes(struct.pack("<II", 0xFEEDFACF, 0x01000007) + bytes(56))
        app = self.work / "test.app"
        mac.stage_app(app, self.info, binary)
        with self.assertRaisesRegex(SystemExit, "Mach-O"):
            mac.check_app(app, self.info, "aarch64")

    @patch("scripts.macos.build.time.sleep")
    @patch("scripts.macos.build.subprocess.run")
    def test_busy_create_uses_fresh_image(self, run, sleep):
        def create(args, **kwargs):
            self.assertEqual(args[:2], ["hdiutil", "create"])
            self.assertFalse(args[-1].exists())
            if run.call_count == 1:
                args[-1].write_bytes(b"partial")
                return subprocess.CompletedProcess(args, 1, "hdiutil: create failed - Resource busy\n")
            args[-1].write_bytes(b"complete")
            return subprocess.CompletedProcess(args, 0, "created\n")

        run.side_effect = create
        with redirect_stdout(io.StringIO()) as log:
            image = mac.create_image(self.work / "volume", self.name, self.work / "test.dmg")
        self.assertIn("Resource busy", log.getvalue())
        self.assertEqual(image.read_bytes(), b"complete")
        self.assertEqual(run.call_count, 2)
        sleep.assert_called_once_with(2)

    @patch("scripts.macos.build.time.sleep")
    @patch("scripts.macos.build.subprocess.run")
    def test_busy_create_stops_after_three_attempts(self, run, sleep):
        run.return_value = subprocess.CompletedProcess(
            ["hdiutil", "create"], 1, "hdiutil: create failed - Resource busy\n")
        with redirect_stdout(io.StringIO()), self.assertRaises(subprocess.CalledProcessError):
            mac.create_image(self.work / "volume", self.name, self.work / "test.dmg")
        self.assertEqual(run.call_count, 3)
        self.assertEqual(sleep.call_args_list, [call(2), call(5)])

    @patch("scripts.macos.build.time.sleep")
    @patch("scripts.macos.build.subprocess.run")
    def test_other_create_errors_fail_immediately(self, run, sleep):
        run.return_value = subprocess.CompletedProcess(
            ["hdiutil", "create"], 1, "hdiutil: create failed - No space left on device\n")
        with redirect_stdout(io.StringIO()), self.assertRaises(subprocess.CalledProcessError):
            mac.create_image(self.work / "volume", self.name, self.work / "test.dmg")
        run.assert_called_once()
        sleep.assert_not_called()

    @patch("scripts.macos.build.check_app")
    @patch("scripts.macos.build.subprocess.run")
    def test_checks_the_installed_copy_after_detach(self, run, check_app):
        mount = self.work / "mounted"
        app = self.name + ".app"
        events = []

        def command(args, **kwargs):
            events.append(args[1] if args[0] == "hdiutil" else args[0])
            if args[:2] == ["hdiutil", "attach"]:
                self.assertIn("-readonly", args)
                (mount / "Applications").symlink_to("/Applications")
                (mount / app).mkdir()
            elif args[0] == "ditto":
                shutil.copytree(args[1], args[2])

        run.side_effect = command
        check_app.side_effect = lambda *_: events.append("check")
        mac.check_image(self.work / "test.dmg", self.work, self.info, "aarch64")
        self.assertEqual(events, ["verify", "attach", "ditto", "detach", "check"])
        check_app.assert_called_once_with(self.work / "test install" / app, self.info, "aarch64")

    @patch("scripts.macos.build.subprocess.run")
    def test_invalid_image_link_still_detaches(self, run):
        def command(args, **kwargs):
            if args[:2] == ["hdiutil", "attach"]:
                (self.work / "mounted/Applications").symlink_to("/wrong")

        run.side_effect = command
        with self.assertRaisesRegex(SystemExit, "Applications link"):
            mac.check_image(self.work / "test.dmg", self.work, self.info, "x86_64")
        run.assert_called_with(["hdiutil", "detach", self.work / "mounted"], check=True)


if __name__ == "__main__":
    unittest.main()
