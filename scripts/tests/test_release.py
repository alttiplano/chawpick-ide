import tempfile
import unittest
from pathlib import Path

from scripts.release.release import artifact, validate_ci, validate_version


class ReleaseTests(unittest.TestCase):
    def setUp(self):
        directory = tempfile.TemporaryDirectory()
        self.addCleanup(directory.cleanup)
        self.root = Path(directory.name)
        (self.root / "Cargo.toml").write_text('[workspace.package]\nversion = "1.2.3"\n')
        (self.root / "Cargo.lock").write_text('[[package]]\nname = "chawpick-ide"\nversion = "1.2.3"\n')
        self.notes = self.root / "CHANGELOG.md"
        self.notes.write_text("## [1.2.3] - 2026-01-01\n\n- Example change.\n")
        self.sha = "a" * 40
        self.run = dict(id=1, head_sha=self.sha, event="push", status="completed", conclusion="success")

    def test_matching_release(self):
        validate_ci(self.sha, self.sha, [self.run])
        self.assertEqual(validate_version(self.root, "v1.2.3"), "1.2.3")

    def test_wrong_tag_or_stale_lock(self):
        with self.assertRaisesRegex(ValueError, "tag"):
            validate_version(self.root, "v1.2.4")
        (self.root / "Cargo.lock").write_text('[[package]]\nname = "chawpick-ide"\nversion = "1.2.2"\n')
        with self.assertRaisesRegex(ValueError, "Cargo.lock"):
            validate_version(self.root, "v1.2.3")

    def test_missing_duplicate_or_empty_notes(self):
        valid = self.notes.read_text()
        for text in ("", valid * 2, "## [1.2.3] - 2026-01-01\n---\nFooter"):
            self.notes.write_text(text)
            with self.assertRaises(ValueError):
                validate_version(self.root, "v1.2.3")

    def test_only_latest_ci_for_selected_commit_counts(self):
        other = "b" * 40
        with self.assertRaises(ValueError):
            validate_ci(self.sha, other, [self.run])
        with self.assertRaises(ValueError):
            validate_ci(other, other, [self.run])
        for result in ("failure", "cancelled", "skipped", None):
            latest = dict(self.run, id=2, conclusion=result)
            with self.assertRaises(ValueError):
                validate_ci(self.sha, self.sha, [latest, self.run])

    def test_both_packages_require_exact_nonempty_files(self):
        for package, extension in (("appimage", "AppImage"), ("deb", "deb")):
            folder = self.root / package
            folder.mkdir()
            path = folder / f"chawpick-ide-1.2.3-linux-x86_64.{extension}"
            path.touch()
            with self.assertRaises(ValueError):
                artifact(self.root, "1.2.3", package)
            path.write_bytes(b"fixture")
            self.assertEqual(artifact(self.root, "1.2.3", package), path)
            with self.assertRaises(ValueError):
                artifact(self.root, "1.2.4", package)


if __name__ == "__main__":
    unittest.main()
