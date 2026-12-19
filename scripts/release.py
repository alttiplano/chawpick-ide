import argparse
import json
import re
import subprocess
import sys
import tomllib
from pathlib import Path


def require(condition, message):
    if not condition:
        raise ValueError(message)


def validate_version(root, tag):
    version = tomllib.loads((root / "Cargo.toml").read_text())["workspace"]["package"]["version"]
    require(re.fullmatch(r"[0-9]+\.[0-9]+\.[0-9]+", version), "Expected a stable workspace version")
    require(tag == f"v{version}", f"Expected tag v{version}")
    locked = tomllib.loads((root / "Cargo.lock").read_text())["package"]
    versions = [p["version"] for p in locked if p["name"] == "chawpick-ide" and "source" not in p]
    require(versions == [version], "Cargo.lock does not match the desktop version")
    release_notes(root, version)
    return version


def release_notes(root, version):
    changelog = (root / "CHANGELOG.md").read_text()
    heading = rf"^## \[{re.escape(version)}\] - \d{{4}}-\d{{2}}-\d{{2}}[ \t]*$"
    parts = re.split(heading, changelog, flags=re.M)
    require(len(parts) == 2, f"Expected one changelog entry for {version}")
    notes = re.split(r"^## |^---$", parts[1], maxsplit=1, flags=re.M)[0]
    require(any(line.strip() and not line.startswith("#") for line in notes.splitlines()),
            f"Missing release notes for {version}")
    return notes.strip() + "\n"


def validate_ci(sha, head, runs):
    require(re.fullmatch("[0-9a-f]{40}", sha) and head == sha, "Checkout does not match selected commit")
    candidates = [r for r in runs if r["head_sha"] == sha and r["event"] in ("push", "pull_request")]
    require(candidates, "No CI run for the selected commit")
    latest = max(candidates, key=lambda r: r["id"])
    require(latest["status"] == "completed" and latest["conclusion"] == "success",
            "Latest CI run for the selected commit must have passed")


def artifact(target, version, package):
    extension = {"appimage": "AppImage", "deb": "deb"}[package]
    path = target / package / f"chawpick-ide-{version}-linux-x86_64.{extension}"
    require(path.is_file() and not path.is_symlink() and path.stat().st_size > 0,
            f"Missing or empty release artifact: {path}")
    return path


def main():
    parser = argparse.ArgumentParser()
    commands = parser.add_subparsers(dest="command", required=True)
    validate = commands.add_parser("validate")
    validate.add_argument("tag")
    validate.add_argument("sha")
    check = commands.add_parser("artifact")
    check.add_argument("package", choices=["appimage", "deb"])
    check.add_argument("version")
    args = parser.parse_args()
    if args.command == "validate":
        head = subprocess.check_output(["git", "rev-parse", "HEAD"], text=True).strip()
        validate_ci(args.sha, head, json.load(sys.stdin)["workflow_runs"])
        print(validate_version(Path.cwd(), args.tag))
    else:
        print(artifact(Path("target"), args.version, args.package))


if __name__ == "__main__":
    try:
        main()
    except ValueError as error:
        sys.exit(str(error))
