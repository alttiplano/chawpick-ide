import json
import os
import subprocess
import sys
import tempfile
import tomllib
import unittest
from pathlib import Path
from unittest.mock import patch

from scripts.release.release_assets import (
    MANIFEST, MANIFEST_V2, MAX_PACKAGE, SIGNATURE, SIGNATURE_V2, SUMS,
    brand, expected, expected_v2, rehearse_both, release_targets, sign_test, verify,
)


class TargetContractTests(unittest.TestCase):
    def test_package_names(self):
        targets = json.loads(Path("packaging/targets.json").read_text())
        formats = {"linux": ("deb", "appimage"), "windows": ("exe",), "macos": ("dmg",)}
        expected_targets = {(os_name, arch, fmt) for os_name, choices in formats.items()
                            for arch in ("x86_64", "aarch64") for fmt in choices}
        identities = [(t["os"], t["arch"], t["format"]) for t in targets]
        self.assertCountEqual(identities, expected_targets)
        product = brand('MACHINE_NAME')
        names = set()
        for target in targets:
            fmt = target["format"]
            self.assertEqual(target["extension"], "AppImage" if fmt == "appimage" else fmt)
            for version in ("0.0.2", "0.0.3", "0.1.0"):
                name = f"{product}-{version}-{target['os']}-{target['arch']}.{target['extension']}"
                self.assertNotIn(name.casefold(), names)
                names.add(name.casefold())

    def test_explicit_profiles_require_exact_assets(self):
        for profile, count in (("linux-x64", 2), ("linux-windows-x64", 3), ("linux-windows", 6), ("all", 8)):
            with self.subTest(profile=profile), tempfile.TemporaryDirectory() as tmp:
                folder = Path(tmp)
                for t in release_targets(profile):
                    name = f"chawpick-ide-0.0.2-{t['os']}-{t['arch']}.{t['extension']}"
                    (folder / name).write_bytes(name.encode())
                manifest = json.loads(expected_v2(folder, "0.0.2", profile))
                self.assertEqual(len(manifest["packages"]), count)
                extra = folder / ("chawpick-ide-0.0.2-macos-aarch64.dmg" if count < 8 else "extra.deb")
                extra.write_bytes(b"unexpected")
                with self.assertRaisesRegex(ValueError, "Unexpected"):
                    rehearse_both(folder, "0.0.2", profile)
                extra.unlink()
                for path in list(folder.iterdir()):
                    path.unlink()
                    with self.assertRaisesRegex(ValueError, "Missing"):
                        rehearse_both(folder, "0.0.2", profile)
                    path.write_bytes(path.name.encode())
                self.assertEqual(len(list(folder.iterdir())), count)

    def test_invalid_profile_and_duplicate_target(self):
        with self.assertRaisesRegex(ValueError, "Unknown"):
            release_targets("auto")
        targets = release_targets("all")
        targets[-1] = targets[0]
        with patch.object(Path, "read_text", return_value=json.dumps(targets)):
            with self.assertRaisesRegex(ValueError, "Duplicate"):
                release_targets("all")


