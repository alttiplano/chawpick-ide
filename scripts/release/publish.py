"""Select a main release, sign on an isolated runner and publish verified assets."""

import argparse
import filecmp
import hashlib
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import time
import tomllib

from scripts.retry_ci import unassigned_jobs
from scripts.release.release import require, validate_ci, validate_version
from scripts.release.release_assets import (MANIFEST_V2, PAIRS, SUMS, brand, checked_manifests,
                                            openssl, release_body, stable)

KEYS = Path("crates/update/src/trusted-keys.bin")
FIRST = "0.0.1"


def trusted_keys():
    data = KEYS.read_bytes()
    require(data and len(data) % 32 == 0, "Provision reviewed Ed25519 public keys first")
    return [data[i:i + 32] for i in range(0, len(data), 32)]


def import_public(path):
    # Accept only a public PEM. OpenSSL normalizes it to SubjectPublicKeyInfo.
    public = openssl("pkey", "-pubin", "-in", path, "-pubout", "-outform", "DER")
    require(len(public) == 44 and public[:12] == bytes.fromhex("302a300506032b6570032100"),
            "Expected an Ed25519 public key")
    data = KEYS.read_bytes()
    require(not data or public[12:] not in trusted_keys(), "Key already provisioned")
    print("Public DER SHA-256:", hashlib.sha256(public).hexdigest())
    KEYS.write_bytes(data + public[12:])


def sign(folder, version, pem, *, profile="linux-x64"):
    require(pem, "Missing release environment signing key")
    checked_manifests(folder, version, profile=profile)
    # Pass the secret only on stdin. Never put it in arguments or an artifact.
    def run(*args):
        return subprocess.run(["openssl", *args], input=pem, stdout=subprocess.PIPE,
                              stderr=subprocess.DEVNULL, check=True).stdout

    public = run("pkey", "-passin", "pass:", "-pubout", "-outform", "DER")
    require(len(public) == 44 and public[12:] in trusted_keys(), "Signer not trusted by desktop")
    for name, signature in PAIRS:
        data = run("pkeyutl", "-sign", "-rawin", "-inkey", "/dev/stdin", "-passin", "pass:",
                   "-in", folder / name)
        (folder / signature).write_bytes(data)
    checked_manifests(folder, version, public, profile=profile)
    return public.hex()


def gh(*args):
    return subprocess.check_output(["gh", *args], text=True)


def api(path):
    return json.loads(gh("api", "repos/" + brand("GITHUB_REPO") + "/" + path))


def check_main(sha):
    require(os.environ["GITHUB_REPOSITORY"] == brand("GITHUB_REPO") and
            os.environ["GITHUB_REF"] == "refs/heads/main", "Only the official main can publish")
    head = subprocess.check_output(["git", "rev-parse", "HEAD"], text=True).strip()
    require(head == sha == api("git/ref/heads/main")["object"]["sha"], "Stale main commit")


def check_history(version, releases):
    candidate = stable(version)
    tag = "v" + version
    published = []
    for release in releases:
        name = release["tag_name"]
        if release["draft"] or release["prerelease"]:
            require(name != tag, "Tag reserved by a draft or prerelease")
        elif name.startswith("v"):
            published.append(stable(name[1:]))
    if not published:
        require(version == FIRST, "The first stable release must be v0.0.1")
        return True
    latest = max(published)
    require(candidate >= latest, "Refusing a downgrade from the highest stable release")
    return candidate > latest


def check_remote(version):
    pages = json.loads(gh("api", "--paginate", "--slurp",
                          "repos/" + brand("GITHUB_REPO") + "/releases?per_page=100"))
    if not check_history(version, (item for page in pages for item in page)):
        return False
    tag = "v" + version
    refs = api("git/matching-refs/tags/" + tag)
    require(all(r["ref"] != "refs/tags/" + tag for r in refs), "Tag already exists")
    return True


