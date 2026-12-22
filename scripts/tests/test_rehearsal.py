"""Offline assembly fixtures. Native installation checks run on their own hosts."""

import json
import os
from pathlib import Path
import subprocess
import tempfile
import unittest
from unittest.mock import patch

from scripts.release import rehearsal as joint
from scripts.release.release_assets import MANIFEST, MANIFEST_V2, SIGNATURE, SIGNATURE_V2

SHA = "a" * 40


def fixture(path, target, version):
    arch = target["arch"]
    if target["format"] == "deb":
        with tempfile.TemporaryDirectory() as tmp:
            control = Path(tmp) / "DEBIAN/control"
            control.parent.mkdir()
            cpu = {"x86_64": "amd64", "aarch64": "arm64"}[arch]
            control.write_text(f"Package: chawpick-ide\nVersion: {version}\nArchitecture: {cpu}\n"
                               "Maintainer: CI <ci@example.org>\nDescription: test fixture\n")
            subprocess.run(["dpkg-deb", "--build", tmp, path], check=True, stdout=subprocess.DEVNULL)
    elif target["format"] == "appimage":
        header = bytearray(64)
        header[:6] = b"\x7fELF\x02\x01"
        header[8:11] = b"AI\x02"
        header[18] = 62 if arch == "x86_64" else 183
        path.write_bytes(header)
    else:
        # Only the transfer checks are simulated for these containers.
        path.write_bytes(path.name.encode())


def staged(root, profile, version, local_linux=None):
    inputs = root / "inputs"
    inputs.mkdir()
    for job, files in joint.layout(version, profile).items():
        system, arch, _ = joint.PRODUCERS[job]
        native = root / "target"
        if local_linux and job in ("deb", "appimage"):
            native = local_linux
        else:
            for name, target in files.items():
                path = native / joint.DIRECTORIES[target["format"]] / name
                path.parent.mkdir(parents=True, exist_ok=True)
                fixture(path, target, version)
        cpu = {"x86_64": "X64", "aarch64": "ARM64"}[arch]
        with patch.dict(os.environ, RUNNER_OS=system, RUNNER_ARCH=cpu):
            joint.stage(native, inputs / ("rehearsal-" + job), version, profile, job, SHA)
    return inputs


class CombinedRehearsal(unittest.TestCase):
    def setUp(self):
        self.root = Path(self.enterContext(tempfile.TemporaryDirectory()))
        self.output = self.root / "combined"

    def test_profiles(self):
        for profile, count in (("linux-windows-x64", 3), ("linux-windows", 6), ("all", 8)):
            with self.subTest(profile=profile), tempfile.TemporaryDirectory() as tmp:
                folder = Path(tmp) / "combined"
                inputs = staged(Path(tmp), profile, "0.0.2")
                sums = joint.combine(inputs, folder, "0.0.2", profile, SHA)
                self.assertEqual(len(sums.splitlines()), count)
                legacy = json.loads((folder / MANIFEST).read_bytes())["packages"]
                current = json.loads((folder / MANIFEST_V2).read_bytes())["packages"]
                self.assertEqual(len(current), count)
                self.assertEqual(len(legacy), 2)
                for item in legacy:
                    self.assertIn(item, current)
                self.assertEqual((folder / SIGNATURE).stat().st_size, 64)
                self.assertEqual((folder / SIGNATURE_V2).stat().st_size, 64)
                self.assertEqual((folder / "public.der").stat().st_size, 44)

    def test_rejects_missing_and_extra_artifacts(self):
        inputs = staged(self.root, "linux-windows", "0.0.2")
        with self.assertRaisesRegex(ValueError, "missing native"):
            joint.combine(inputs, self.output, "0.0.2", "all", SHA)
        (inputs / "duplicate").mkdir()
        with self.assertRaisesRegex(ValueError, "Unexpected"):
            joint.combine(inputs, self.output, "0.0.2", "linux-windows", SHA)

    def test_rejects_an_extra_file_inside_a_valid_group(self):
        inputs = staged(self.root, "linux-windows", "0.0.2")
        (inputs / "rehearsal-deb" / "extra.deb").touch()
        with self.assertRaisesRegex(ValueError, "Unexpected contents"):
            joint.combine(inputs, self.output, "0.0.2", "linux-windows", SHA)

    def test_rejects_changed_bytes_before_signing(self):
        inputs = staged(self.root, "linux-windows", "0.0.2")
        exe = next(inputs.rglob("*.exe"))
        exe.write_bytes(b"x" * exe.stat().st_size)
        with self.assertRaisesRegex(ValueError, "verification mismatch"):
            joint.combine(inputs, self.output, "0.0.2", "linux-windows", SHA)
        self.assertFalse((self.output / SIGNATURE).exists())

    def test_rejects_stale_commit_and_wrong_version(self):
        inputs = staged(self.root, "linux-windows", "0.0.2")
        with self.assertRaisesRegex(ValueError, "verification mismatch"):
            joint.combine(inputs, self.output, "0.0.2", "linux-windows", "b" * 40)
        with self.assertRaisesRegex(ValueError, "Unexpected contents"):
            joint.combine(inputs, self.root / "other", "0.0.3", "linux-windows", SHA)

    def test_rejects_mislabeled_cpu(self):
        for fmt in ("deb", "appimage"):
            target = dict(os="linux", arch="x86_64", format=fmt)
            path = self.root / fmt
            fixture(path, target, "0.0.2")
            with self.assertRaisesRegex(ValueError, "Wrong"):
                joint.inspect(path, target | {"arch": "aarch64"})

    @patch.dict(os.environ, RUNNER_OS="Windows", RUNNER_ARCH="X64")
    def test_wrong_native_runner(self):
        with self.assertRaisesRegex(ValueError, "Wrong native"):
            joint.stage(self.root, self.output, "0.0.2", "linux-windows", "windows_arm64_packages", SHA)


if __name__ == "__main__":
    unittest.main()
