# Linux packages

Build on the target Linux system using a matching GNU Rust toolchain and
Python 3.11+. Leave `CARGO_BUILD_TARGET` unset. The packaging scripts check
the ELF machine before staging the IDE and DEB helper.

| Native host and filename | Debian architecture | AppImage runtime |
| --- | --- | --- |
| x86_64 | amd64 | runtime-x86_64 |
| aarch64 | arm64 | runtime-aarch64 |

ARM64 requires libclang for audio bindings. ARM64 packages are for validation
only. The updater and signed upgrade rehearsals below still target x64.

## Debian package

With the matching Debian toolchain, run `scripts/linux/build-deb.sh`
from the workspace root. Build tools include Rust, jq, dpkg-dev, gettext-base,
desktop-file-utils and nFPM (CI uses v2.48.0). Building requires no root access.
The script checks the metadata and extracted files before placing the package in
`target/deb/`. The desktop entry starts the installed binary in `/usr/bin`.

`dpkg-shlibdeps` derives minimum library versions from the release binary.
The Debian overrides in [nfpm.yaml](nfpm.yaml) also list dynamically loaded
desktop libraries. Building on a newer system can raise the minimum glibc version.

The DEB includes a separate, non-setuid installer in
`/usr/lib/chawpick-ide/chawpick-deb`. Updates need pkexec, a desktop Polkit
authentication agent and APT. The IDE stays unprivileged. The installer only
upgrades the installed package from a signed local copy. New dependencies must
already be satisfied. Production updates remain disabled without trusted keys.

The disposable Ubuntu 24.04 CI runner installs the package, launches the desktop
entry under Xvfb and checks the running executable. The packaged installer must
reject the rehearsal key. A separately compiled test installer trusts only that
temporary public key. It rejects truncated and altered requests, reports a busy
package manager while the runner holds the APT frontend lock, then upgrades to
the next patch version after the lock is released. The runner uses sudo in place
of interactive Polkit. The previous client waits for the installed replacement
to confirm a usable frame. Checksums verify that sample preferences and voice
files survive rejection, upgrade and package removal.

## AppImage

From the workspace root, run `scripts/linux/build-appimage.sh`.
Use the workspace Rust toolchain, jq, Python 3.11+, binutils, desktop-file-utils and squashfs-tools.
The build reads the workspace version and brand, then downloads the matching static
[Type 2 runtime](https://github.com/AppImage/type2-runtime/releases/tag/continuous).
The script verifies GitHub's asset digest, the Type 2 marker and the ELF machine.
The continuous release can change between builds.

CI and Release use the automatic read-only GitHub token for the initial metadata
request. Local builds work without a token. The download log distinguishes
metadata from the runtime file. Each request has up to three attempts, with
a maximum wait of 120 seconds per retry. A 403 without rate-limit evidence
stops immediately. Run `python3 -B -m scripts.tests.test_appimage_runtime` offline
to check retry behavior and rejection of corrupted downloads.

The executable appears in `target/appimage/`. Only this build sets the
`CHAWPICK_PACKAGE=appimage` marker. Use `--version` on the executable to inspect it.
The marker alone cannot establish how the application was launched.
For offline checks with cached Cargo dependencies, run
`scripts/linux/build-appimage.sh --payload-only`. This produces a SquashFS filesystem
without the executable runtime.

### Desktop requirements

On X11 the window backend loads `libxkbcommon-x11.so.0` at runtime
(`libxkbcommon-x11-0` on Ubuntu 24.04). The host provides this library.
Neither `ldd` on the IDE nor `--version` exercises that dependency, so CI
also opens the graphical window.

### Updating an AppImage

Full-image replacement requires a signed release, a trusted key in the client
and a live read-only FUSE mount. Extraction mode is for smoke tests. Keep the
AppImage in a directory you own, with write access limited to you. The file
must be a regular executable you own and can write, with no additional hard
links or special permission bits. The installer needs room for the entire new
image on the same filesystem. It never requests system privileges.

The old version remains beside the launcher as a hidden
`.chawpick-swap-*.AppImage` after an exchange. Keep that copy until the new
version has launched successfully. An interrupted transfer may leave an
incomplete staging file. The client only restores the exact backup it recorded.

### Verification

The script validates the desktop entry, checks linked libraries and runs the
extracted launcher in a temporary path containing spaces. The full build also
runs the assembled image with `APPIMAGE_EXTRACT_AND_RUN=1`. CI uses the same
mode to check for a visible window under Xvfb on Ubuntu 24.04. CI also builds a
second patch version in a disposable workspace. It verifies the signed offer,
checks the original path before and after replacement, opens the second window
and injects a failed launch to exercise one rollback. The test uses a temporary
directory and bypasses live mount discovery. Extraction cannot confirm a native
FUSE restart.

On clean Arch Linux and Fedora desktops, copy the image to a writable folder
with spaces outside the checkout. Record the OS version, X11 or Wayland session,
availability of /dev/fuse, executable permissions and any extra libraries needed.
Check the initial permissions before using `chmod +x` if the download lost them.
Run the image normally, inspect its version, then verify the window and dock
icon. Check that a desktop launcher points to the image and works with the
checkout unavailable. Record extraction-mode results separately from FUSE runs.

## Isolated upgrade rehearsal

The two package jobs each call [rehearse.py](../../scripts/linux/rehearse.py)
with their own real second build. The other manifest entry contains inert bytes.
The test-only Rust source serves exactly the metadata URLs and the expected
versioned package URL from local files. It rejects cross-format requests and
counts package reads. Each job checks for zero reads before acceptance and one
afterward. The DEB request comes from the client’s verified file. The packages
retain their normal trust configuration. No repository release or tag is needed.

Review the two job summaries separately. Each records the OS, architecture and
versions tested. Before distribution, use disposable Arch Linux and Fedora
desktops for AppImage and Debian, Ubuntu and Zorin OS desktops for DEB. Record
the exact OS version, session type, package versions and result for each run.

- Use an isolated test release and accounts. Check that deferral keeps the offer,
  two windows cannot install twice and an interrupted transfer can be retried.
- Check the native FUSE launcher or the graphical Polkit prompt. Cancel the
  prompt once and verify that the original window remains usable.
- Confirm one launch of the new version and one success notice. Reopen again
  and check that the notice does not repeat. Verify saved and temporary sign-in,
  onboarding, preferences and installed voices with real profiles.
- Test a failed launch separately. Check AppImage recovery or inspect the
  installed DEB state before retrying. Keep unverified packages off the website.

## Release dry run

Once [Release](../../.github/workflows/release.yml) is on the default branch,
open **Actions → Release → Run workflow**. Manual runs are always rehearsals. Choose a ref containing the workflow
and a successful CI run for its current commit. Enter the proposed stable tag,
for example `v0.0.1` for workspace version `0.0.1`. Check the commit SHA in the
run summary. A new commit requires its own successful CI run.

The dry run checks the version, lockfile and dated changelog entry, then
builds the unmarked binary and both marked packages from that SHA. It uses
read-only repository permissions and creates no Git tag or GitHub release.
The final `TEST-ONLY-draft-<sha>` artifact expires after three days. It contains
review notes, the disposable public key and exactly five files under `assets/`.
Do not publish this rehearsal. After extracting the AppImage from the archive,
restore its executable bit if necessary.

Run `python3 -B -m unittest discover -s scripts -p 'test_*.py'` from the workspace
root with Python 3.11+, OpenSSL 3 and GNU coreutils. Tests use synthetic packages
and generate fresh keys. See [release signing](RELEASE.md) for the trust boundary.
