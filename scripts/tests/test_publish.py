"""Exercise publication without GitHub or persistent private keys."""

import contextlib
import io
import json
import os
from pathlib import Path
import shutil
import subprocess
import tempfile
import unittest
from unittest.mock import patch

from scripts.release import publish
from scripts.release.release_assets import (MANIFEST, MANIFEST_V2, SIGNATURE, SIGNATURE_V2,
                                            SUMS, expected, expected_v2, openssl, release_metadata,
                                            release_targets, verify)

SHA = "a" * 40
STABLE = {"tag_name": "v0.0.1", "draft": False, "prerelease": False}


class PolicyTests(unittest.TestCase):
    def test_first_and_subsequent_releases(self):
        self.assertTrue(publish.check_history("0.0.1", []))
        self.assertTrue(publish.check_history("0.0.1", [dict(STABLE, tag_name="v0.1.0-rc.1", prerelease=True)]))
        self.assertFalse(publish.check_history("0.0.1", [STABLE]))
        self.assertTrue(publish.check_history("0.0.2", [STABLE]))
        self.assertTrue(publish.check_history("0.0.10", [dict(STABLE, tag_name="v0.0.9")]))
        for version, history in [
            ("0.0.2", []), ("0.01.0", []), ("0.0.1-beta", []),
            ("0.0.1", [dict(STABLE, draft=True)]),
            ("0.0.1", [dict(STABLE, prerelease=True)]),
            ("0.0.1", [STABLE, dict(STABLE, tag_name="v0.0.10")]),
        ]:
            with self.assertRaises(ValueError):
                publish.check_history(version, history)

    @patch("scripts.release.publish.check_main")
    @patch("scripts.release.publish.check_ci")
    @patch("scripts.release.publish.check_remote")
    @patch("scripts.release.publish.trusted_keys")
    @patch("scripts.release.publish.validate_version")
    def test_automatic_selection(self, validate, keys, remote, ci, main):
        with patch.object(Path, "read_text", return_value='[workspace.package]\nversion = "0.0.1"'), \
                contextlib.redirect_stdout(io.StringIO()) as out:
            remote.return_value = False
            publish.select(SHA)
            self.assertEqual(out.getvalue(), "")
            ci.assert_not_called()
            keys.assert_not_called()
            remote.return_value = True
            publish.select(SHA)
            self.assertEqual(out.getvalue(), "0.0.1\n")
            validate.assert_called_once_with(Path.cwd(), "v0.0.1")
            keys.assert_called_once()
            remote.assert_called_with("0.0.1")
            ci.assert_called_once_with(SHA, wait=True)

    @patch("scripts.release.publish.gh")
    def test_paginated_history_and_orphan_tag(self, gh):
        gh.return_value = json.dumps([[], [STABLE]])
        self.assertFalse(publish.check_remote("0.0.1"))
        gh.side_effect = ["[[]]", '[{"ref":"refs/tags/v0.0.1"}]']
        with self.assertRaisesRegex(ValueError, "Tag"):
            publish.check_remote("0.0.1")

    def test_manual_run_cannot_enter_production(self):
        with patch.dict(os.environ, GITHUB_EVENT_NAME="workflow_dispatch", GITHUB_REF="refs/heads/main"), \
                patch("sys.argv", ["publish.py", "select"]), self.assertRaisesRegex(ValueError, "push"):
            publish.main()

    @patch("scripts.release.publish.api")
    def test_main_push_ci_only(self, api):
        run = dict(id=3, head_sha=SHA, head_branch="main", event="push",
                   status="completed", conclusion="success")
        api.return_value = {"workflow_runs": [run]}
        publish.check_ci(SHA)
        for changes in [dict(head_branch="dev"), dict(head_sha="b" * 40),
                        dict(event="pull_request"), dict(status="queued"), dict(conclusion="failure")]:
            api.return_value = {"workflow_runs": [run | changes]}
            with self.assertRaises(ValueError):
                publish.check_ci(SHA)

    @patch("scripts.release.publish.api")
    @patch("scripts.release.publish.subprocess.check_output", return_value=SHA)
    def test_stale_commit(self, git, api):
        api.return_value = {"object": {"sha": "b" * 40}}
        with patch.dict(os.environ, GITHUB_REPOSITORY="alttiplano/chawpick-ide", GITHUB_REF="refs/heads/main"):
            with self.assertRaisesRegex(ValueError, "Stale"):
                publish.check_main(SHA)


