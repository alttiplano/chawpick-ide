# Stable release contract

[targets.json](targets.json) defines the eight allowed package identities. Each
`(os, arch, format)` tuple identifies one installer. The table describes the
distribution plan. Release selects the three packages in `linux-windows-x64`.
ARM64 and macOS remain experimental. Their rehearsals cannot add files to Release.

## Pull request checks

[CI](../.github/workflows/ci.yml) runs the full suite on pull requests into
`main`. Manual runs check the selected profile. For pull requests into `dev`,
[the selector](../scripts/ci.py) combines the checks for all changed paths
since the merge base. A move covers both the old and new paths.

| Change into dev | Checks |
| --- | --- |
| Documentation only | Check changed Markdown in the selection job |
| Regular Rust source and bundled UI, font or audio assets | Format, Clippy, build and test the workspace on Linux x64 |
| Cargo manifests, lockfile, build scripts, desktop launcher, audio, window, radar engine or shared updater code | Linux checks plus native builds and tests on all six targets |
| Windows, macOS or Unix modules | Linux checks plus native checks for the affected platforms |
| Package-specific updater code | Linux checks and the affected package rehearsals on both CPUs, with native checks for Windows or macOS |
| Platform packaging scripts and templates | Affected formats on both CPUs |
| Release identity, app icon, changelog, CI policy, workflows, unknown paths or uncertain history | Full suite |

The selector evaluates the whole pull request on each update. A correction to
an editor test still includes the checks for any earlier dependency or installer
changes in that pull request.

Keep `gate` required in branch protection. It checks selection and each job
result, including skipped jobs. The default `linux-windows-x64` profile requires
Linux x64 DEB and AppImage and Windows x64 EXE. ARM64 and Mac targets are
experimental. Pull requests report experimental checks separately.
Pushes to `main` and combined manual rehearsals only run the selected profile.
The repository variable `CI_PROFILE` can override the automatic default.
Production requires successful push CI for the exact current main commit.

### Standalone installer checks

In Actions, run [CI / Linux](../.github/workflows/linux.yml),
[CI / Windows](../.github/workflows/windows.yml) or
[CI / macOS](../.github/workflows/macos.yml). Choose a branch and architecture.
Linux builds DEB and AppImage, Windows builds EXE and macOS builds ad hoc DMGs.
Choose `both` for both architectures of one OS. Each selected job must pass.
Download the one-day `rehearsal-*` artifact with its verification record.
These workflows also serve the central CI via local workflow calls. They do
not publish, access production secrets or replace the combined gate.

### Runner recovery

[Runner recovery](../.github/workflows/retry-ci.yml) can request one retry
after a failed CI run on an open same-repository PR or the current main push.
It checks for unassigned jobs with no steps and GitHub's hosted runner
allocation diagnostic. It retries those jobs and their dependents. A build
error, manual cancellation, stale commit or second failure gets no automatic
retry. Inspect any remaining failures before a manual rerun.

Only the recovery job gets Actions write permission. It runs the default
branch script without loading PR code, caches or artifacts. It never reruns
Release. During release selection, a confirmed shortage allows up to 12
polling intervals for recovery to start within the original CI wait limit.
Signing and publication still require successful checks.

Rust dependency caches use the runner OS, architecture, build profile,
compiler and dependency lockfile. Release signing and production builds
remain in a separate workflow without these caches. To compare cold and
warm runs, rerun the same successful PR workflow on the same commit.
Compare cache restores and build times for matching jobs, excluding queue time.

## Native builds

[CI / native](../.github/workflows/ci.yml) runs six native builds and separate packaging jobs in the full suite.
Each native build checks the runner CPU and Rust host, builds the locked workspace in
the development profile, checks the executable header, runs `--version` and
tests the workspace. Both Linux formats share one build per architecture.

Windows x64 and ARM64 use CPAL with WASAPI. Linux and macOS use miniaudio
and need libclang on ARM64 to generate the audio bindings.
A new push to a pull request cancels its superseded checks in CI.

The two [Windows installer jobs](windows/README.md) build and test per-user EXEs on
Windows x64 and ARM64. The Linux ARM64 job runs `scripts/linux/build-deb.sh` and `scripts/linux/build-appimage.sh`
on native Ubuntu ARM64, then opens the portable app under Xvfb. The same scripts
use x86_64/amd64 on Linux x64 and aarch64/arm64 on Linux ARM64. Cross builds
are unsupported. Both CPUs rehearse signed DEB and AppImage upgrades in CI.

The [macOS packaging jobs](macos/README.md) build separate Intel and Apple
Silicon disk images, then verify the copied application after ejecting the
image. The app signatures are ad hoc and valid for rehearsal only.

These jobs do not use production signing or publish anything. They use only the public
checkout. Outside Linux x64 the private voice catalogs are absent, so a passing
job does not verify voice installation. Desktop interaction, audio playback
and live updates require separate checks.

## Asset names

Use `{product}-{version}-{os}-{arch}.{extension}` with the machine name from
[app-brand](../crates/brand/src/lib.rs). Preserve case, including `.AppImage`.
The extension comes from the table and is absent from the signed fields as a
separate property. For example, tag `v0.1.0` uses version `0.1.0` and the
Windows ARM64 asset `chawpick-ide-0.1.0-windows-aarch64.exe`.

