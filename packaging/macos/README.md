# macOS rehearsal packages

The [packaging script](../../scripts/build_macos.py) builds one native
`Chawpick IDE.app` and a compressed disk image for the current Mac. Both
architectures use `com.chawpick.ide`. Keep this identifier stable across
versions and check it against the owner's Apple account before distribution.
The settings directory still uses the existing machine name.

Use Python 3, the native stable Rust toolchain and Xcode command line tools.
Run from the repository root without setting `CARGO_BUILD_TARGET`.

| Mac | Command | Image in `target/macos/rehearsal/` |
| --- | --- | --- |
| Intel | `python3 -B scripts/build_macos.py x86_64` | `chawpick-ide-{version}-macos-x86_64.dmg` |
| Apple Silicon | `python3 -B scripts/build_macos.py aarch64` | `chawpick-ide-{version}-macos-aarch64.dmg` |

Apple Silicon builds use libclang for miniaudio. If necessary, set
`LIBCLANG_PATH` to the Xcode toolchain's lib directory as in
[CI / native](../../.github/workflows/native.yml). CI uses macOS 15 on both
CPUs. This test baseline does not establish the minimum supported OS.

## What CI verifies

The script takes the name and version from the workspace, creates
`Contents/Info.plist`, stages the binary under `Contents/MacOS` and converts
the existing SVG renders into an ICNS file with iconutil. It signs the
bundle ad hoc. The volume contains the app and a link to /Applications.

The job checks the Mach-O CPU, linked library paths, metadata, icon, signature
and `--version` output. It verifies the image, mounts it read-only, copies
the app with ditto to a temporary installation folder, detaches the image
and repeats the app checks. Nothing is installed in the runner's real
/Applications directory. The current application is self-contained apart
from system libraries. Review and sign nested code explicitly before adding
any third-party frameworks.

The PR jobs do not use an Apple account, private catalogs or release secrets.
They do not exercise Gatekeeper, GUI interaction, audio playback or updates.
Never publish these rehearsal images.

## Before enabling both downloads

1. Obtain explicit owner approval. Keep Linux and Windows release jobs
   independent of all Apple credentials, tooling and service availability.
2. Use a separate protected signing environment with a Developer ID Application
   identity. Verify any nested code, sign inside out with hardened runtime and
   secure timestamps, then verify the app and sign the final DMG. Check the
   separately downloaded voice readers and helpers under their own process.
3. Submit the final distribution image with notarytool. Require acceptance,
   staple and validate the ticket, then verify the resulting image again.
   Compute release hashes only after the final bytes are ready.
4. On Intel and Apple Silicon, download the real candidate through a browser,
   drag the app to Applications, eject the DMG and launch normally. Check
   Gatekeeper, the Dock and menu name, icon, sign-in, all voice languages,
   offline restart, settings, updates and recovery. Test the Spanish helper on
   macOS 15. Record OS versions and any warnings.
5. Enable both approved images together in a new release. If validation is
   incomplete, leave macOS out of the selected release profile.

See [Apple's distribution guidance](https://developer.apple.com/macos/distribution/)
and [notarization documentation](https://developer.apple.com/documentation/security/notarizing-macos-software-before-distribution).