class PublisherTests(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        root = Path(tmp.name)
        keys = root / "trusted-keys.bin"
        keys.touch()
        key_patch = patch.object(publish, "KEYS", keys)
        key_patch.start()
        self.addCleanup(key_patch.stop)
        self.folder = root / "assets"
        self.folder.mkdir()
        self.version = "0.0.1"
        for ext in ["AppImage", "deb"]:
            (self.folder / f"chawpick-ide-{self.version}-linux-x86_64.{ext}").write_bytes(ext.encode())
        v2 = expected_v2(self.folder, self.version, "linux-x64")
        sums, data = expected(self.folder, self.version)
        (self.folder / MANIFEST_V2).write_bytes(v2)
        (self.folder / SUMS).write_bytes(sums)
        (self.folder / MANIFEST).write_bytes(data)
        self.pem = openssl("genpkey", "-algorithm", "ED25519")
        self.public = root / "public.pem"
        subprocess.run(["openssl", "pkey", "-pubout", "-out", self.public],
                       input=self.pem, check=True)

    def test_eight_installers_share_one_signer_and_reject_foreign_or_changed_files(self):
        publish.import_public(self.public)
        version = "0.0.2"
        folder = self.folder.parent / "native"
        folder.mkdir()
        for target in release_targets("all"):
            path = folder / f"chawpick-ide-{version}-{target['os']}-{target['arch']}.{target['extension']}"
            path.write_bytes(path.name.encode())
        for name, data in release_metadata(folder, version, "all", ()).items():
            (folder / name).write_bytes(data)
        with self.assertRaisesRegex(ValueError, "Unexpected"):
            publish.sign(folder, version, self.pem, profile="linux-windows")
        self.assertFalse((folder / SIGNATURE).exists())
        public = bytes.fromhex(publish.sign(folder, version, self.pem, profile="all"))
        files = publish.checked_manifests(folder, version, public, profile="all")
        legacy = json.loads(files[MANIFEST])["packages"]
        current = json.loads(files[MANIFEST_V2])["packages"]
        self.assertEqual(len(current), 8)
        self.assertEqual(len(legacy), 2)
        self.assertEqual(len(files[SUMS].splitlines()), 8)
        for package in legacy:
            self.assertIn(package, current)
        for package in current:
            path = folder / package["filename"]
            data = path.read_bytes()
            path.write_bytes(b"!" + data[1:])
            with self.assertRaisesRegex(ValueError, "mismatch"):
                publish.checked_manifests(folder, version, public, profile="all")
            path.write_bytes(data)

    def test_signer_and_manifest(self):
        with self.assertRaises(ValueError):
            publish.sign(self.folder, self.version, self.pem)
        publish.import_public(self.public)
        for key in [b"", openssl("genpkey", "-algorithm", "ED25519")]:
            with self.assertRaises(ValueError):
                publish.sign(self.folder, self.version, key)
        der = bytes.fromhex(publish.sign(self.folder, self.version, self.pem))
        verify(self.folder, self.version, der)
        self.assertEqual(der[12:], publish.KEYS.read_bytes())
        (self.folder / SIGNATURE_V2).write_bytes((self.folder / SIGNATURE).read_bytes())
        with self.assertRaises(subprocess.CalledProcessError):
            publish.checked_manifests(self.folder, self.version, der)
        for name in (SIGNATURE, SIGNATURE_V2):
            (self.folder / name).unlink()
        (self.folder / MANIFEST).write_bytes(b"{}")
        with self.assertRaises(ValueError):
            publish.sign(self.folder, self.version, self.pem)

    @patch("scripts.release.publish.check_main")
    @patch("scripts.release.publish.check_ci")
    @patch("scripts.release.publish.check_remote")
    @patch("scripts.release.publish.validate_version")
    @patch("scripts.release.release_assets.release_notes", return_value="Test notes")
    def test_only_verified_draft_can_go_live(self, *_):
        publish.import_public(self.public)
        public = publish.sign(self.folder, self.version, self.pem)
        actions = []

        def fake_gh(group, action, tag, *args):
            self.assertEqual((group, tag), ("release", "v0.0.1"))
            actions.append(action)
            if action == "create":
                self.assertIn("--draft", args)
                self.assertEqual(args[args.index("--title") + 1], "Chawpick IDE v0.0.1")
                body = args[args.index("--notes-file") + 1].read_text()
                self.assertIn("Test notes", body)
                self.assertEqual(body.count("/releases/download/v0.0.1/"), 7)
                self.assertLess(body.index("[.deb]"), body.index("[.AppImage]"))
                for path in self.folder.iterdir():
                    self.assertIn(f"/releases/download/v0.0.1/{path.name})", body)
                self.assertNotIn("Windows", body)
                self.assertEqual(args[args.index("--target") + 1], SHA)
            if action == "view":
                return json.dumps(dict(isDraft=True, targetCommitish=SHA))
            if action == "download":
                dest = Path(args[args.index("--dir") + 1])
                shutil.copytree(self.folder, dest)
                if missing:
                    (dest / missing).unlink()
                elif corrupt:
                    (dest / MANIFEST).write_bytes(b"{}")
            if action == "edit":
                self.assertIn("--draft=false", args)
                self.assertIn("--latest", args)
            return ""

        with patch.dict(os.environ, SIGNER_PUBLIC=public), patch("scripts.release.publish.gh", fake_gh):
            corrupt = False
            for missing in (MANIFEST, SIGNATURE, MANIFEST_V2, SIGNATURE_V2, "chawpick-ide-0.0.1-linux-x86_64.deb",
                            "chawpick-ide-0.0.1-linux-x86_64.AppImage"):
                with self.subTest(missing=missing), self.assertRaisesRegex(ValueError, "differ"):
                    publish.publish(self.folder, self.version, SHA)
                self.assertEqual(actions, ["create", "view", "download"])
                actions.clear()
            missing = None
            corrupt = True
            with self.assertRaisesRegex(ValueError, "differ"):
                publish.publish(self.folder, self.version, SHA)
            self.assertNotIn("edit", actions)
            actions.clear()
            corrupt = False
            publish.publish(self.folder, self.version, SHA)
            self.assertEqual(actions, ["create", "view", "download", "edit"])


if __name__ == "__main__":
    unittest.main()