| Display | Manifest and filename | Debian | AppImage | Windows | macOS |
| --- | --- | --- | --- | --- | --- |
| x64 | `x86_64` | `amd64` | `x86_64` | x64 | Intel (`x86_64`) |
| ARM64 | `aarch64` | `arm64` | `aarch64` | ARM64 | Apple Silicon (`arm64`) |

Use the architecture of the installed application for updates. Preserve its
format even when two formats are available for the same CPU.

## Signed metadata

Every stable release promoted to GitHub Latest must keep both Linux x64
packages. The [release workflow](linux/RELEASE.md) produces `update.json` and
`update.json.sig` for v0.0.1. Schema 1 contains exactly those two packages.

The release tooling also generates `update-v2.json` and `update-v2.json.sig`.
It lists exactly the selected packages from the table, including both Linux x64
entries with identical filenames, sizes and digests across the two manifests.
Choose one profile explicitly when calling `rehearse_both(folder, version, profile)`.

| Profile | Packages | Contents |
| --- | --- | --- |
| `linux-x64` | 2 | Linux x64 DEB and AppImage |
| `linux-windows-x64` | 3 | Linux x64 DEB and AppImage plus Windows x64 EXE |
| `linux-windows` | 6 | Linux x64 and ARM64 in both formats, Windows x64 and ARM64 EXEs |
| `all` | 8 | All six above plus Intel and Apple Silicon DMGs |

Start with a fresh directory containing only the selected packages. The profile
is independent of the version and is never inferred from the directory contents.
Missing files, extra files and duplicate targets stop the rehearsal before signing.

Both schemas use the same fields and limits.

- Require exactly `schema` (integer 1 or 2 matching the requested file),
  `product` (`chawpick-ide`), `channel` (`stable`), `version`, `tag` and `packages`.
  Use three canonical unsigned decimal u64 components separated by dots.
  The tag is `v` followed by the version. Compare components numerically.
  Equal means current, older is invalid and any newer version can be offered.
- Each package has exactly `os`, `arch`, `format`, `filename`, `size` (integer
  bytes from 1 through 536870912) and `sha256` (64 lowercase hex digits).
  Reject unknown tuples, duplicates and filenames that differ from the
  generated basename. Array order has no meaning. If the installed tuple is
  missing, report unavailability and never substitute another package.
- Fetch each pair under
  `https://github.com/alttiplano/chawpick-ide/releases/latest/download/`.
  Limit each manifest to 65536 bytes. Verify its own 64-byte detached Ed25519
  signature over the exact bytes before parsing. Fail closed on invalid data.
- Derive the asset URL from
  `https://github.com/alttiplano/chawpick-ide/releases/download/{tag}/{filename}`.
  Check the downloaded size and SHA-256 before installation.

## Combined native rehearsal

In Actions, select **CI**, then **Run workflow** on the branch under review.
Choose `linux-windows-x64` for three official installers,
`linux-windows` for six or `all` for eight. A manual CI run
uses read-only repository permissions and requires no release keys or Apple
credentials. Regular PR and push checks do not transfer the installers.

The native jobs stage the exact workspace version after their package tests.
Linux ARM64 transfers both formats together. Each job uploads its own
`rehearsal-*` artifact with filenames, sizes, SHA-256 values and the commit.
These are downloadable CI artifacts with one-day retention in a public
repository. Do not include private catalogs, credentials or signing keys.

The gate downloads separate directories from the same run and checks the
exact file set against the profile. It checks DEB architecture and AppImage
runtime headers again. For EXEs and DMGs the native jobs check the installed
payload architecture. The gate compares the transferred bytes to their
recorded digests. It generates checksums and signs both manifests with a
disposable key. Both Rust readers verify the local offers, and the current
reader streams the packages through the download verifier. The job summary
reports checksums and the final verification result.

While the workspace is at 0.0.1 the test supplies a simulated installed
version of 0.0.0 to exercise discovery without renaming the installers.
This does not establish live upgrade, rollback, voice installation or
distribution signing support. There is no tag, release or production update.

## Offline compatibility rehearsal

From the workspace root, run the following with Python 3.11+ and OpenSSL 3.

```sh
cargo test --locked -p app-update manifest::tests::openssl_joint_rehearsal -- --ignored --exact
```

The test stages each profile in its own temporary directory with distinct placeholder files.
Python checks that both manifests describe the same Linux x64 packages, then
signs each manifest separately with one disposable key. The original v0.0.1
reader verifies schema 1. The schema 2 reader checks all eight requests,
rejects disabled targets and downloads enabled files from a local test source. Both readers must agree on
the version, release notes URL, package URL, size and SHA-256 for each Linux
x64 format. The test covers the x64 pair and the three-package set for 0.0.2,
the three-package upgrade to 0.0.3, both six- and eight-package transitions
from 0.0.1 to 0.0.2 and 0.0.2 to 0.0.3, and upgrades from 0.0.1, 0.0.2 and 0.0.3
to 0.1.0 with either six or eight packages. It checks that
the installed version no longer offers itself.

New packaged clients require schema 2. The published v0.0.1 reader still
requires schema 1. Set `RELEASE_PROFILE` consistently for metadata, signing
and verification when testing the full set. The Release workflow retains
its existing Linux x64 package selection. Manual CI with profile `all`
exercises eight installers with a disposable key and publishes nothing.