class AssetTests(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.folder = Path(tmp.name) / "assets"
        self.folder.mkdir()
        self.version = "0.0.2"
        for ext in ("AppImage", "deb"):
            (self.folder / f"chawpick-ide-{self.version}-linux-x86_64.{ext}").write_bytes(ext.encode())
        sums, data = expected(self.folder, self.version)
        (self.folder / SUMS).write_bytes(sums)
        self.manifest = self.folder / MANIFEST
        self.manifest.write_bytes(data)
        self.public = sign_test(self.folder, self.version)

    def check(self):
        verify(self.folder, self.version, self.public, "0.0.1")

    def test_upgrade_and_downgrade(self):
        self.check()
        manifest = json.loads(self.manifest.read_bytes())
        targets = json.loads(Path("packaging/targets.json").read_text())
        linux = {t["format"]: t["extension"] for t in targets
                 if (t["os"], t["arch"]) == ("linux", "x86_64")}
        for package in manifest["packages"]:
            extension = linux[package["format"]]
            self.assertEqual(package["filename"], f"chawpick-ide-{self.version}-linux-x86_64.{extension}")
        self.assertEqual(manifest["schema"], 1)
        self.assertEqual(manifest["tag"], "v0.0.2")
        self.assertEqual([p["format"] for p in manifest["packages"]], ["appimage", "deb"])
        self.assertEqual([p["size"] for p in manifest["packages"]], [8, 3])
        subprocess.run(["sha256sum", "--check", "--strict", SUMS], cwd=self.folder,
                       check=True, stdout=subprocess.PIPE)
        for installed in ("0.0.2", "0.0.10", "1.0.0"):
            with self.assertRaisesRegex(ValueError, "newer"):
                verify(self.folder, self.version, self.public, installed)

    def test_joint_rehearsal_requires_all_packages_before_signing(self):
        with self.assertRaisesRegex(ValueError, "Missing"):
            rehearse_both(self.folder, self.version, "all")
        self.assertFalse((self.folder / MANIFEST_V2).exists())
        self.assertFalse((self.folder / SIGNATURE_V2).exists())

    def test_modified_bytes(self):
        for path in self.folder.iterdir():
            with self.subTest(path=path.name):
                data = path.read_bytes()
                path.write_bytes(bytes([data[0] ^ 1]) + data[1:])
                with self.assertRaises((ValueError, subprocess.CalledProcessError)):
                    self.check()
                path.write_bytes(data)

    def test_missing_files(self):
        for path in list(self.folder.iterdir()):
            data = path.read_bytes()
            path.unlink()
            with self.assertRaises(ValueError):
                self.check()
            path.write_bytes(data)

    def test_other_key_and_truncated_signature(self):
        sign_test(self.folder, self.version)
        with self.assertRaises(subprocess.CalledProcessError):
            self.check()
        (self.folder / SIGNATURE).write_bytes(b"short")
        with self.assertRaises(ValueError):
            self.check()

    def test_signing_refuses_unexpected_metadata(self):
        original = json.loads(self.manifest.read_bytes())
        entries = original["packages"]
        changes = [dict(schema=2), dict(product="other"), dict(channel="beta"),
                   dict(tag="v0.0.1"), dict(version="0.0.2-rc.1"), dict(packages=entries * 2),
                   dict(packages=[dict(entries[0], arch="arm64"), entries[1]])]
        for change in changes:
            with self.subTest(change=change):
                self.manifest.write_text(json.dumps(original | change, indent=2) + "\n")
                with self.assertRaisesRegex(ValueError, "Manifest"):
                    sign_test(self.folder, self.version)

    def test_file_limits_and_stable_versions(self):
        for version in ("0.0.2-beta", "0.0.2+test", "00.0.2"):
            with self.assertRaisesRegex(ValueError, "stable"):
                expected(self.folder, version)
        with next(self.folder.glob("*.deb")).open("wb") as stream:
            stream.truncate(MAX_PACKAGE + 1)
        with self.assertRaisesRegex(ValueError, "size"):
            self.check()

    def test_complete_rehearsal(self):
        version = tomllib.loads(Path("Cargo.toml").read_text())["workspace"]["package"]["version"]
        with tempfile.TemporaryDirectory() as tmp:
            folder = Path(tmp) / "assets"
            folder.mkdir()
            for ext in ("AppImage", "deb"):
                (folder / f"chawpick-ide-{version}-linux-x86_64.{ext}").write_bytes(ext.encode())
            (folder / f"chawpick-ide-{version}-windows-x86_64.exe").write_bytes(b"exe")
            env = dict(os.environ, RELEASE_PROFILE="linux-windows-x64")
            for stage in ("checksums", "manifest", "sign", "draft"):
                result = subprocess.run([sys.executable, "-B", "-m", "scripts.release.release_assets", stage, folder, version],
                                        env=env, check=True, text=True, stdout=subprocess.PIPE)
                if stage == "sign":
                    env["REHEARSAL_PUBLIC_KEY"] = result.stdout.strip()
            self.assertEqual(len(list(folder.iterdir())), 8)
            preview = (folder.parent / "REVIEW.md").read_text()
            self.assertIn("do not publish", preview)
            self.assertIn("| Linux | x64 | [.deb]", preview)
            self.assertIn("| Linux | x64 | [.AppImage]", preview)
            self.assertIn("| Windows | x64 | [.exe]", preview)
            for asset in folder.iterdir():
                self.assertIn(f"/releases/download/v{version}/{asset.name})", preview)
            self.assertTrue((folder.parent / "test-public.der").is_file())


if __name__ == "__main__":
    unittest.main()