def check_ci(sha, wait=False):
    retry_deadline = {}
    for attempt in range(181 if wait else 1):
        runs = api(f"actions/workflows/ci.yml/runs?branch=main&event=push&head_sha={sha}")["workflow_runs"]
        runs = [r for r in runs if r["head_sha"] == sha and r["event"] == "push"
                and r["head_branch"] == "main"]
        latest = max(runs, key=lambda r: r["id"], default=None)
        if latest and latest["status"] == "completed":
            # Allow up to three minutes for runner recovery to start, within the existing timeout.
            run_id = latest["id"]
            first_failure = wait and latest["conclusion"] == "failure" and latest.get("run_attempt") == 1
            if first_failure and run_id not in retry_deadline and unassigned_jobs(api, run_id):
                retry_deadline[run_id] = attempt + 12
            if not first_failure or attempt >= retry_deadline.get(run_id, 0):
                validate_ci(sha, sha, runs)
                return
        require(wait and attempt < 180, "Main CI has not completed successfully")
        time.sleep(15)


def select(sha):
    version = tomllib.loads(Path("Cargo.toml").read_text())["workspace"]["package"]["version"]
    check_main(sha)
    if not check_remote(version):
        return
    validate_version(Path.cwd(), "v" + version)
    trusted_keys()
    check_ci(sha, wait=True)
    check_main(sha)
    print(version)


def publish(folder, version, sha, *, profile="linux-x64"):
    tag = "v" + version
    validate_version(Path.cwd(), tag)
    public = bytes.fromhex(os.environ["SIGNER_PUBLIC"])
    require(len(public) == 44 and public[12:] in trusted_keys(), "Unknown production signer")
    manifest = json.loads(checked_manifests(folder, version, public, profile=profile)[MANIFEST_V2])
    names = {p["filename"] for p in manifest["packages"]}
    names.add(SUMS)
    for pair in PAIRS:
        names.update(pair)
    require({p.name for p in folder.iterdir()} == names, "Unexpected release files")
    check_main(sha)
    check_ci(sha)
    if not check_remote(version):
        print("Version published during build. Skipping.")
        return
    repo = brand("GITHUB_REPO")
    with tempfile.TemporaryDirectory() as tmp:
        notes = Path(tmp) / "notes.md"
        notes.write_text(release_body(manifest))
        gh("release", "create", tag, "--repo", repo, "--draft", "--target", sha,
           "--title", brand("DISPLAY_NAME") + " " + tag, "--notes-file", notes, *(folder / n for n in sorted(names)))
        draft = gh("release", "view", tag, "--repo", repo, "--json", "isDraft,targetCommitish")
        require(json.loads(draft) == dict(isDraft=True, targetCommitish=sha), "Unexpected draft")
        remote = Path(tmp) / "download"
        gh("release", "download", tag, "--repo", repo, "--dir", remote)
        require({p.name for p in remote.iterdir()} == names and
                all(filecmp.cmp(folder / n, remote / n, shallow=False) for n in names),
                "Draft assets differ from verified files")
        check_main(sha)
        check_ci(sha)
        print(gh("release", "edit", tag, "--repo", repo, "--draft=false", "--latest"))


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("step", choices=["import-public", "select", "sign", "publish"])
    parser.add_argument("path", nargs="?", type=Path)
    args = parser.parse_args()
    if args.step == "import-public":
        require(args.path, "Specify a public PEM")
        import_public(args.path)
        return
    require(os.environ["GITHUB_EVENT_NAME"] == "push" and os.environ["GITHUB_REF"] == "refs/heads/main",
            "Production requires a push to main")
    sha = os.environ["GITHUB_SHA"]
    profile = os.environ.get("RELEASE_PROFILE", "linux-x64")
    if args.step == "select":
        select(sha)
    elif args.step == "sign":
        pem = os.environ.pop("RELEASE_SIGNING_KEY", "").encode()
        print(sign(args.path, os.environ["VERSION"], pem, profile=profile))
    else:
        publish(args.path, os.environ["VERSION"], sha, profile=profile)


if __name__ == "__main__":
    try:
        main()
    except (ValueError, OSError, subprocess.CalledProcessError) as error:
        sys.exit(f"Release failed: {error}")
