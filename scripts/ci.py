"""Plan pull request checks and enforce the same policy at the merge gate."""

import json
import os
import subprocess
import sys
from pathlib import Path

UI = {"format", "lint", "build", "test"}
LINUX = {"appimage", "deb", "linux_arm64_packages"}
WINDOWS = {"windows_x64_packages", "windows_arm64_packages"}
MAC = {"macos_intel", "macos_silicon", "macos_intel_packages", "macos_silicon_packages"}
FULL = UI | LINUX | WINDOWS | MAC | {"linux_x64", "linux_arm64", "windows_x64", "windows_arm64"}
ARM = {"linux_arm64", "linux_arm64_packages", "windows_arm64", "windows_arm64_packages"}
PROFILES = {"linux-windows-x64": 3, "linux-windows": 6, "all": 8}
ADVISORY = {"linux-windows-x64": MAC | ARM, "linux-windows": MAC, "all": set()}


def classify(path):
    if path == "CHANGELOG.md":
        return FULL  # Release notes are build inputs.
    if path.endswith(".md") and ("/" not in path or path.startswith(("public/docs/", "packaging/"))):
        return {"docs"}
    # Workspace crates nested under the title bar still need platform checks.
    if path.startswith((
        "crates/ui/src/ide/title_bar/left/tools/settings/",
        "crates/ui/src/ide/title_bar/left/tools/radar/engine/",
    )):
        return FULL
    if path.startswith("crates/ui/src/") and path.endswith(".rs"):
        return UI
    if path.startswith(("packaging/windows/", "scripts/windows/")) or path in {
        "scripts/tests/test_windows.py", "scripts/tests/integration/test-windows-installer.ps1"
    }:
        return WINDOWS
    if path.startswith(("packaging/macos/", "scripts/macos/")) or path == "scripts/tests/test_macos.py":
        return MAC
    if path in {
        "packaging/linux/nfpm.yaml", "scripts/linux/build-deb.sh", "scripts/tests/integration/test-deb.sh"
    }:
        return {"deb", "linux_arm64_packages"}
    if path in {
        "scripts/linux/build-appimage.sh", "scripts/tests/integration/test-appimage-window.sh",
        "scripts/linux/appimage_runtime.py", "scripts/tests/test_appimage_runtime.py"
    }:
        return {"appimage", "linux_arm64_packages"}
    if path.startswith(("packaging/linux/", "scripts/linux/")):
        return LINUX
    return FULL


def select(base, paths):
    if base != "dev" or not paths:
        return FULL
    jobs = set()
    for path in paths:
        jobs.update(classify(path))
    return jobs


def changes(base, head):
    # Treat moves as deletion + addition so both owners are covered.
    try:
        roots = subprocess.check_output(["git", "merge-base", "--all", base, head]).splitlines()
        if len(roots) == 1:
            raw = subprocess.check_output(["git", "diff", "--no-renames", "--name-only",
                                           "-z", roots[0].decode(), head, "--"])
            return [p.decode() for p in raw.split(b"\0") if p]
    except (subprocess.CalledProcessError, UnicodeError):
        pass
    print("Uncertain PR diff, running all checks.")
    return []


def suite(event, profile):
    # PRs exercise experimental targets. Combined runs require exactly their chosen set.
    return FULL if event == "pull_request" else FULL - ADVISORY[profile]


def plan():
    from scripts.release.release_assets import release_targets

    profile = os.environ["PROFILE"]
    if len(release_targets(profile)) != PROFILES[profile]:
        raise ValueError("Incomplete CI profile")
    base = os.environ["BASE"]
    paths = changes(os.environ["BASE_SHA"], os.environ["HEAD_SHA"]) if base == "dev" else []
    jobs = select(base, paths) if base == "dev" else suite(os.environ["GITHUB_EVENT_NAME"], profile)
    if "docs" in jobs:
        for name in paths:
            if classify(name) == {"docs"}:
                path = Path(name)
                if path.is_symlink():
                    raise ValueError("Unexpected documentation link")
                if path.exists():
                    lines = path.read_text(encoding="utf-8").splitlines()
                    if not any(line.strip() for line in lines) or any(
                        line.startswith(("<<<<<<< ", ">>>>>>> ")) for line in lines
                    ):
                        raise ValueError(f"Empty or conflicted document {name!r}")
        print("Checked changed Markdown documents.")
    print(f"{profile} ({PROFILES[profile]} packages), selected {sorted(jobs)}")
    with open(os.environ["GITHUB_OUTPUT"], "a") as output:
        print("jobs=" + json.dumps(sorted(jobs)), file=output)


def gate(needs, profile, base, event="pull_request"):
    selection = needs["select"]
    if selection["result"] != "success" or profile not in PROFILES:
        raise ValueError("Invalid CI selection")
    jobs = set(json.loads(selection["outputs"]["jobs"]))
    if not jobs or not jobs <= FULL | {"docs"} or (base != "dev" and jobs != suite(event, profile)):
        raise ValueError("Incomplete CI selection")
    if set(needs) != FULL | {"select"}:
        raise ValueError("Unexpected or missing gate dependencies")
    failed = []
    for job in sorted(FULL):
        result = needs[job]["result"]
        expected = "success" if job in jobs else "skipped"
        deferred = event == "pull_request" and job in ADVISORY[profile] and job in jobs
        print(f"{job} = {result}" + (" (advisory)" if deferred else ""))
        # A hosted runner that never accepted the job can yield "abandoned" in needs.
        if deferred and result in {"failure", "cancelled", "abandoned"}:
            print(f"::warning::Optional platform check {job} ended with {result}. Verification incomplete.")
        elif result != expected:
            failed.append(job)
    if failed:
        raise ValueError(f"Unexpected CI results for {failed}")


if __name__ == "__main__":
    if sys.argv[1] == "select":
        plan()
    elif sys.argv[1] == "gate":
        gate(json.loads(os.environ["CHECKS"]), os.environ["PROFILE"], os.environ["BASE"],
             os.environ["GITHUB_EVENT_NAME"])
    else:
        raise SystemExit("Expected select or gate")
