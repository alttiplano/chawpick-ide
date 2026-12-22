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
user. Inno stores each executable in `versions/<version>/` and writes the
active version to `current.txt`. Only the active executable under the default
per-user location can self-update. Setup switches the shortcut without closing
other windows, replacing the running executable or rebooting Windows. Older
binaries remain in their version folders until uninstall. Uninstall
removes the installed files and shortcut without targeting profile data.

## Verification

The two installer jobs in [CI / native](../../.github/workflows/ci.yml)
verify the compiler download against a pinned SHA-256. They check the native
application header, GUI subsystem, embedded icon and `--version` before packaging.
Only disposable GitHub-hosted runners run the installation and removal test.
The test compares the installed executable to the verified build, checks its
version resources, shortcut and per-user uninstall entry, then checks cleanup.

CI builds a second patch in a temporary checkout. The Rust test verifies a
disposable Ed25519 manifest, stages the EXE, runs Setup while holding the old
binary open and checks the installed version. PowerShell checks the shortcut,
registry, payload digest and removal. This does not test a live GUI restart.

The EXEs have no Authenticode signature. Ed25519 authenticates the update
manifest independently of Windows publisher identity. PR jobs do not
publish installers or include private voice catalogs.
