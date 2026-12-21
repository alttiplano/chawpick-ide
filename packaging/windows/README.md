# Windows installers

Build on Windows with a native MSVC Rust toolchain, Visual Studio C++ tools,
the Windows SDK, Python 3.11+ and [Inno Setup 6.7.4](https://github.com/jrsoftware/issrc/releases/tag/is-6_7_4).
Put ISCC.exe on PATH or set the ISCC environment variable to its full path.

From the workspace root run the command for the current computer.

| Windows host | Command | Installer in `target/windows/` |
| --- | --- | --- |
| x64 | `python -B scripts/build_windows.py x86_64` | `chawpick-ide-{version}-windows-x86_64.exe` |
| ARM64 | `python -B scripts/build_windows.py aarch64` | `chawpick-ide-{version}-windows-aarch64.exe` |

The build uses the workspace version and brand. It packs the existing PNG
renders into an ICO and links the version and icon resources into the release
binary. The installer uses a common Inno Setup bootstrapper. Its architecture
filter restricts each installer to the matching native OS. Verify the machine
type of the application inside the installer, independently of the bootstrapper.

The default destination is `%LOCALAPPDATA%\Programs\chawpick-ide`. Setup runs
without requesting elevation and creates a Start menu shortcut for the current
user. The same application ID identifies subsequent installations. Uninstall
removes the installed files and shortcut without targeting profile data.

## Verification

The two installer jobs in [CI / native](../../.github/workflows/native.yml)
verify the compiler download against a pinned SHA-256. They check the native
application header, GUI subsystem, embedded icon and `--version` before packaging.
Only disposable GitHub-hosted runners run the installation and removal test.
The test compares the installed executable to the verified build, checks its
version resources, shortcut and per-user uninstall entry, then checks cleanup.

These are unsigned validation builds. The PR jobs do not publish installers,
include private voice catalogs or enable updates. Test desktop launch, sound,
sign-in, voice installation, upgrade and recovery separately before release.
