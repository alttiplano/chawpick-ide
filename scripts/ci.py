"""Plan pull request checks and enforce the same policy at the merge gate."""

import json
import os
import subprocess
import sys
from pathlib import Path

CORE = {"format", "lint", "build", "test"}
WINDOWS_NATIVE = {"windows_x64", "windows_arm64"}
MAC_NATIVE = {"macos_intel", "macos_silicon"}
NATIVE = {"linux_x64", "linux_arm64"} | WINDOWS_NATIVE | MAC_NATIVE
APPIMAGE = {"appimage", "linux_arm64_packages"}
DEB = {"deb", "linux_arm64_packages"}
LINUX = APPIMAGE | DEB
WINDOWS = {"windows_x64_packages", "windows_arm64_packages"}
MAC = MAC_NATIVE | {"macos_intel_packages", "macos_silicon_packages"}
FULL = CORE | NATIVE | LINUX | WINDOWS | MAC
ARM = {"linux_arm64", "linux_arm64_packages", "windows_arm64", "windows_arm64_packages"}
PROFILES = {"linux-windows-x64": 3, "linux-windows": 6, "all": 8}
ADVISORY = {"linux-windows-x64": MAC | ARM, "linux-windows": MAC, "all": set()}


def rust_checks(path):
    if path.startswith("crates/brand/") or path == "apps/chawpick-ide/src/package.rs":
        return FULL

    # Packaged upgrade tests exercise paths that a regular workspace test cannot.
    if path in {"crates/update/src/restart.rs", "crates/update/src/rehearsal.rs"}:
        return CORE | LINUX
    if path.startswith("crates/update/src/appimage/") or path == "apps/chawpick-ide/src/appimage.rs":
        return CORE | APPIMAGE
    if path.startswith("crates/update/src/deb/") or path == "crates/update/src/bin/chawpick-deb.rs":
        return CORE | DEB
    if path == "crates/update/src/native/windows.rs" or path.startswith("crates/update/src/native/windows/"):
        return CORE | WINDOWS_NATIVE | WINDOWS
    if path == "crates/update/src/native/macos.rs":
        return CORE | MAC
    if path.startswith("crates/update/src/native/"):
        return CORE | WINDOWS_NATIVE | WINDOWS | MAC

    if path.endswith("/windows.rs"):
        return CORE | WINDOWS_NATIVE
    if path.endswith(("/macos.rs", "/unix.rs")):
        return CORE | MAC_NATIVE
    if path.startswith((
        "apps/chawpick-ide/", "crates/audio/", "crates/shared/window/", "crates/update/",
        "crates/ui/src/ide/title_bar/left/tools/radar/engine/",
    )) or path.endswith("/build.rs"):
        return CORE | NATIVE
    return CORE


def classify(path):
    if path == "CHANGELOG.md":
        return FULL  # Release notes are build inputs.
    if path.endswith(".md") and (
        "/" not in path or path.startswith(("public/docs/", "packaging/", "crates/", "assets/"))
    ):
        return {"docs"}
    if path in {"clippy.toml", "rustfmt.toml"}:
        return CORE
    if path in {"Cargo.toml", "Cargo.lock"} or (
        path.startswith(("crates/", "apps/")) and path.endswith("/Cargo.toml")
    ):
        return CORE | NATIVE
    if path.startswith(("crates/", "apps/")) and path.endswith(".rs"):
        return rust_checks(path)
    if path.startswith(("assets/audio/", "assets/fonts/", "assets/icons/", "assets/images/", "assets/logos/")):
        return CORE
    if path.startswith(("packaging/windows/", "scripts/windows/")) or path in {
        "scripts/tests/test_windows.py", "scripts/tests/integration/test-windows-installer.ps1"
    }:
        return WINDOWS
    if path.startswith(("packaging/macos/", "scripts/macos/")) or path == "scripts/tests/test_macos.py":
        return MAC
    if path in {
        "packaging/linux/nfpm.yaml", "scripts/linux/build-deb.sh", "scripts/tests/integration/test-deb.sh"
    }:
        return DEB
    if path in {
        "scripts/linux/build-appimage.sh", "scripts/tests/integration/test-appimage-window.sh",
        "scripts/linux/appimage_runtime.py", "scripts/tests/test_appimage_runtime.py"
    }:
        return APPIMAGE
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
    if jobs & CORE and not CORE <= jobs:
        raise ValueError("Incomplete workspace checks")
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
