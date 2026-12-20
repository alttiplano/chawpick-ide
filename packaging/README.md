# Stable release contract

[targets.json](targets.json) defines the eight allowed package identities. Each
`(os, arch, format)` tuple identifies one installer. The table describes the
distribution plan. Only Linux x64 is packaged today.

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
packages. The [Linux workflow](linux/RELEASE.md) produces `update.json` and
`update.json.sig` for v0.0.1. Schema 1 contains exactly those two packages.

The planned schema 2 pair is `update-v2.json` and `update-v2.json.sig`.
It lists all available packages from the table, including both Linux x64
entries with identical filenames, sizes and digests across the two manifests.
The full release goal is eight packages. Never advertise a missing artifact.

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
