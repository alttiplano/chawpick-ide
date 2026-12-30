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

    def test_dev_core_checks_cover_the_workspace(self):
        paths = [
            "crates/ui/src/ide/workspace/code_editor/tests/mod.rs",
            "crates/ui/src/ide/title_bar/left/tools/mod.rs",
            "crates/ui/src/ide/title_bar/left/tools/radar/mod.rs",
            "crates/ui/src/ide/title_bar/left/tools/settings/src/lib.rs",
            "crates/features/development/editor/src/document/mod.rs",
            "crates/features/development/project/src/session.rs",
            "crates/shared/design/src/theme/syntax/mod.rs",
            "crates/i18n/src/catalog/es.rs",
            "crates/preferences/src/preferences.rs",
            "assets/icons/layout/panels/explorer/new-file.svg",
            "assets/fonts/code/SpaceAtún-Regular.ttf",
            "clippy.toml",
            "rustfmt.toml",
        ]
        expected = {"format", "lint", "build", "test"}
        self.assertEqual(ci.select("dev", paths), expected)
        self.assertEqual(ci.select("dev", paths + ["README.md"]), expected | {"docs"})
        for path in paths:
            with self.subTest(path=path):
                self.assertEqual(ci.select("dev", [path]), expected)
        for profile in ci.PROFILES:
            ci.gate(results(expected), profile, "dev")
            for job in expected:
                checks = results(expected)
                checks[job]["result"] = "failure"
                with self.assertRaises(ValueError):
                    ci.gate(checks, profile, "dev")

    def test_dev_native_checks_do_not_require_installers(self):
        for path, native in [
            ("Cargo.toml", ci.NATIVE),
            ("Cargo.lock", ci.NATIVE),
            ("crates/ui/Cargo.toml", ci.NATIVE),
            ("apps/chawpick-ide/Cargo.toml", ci.NATIVE),
            ("apps/chawpick-ide/src/main.rs", ci.NATIVE),
            ("crates/voice/build.rs", ci.NATIVE),
            ("crates/audio/src/output.rs", ci.NATIVE),
            ("crates/shared/window/src/lib.rs", ci.NATIVE),
            ("crates/ui/src/ide/title_bar/left/tools/radar/engine/src/lib.rs", ci.NATIVE),
            ("crates/features/development/project/src/operations/windows.rs", {"windows_x64", "windows_arm64"}),
            ("crates/features/development/project/src/operations/unix.rs", {"macos_intel", "macos_silicon"}),
        ]:
            with self.subTest(path=path):
                jobs = ci.select("dev", [path])
                self.assertEqual(jobs, ci.CORE | native)
                self.assertTrue(jobs.isdisjoint({"appimage", "deb"}))
                self.assertFalse(any(job.endswith("_packages") for job in jobs))
                ci.gate(results(jobs), "all", "dev")

    def test_dev_docs_and_packages(self):
        for path, expected in [
            ("README.md", {"docs"}),
            ("crates/ui/src/ide/workspace/editing.md", {"docs"}),
            ("crates/update/src/restart.rs", ci.CORE | ci.LINUX),
            ("crates/update/src/appimage/mod.rs", ci.CORE | {"appimage", "linux_arm64_packages"}),
            ("apps/chawpick-ide/src/appimage.rs", ci.CORE | {"appimage", "linux_arm64_packages"}),
            ("crates/update/src/bin/chawpick-deb.rs", ci.CORE | {"deb", "linux_arm64_packages"}),
            ("crates/update/src/deb/helper.rs", ci.CORE | {"deb", "linux_arm64_packages"}),
            ("crates/update/src/native/windows/recovery.rs", ci.CORE | ci.WINDOWS_NATIVE | ci.WINDOWS),
            ("crates/update/src/native/macos.rs", ci.CORE | ci.MAC),
            ("crates/update/src/native/mod.rs", ci.CORE | ci.WINDOWS_NATIVE | ci.WINDOWS | ci.MAC),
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
        self.assertEqual(ci.select("dev", paths), ci.CORE | ci.WINDOWS | {"docs"})

    def test_full(self):
        for base in ("main", "", "other"):
            self.assertEqual(ci.select(base, ["README.md"]), ci.FULL)
            self.assertEqual(ci.select(base, ["crates/ui/src/lib.rs"]), ci.FULL)
            with self.assertRaises(ValueError):
                ci.gate(results(ci.CORE), "linux-windows", base)
        for path in ("crates/brand/src/lib.rs", "apps/chawpick-ide/src/package.rs",
                     "assets/app-icon/app-icon.png", "crates/update/src/trusted-keys.bin",
                     ".github/workflows/ci.yml", "scripts/ci.py", "unknown", "CHANGELOG.md"):
            self.assertEqual(ci.select("dev", ["README.md", path]), ci.FULL | {"docs"})
        self.assertEqual(ci.select("dev", []), ci.FULL)

    @patch("scripts.ci.subprocess.check_output", return_value=b"a\nb\n")
    def test_uncertain_history(self, git):
        self.assertEqual(ci.select("dev", ci.changes("a", "b")), ci.FULL)

    def test_combined_runs_select_exact_package_sets(self):
        from scripts.release.rehearsal import PRODUCERS, layout

        for profile, count in ci.PROFILES.items():
            expected = set(layout("0.0.2", profile))
            for event in ("push", "workflow_dispatch"):
                jobs = ci.suite(event, profile)
                self.assertEqual(jobs & PRODUCERS.keys(), expected)
                self.assertEqual(sum(len(PRODUCERS[j][2]) for j in expected), count)
                self.assertTrue(ci.CORE | {"linux_x64", "windows_x64"} <= jobs)
                ci.gate(results(jobs), profile, "", event)
                for job in jobs:
                    checks = results(jobs)
                    checks[job]["result"] = "skipped"
                    with self.assertRaises(ValueError):
                        ci.gate(checks, profile, "", event)
                if jobs != ci.FULL:
                    with self.assertRaises(ValueError):
                        ci.gate(results(ci.FULL), profile, "", event)
            self.assertEqual(ci.suite("pull_request", profile), ci.FULL)

    def test_standalone_workflows_share_the_same_package_jobs(self):
        from scripts.release.rehearsal import PRODUCERS

        root = Path(".github/workflows")
        central = (root / "ci.yml").read_text()
        for job, (system, cpu, _) in PRODUCERS.items():
            source = (root / f"{system}.yml").read_text()
            arch = ("intel" if cpu == "x86_64" else "apple-silicon") if system == "macos" else (
                "x64" if cpu == "x86_64" else "arm64")
            self.assertIn(f"uses: ./.github/workflows/{system}.yml\n    with:\n      package: {job}\n", central)
            self.assertIn(f"  {job}:\n    if: inputs.package == '{job}'", source)
            self.assertIn(f"inputs.architecture == '{arch}'", source.split(f"\n  {job}:\n")[1].splitlines()[0])
            for marker in ("workflow_dispatch:", "workflow_call:", "contents: read", "rehearsal stage"):
                self.assertIn(marker, source)
            for marker in ("secrets.", "contents: write", "scripts.release.publish"):
                self.assertNotIn(marker, source)

    def test_required_results(self):
        for profile, count in ci.PROFILES.items():
            self.assertEqual(len(release_targets(profile)), count)
            ci.gate(results(ci.FULL), profile, "main")
            for job in ci.FULL | {"select"}:
                checks = results(ci.FULL)
                for status in ("cancelled", "failure", "abandoned", "skipped", "unknown"):
                    checks[job]["result"] = status
                    if job in ci.ADVISORY[profile] and status in {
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
        self.assertIn("::warning::Optional platform check macos_silicon_packages", log.getvalue())
        with self.assertRaises(ValueError):
            ci.gate(checks, "all", "dev")
        checks = results(ci.CORE)
        checks["macos_silicon_packages"]["result"] = "abandoned"
        with self.assertRaises(ValueError):
            ci.gate(checks, "linux-windows", "dev")

    def test_invalid_plan(self):
        for jobs in (set(), {"unknown"}, ci.CORE - {"test"}, {"docs", "lint"}):
            with self.assertRaises(ValueError):
                ci.gate(results(jobs), "linux-windows", "dev")
        checks = results(ci.CORE)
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
