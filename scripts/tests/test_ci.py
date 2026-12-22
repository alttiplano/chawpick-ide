import io
import json
import unittest
from contextlib import redirect_stdout
from pathlib import Path
from unittest.mock import patch

from scripts import ci
from scripts.release.release_assets import release_targets


def results(jobs):
    checks = {job: {"result": "success" if job in jobs else "skipped"} for job in ci.FULL}
    checks["select"] = {"result": "success", "outputs": {"jobs": json.dumps(sorted(jobs))}}
    return checks


class Policy(unittest.TestCase):
    def setUp(self):
        self.enterContext(redirect_stdout(io.StringIO()))

    def test_dev(self):
        for path, expected in [
            ("README.md", {"docs"}),
            ("crates/ui/src/theme/mod.rs", ci.UI),
            ("packaging/windows/installer.iss", ci.WINDOWS),
            ("scripts/windows/build.py", ci.WINDOWS),
            ("scripts/tests/integration/test-windows-installer.ps1", ci.WINDOWS),
            ("scripts/macos/build.py", ci.MAC),
            ("scripts/tests/test_macos.py", ci.MAC),
            ("scripts/tests/integration/test-appimage-window.sh", {"appimage", "linux_arm64_packages"}),
            ("scripts/tests/integration/test-deb.sh", {"deb", "linux_arm64_packages"}),
            ("scripts/linux/rehearse.py", ci.LINUX),
            ("scripts/release/publish.py", ci.FULL),
            ("scripts/linux/build-deb.sh", {"deb", "linux_arm64_packages"}),
            ("scripts/linux/build-appimage.sh", {"appimage", "linux_arm64_packages"}),
            ("scripts/linux/package.sh", ci.LINUX),
        ]:
            with self.subTest(path=path):
                self.assertEqual(ci.select("dev", [path]), expected)
                ci.gate(results(expected), "linux-windows", "dev")

    @patch("scripts.ci.subprocess.check_output")
    def test_rename_deletion_and_mixed_changes(self, git):
        git.side_effect = [b"base\n", b"crates/ui/src/old file.rs\0README.md\0scripts/windows/build.py\0"]
        paths = ci.changes("base", "head")
        self.assertIn("--no-renames", git.call_args.args[0])
        self.assertEqual(ci.select("dev", paths), ci.UI | ci.WINDOWS | {"docs"})

    def test_full(self):
        for base in ("main", "", "other"):
            self.assertEqual(ci.select(base, ["README.md"]), ci.FULL)
            with self.assertRaises(ValueError):
                ci.gate(results(ci.UI), "linux-windows", base)
        for path in ("Cargo.lock", "crates/audio/src/lib.rs", "crates/ui/Cargo.toml",
                     ".github/workflows/ci.yml", "unknown", "CHANGELOG.md"):
            self.assertEqual(ci.select("dev", ["README.md", path]), ci.FULL | {"docs"})
        self.assertEqual(ci.select("dev", []), ci.FULL)

    @patch("scripts.ci.subprocess.check_output", return_value=b"a\nb\n")
    def test_uncertain_history(self, git):
        self.assertEqual(ci.select("dev", ci.changes("a", "b")), ci.FULL)

    def test_only_production_push_omits_deferred_mac(self):
        required = ci.FULL - ci.MAC
        self.assertEqual(ci.suite("push", "linux-windows"), required)
        ci.gate(results(required), "linux-windows", "", "push")
        for event, profile in (("push", "all"), ("pull_request", "linux-windows"),
                               ("workflow_dispatch", "linux-windows")):
            self.assertEqual(ci.suite(event, profile), ci.FULL)
            with self.assertRaises(ValueError):
                ci.gate(results(required), profile, "main", event)
        for job in required:
            checks = results(required)
            checks[job]["result"] = "skipped"
            with self.assertRaises(ValueError):
                ci.gate(checks, "linux-windows", "", "push")

    def test_required_results(self):
        for profile, count in ci.PROFILES.items():
            self.assertEqual(len(release_targets(profile)), count)
            ci.gate(results(ci.FULL), profile, "main")
            for job in ci.FULL | {"select"}:
                checks = results(ci.FULL)
                for status in ("cancelled", "failure", "abandoned", "skipped", "unknown"):
                    checks[job]["result"] = status
                    if profile == "linux-windows" and job in ci.MAC and status in {
                        "failure", "cancelled", "abandoned"
                    }:
                        ci.gate(checks, profile, "main")
                    else:
                        with self.assertRaises(ValueError):
                            ci.gate(checks, profile, "main")
                del checks[job]
                with self.assertRaises((ValueError, KeyError)):
                    ci.gate(checks, profile, "main")

    def test_unassigned_apple_silicon_runner_warns_only_when_advisory(self):
        checks = results(ci.FULL)
        checks["macos_silicon_packages"]["result"] = "abandoned"
        with redirect_stdout(io.StringIO()) as log:
            ci.gate(checks, "linux-windows", "dev")
        self.assertIn("::warning::Optional macOS check macos_silicon_packages", log.getvalue())
        with self.assertRaises(ValueError):
            ci.gate(checks, "all", "dev")
        checks = results(ci.UI)
        checks["macos_silicon_packages"]["result"] = "abandoned"
        with self.assertRaises(ValueError):
            ci.gate(checks, "linux-windows", "dev")

    def test_invalid_plan(self):
        for jobs in (set(), {"unknown"}):
            with self.assertRaises(ValueError):
                ci.gate(results(jobs), "linux-windows", "dev")
        checks = results(ci.UI)
        checks["deb"]["result"] = "success"
        with self.assertRaises(ValueError):
            ci.gate(checks, "linux-windows", "dev")

    def test_workflow_tracks_policy(self):
        workflow = Path(".github/workflows/ci.yml").read_text()
        dependencies = workflow.split("  gate:\n", 1)[1].split("    if:", 1)[0]
        self.assertEqual({line[8:] for line in dependencies.splitlines() if line.startswith("      - ")}, ci.FULL | {"select"})
        for job in ci.FULL:
            self.assertIn(f"  {job}:\n    needs: select\n"
                          f"    if: contains(fromJSON(needs.select.outputs.jobs), '{job}')", workflow)
        self.assertNotIn("secrets.", workflow)


if __name__ == "__main__":
    unittest.main()
