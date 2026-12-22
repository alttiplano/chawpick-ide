# Windows installers

Build on Windows with a native MSVC Rust toolchain, Visual Studio C++ tools,
the Windows SDK, Python 3.11+ and [Inno Setup 6.7.4](https://github.com/jrsoftware/issrc/releases/tag/is-6_7_4).
Put ISCC.exe on PATH or set the ISCC environment variable to its full path.

From the workspace root run the command for the current computer.

| Windows host | Command | Installer in `target/windows/` |
| --- | --- | --- |
| x64 | `python -B -m scripts.windows.build x86_64` | `chawpick-ide-{version}-windows-x86_64.exe` |
| ARM64 | `python -B -m scripts.windows.build aarch64` | `chawpick-ide-{version}-windows-aarch64.exe` |

The build uses the workspace version and brand. It packs the existing PNG
renders into an ICO and links the version and icon resources into the release
binary. The installer uses a common Inno Setup bootstrapper. Its architecture
filter restricts each installer to the matching native OS. Verify the machine
type of the application inside the installer, independently of the bootstrapper.

The default destination is `%LOCALAPPDATA%\Programs\chawpick-ide`. Setup runs
without requesting elevation and creates a Start menu shortcut for the current
user. Interactive setup offers an optional desktop shortcut (off by default)
and a checked launch option on Finish. Silent upgrades preserve the desktop
choice and leave restarting to the app.

Choose the default or a custom folder on a writable local drive. Inno stores
each executable in `versions/<version>/` and writes the active version to
`current.txt`. The updater reads the per-user Inno uninstall entry and checks
the running executable against that registered location and active version.
A copied executable cannot redirect updates. Setup switches shortcuts without closing
other windows, replacing the running executable or rebooting Windows. Older
binaries remain in their version folders until uninstall. Uninstall
removes the installed files and shortcut without targeting profile data.

## Verification

The two installer jobs in [CI / Windows](../../.github/workflows/windows.yml)
verify the compiler download against a pinned SHA-256. They check the native
application header, GUI subsystem, embedded icon and `--version` before packaging.
Only disposable GitHub-hosted runners run the installation and removal test.
The test covers the default location without a desktop icon and a custom path
containing spaces with the desktop icon selected. A third run simulates a
failed launch and checks the previous executable, shortcuts and display version.
It compares the installed executable to the verified build and checks its
version resources, shortcuts and per-user uninstall entry, then checks cleanup.
On a real PC, also verify the Finish checkbox, both shortcuts and a custom
installation on a second drive before relying on live updates.

CI builds a second patch in a temporary checkout. The Rust test verifies a
disposable Ed25519 manifest, stages the EXE, runs Setup while holding the old
binary open and checks the installed version. PowerShell checks the shortcut,
registry, payload digest and removal. This does not test a live GUI restart.

If the replacement cannot start or exits before confirmation, the updater
checks the previous binary and restores the active version and Inno display
fields. It restores only shortcuts still matching Setup's changes. Recovery
keeps both binaries and the current uninstaller. A timeout, interruption or
conflicting state may require manual repair. Run the official installer
manually to retry a version whose folder already exists.

## Signing and voices

PR and hosted release builds currently produce unsigned Windows executables.
For an optional local signed build set `CHAWPICK_WINDOWS_CERT_SHA1` to the
40-digit hexadecimal thumbprint of a code signing certificate in the current
user's Windows store. The SDK SignTool signs a copy of the app and then the
installer with SHA-256 and an RFC 3161 timestamp. Each signature must verify
before the build continues. Keep private keys out of the repository.
Ed25519 signing of update manifests is independent of Authenticode.

PR jobs use preview voices. The [release procedure](../linux/RELEASE.md)
requires a reviewed catalog and tests all twelve cached voices on Windows x64.
The embedded catalog is readable from the distributed application. Never put
credentials into it.
