# Linux and Windows x64 release signing

## Prepare the Windows voice input

Create a separate protected GitHub environment named `windows-voices`.
Restrict access to reviewed branches and require owner approval. Allow the
selected rehearsal branch and `main` only. Store the single-line Base64
encoding of the reviewed `windows-x86_64-msvc/catalog.json` as environment
secret `VOICE_WINDOWS_X64`. Use the exact original bytes without conversion.
Keep the production signing key exclusively in the separate `release` environment.

The Windows runner restores the file outside the checkout. Cargo checks the
pinned digest. Missing or modified inputs stop Release. The native test downloads
the public assets, reopens all twelve cached voices with an unreachable origin
and checks reader output. The installer goes through installation, upgrade,
failed launch recovery and removal before upload. Normal CI needs no catalog.

## Review a rehearsal

Use **Actions → Release → Run workflow** on a reviewed commit with successful
push or PR CI. Manual runs use a disposable key and cannot publish.
Release builds a fresh Linux x64 AppImage and DEB and a Windows x64 EXE.

1. **checksums** generates `SHA256SUMS.txt` for all three installers.
2. **manifest** checks the file set and hashes. Legacy `update.json` lists
   only the Linux pair for v0.0.1. Schema 2 in `update-v2.json` lists all three.
3. **sign** signs each manifest separately with the same disposable Ed25519
   key. Only the signatures and public key leave this job.
4. **draft** verifies both signatures, checks the packages and generates
   `REVIEW.md` with the release notes, download table and verification links.

From the unpacked test bundle, run the following checks.

```sh
openssl pkeyutl -verify -rawin -pubin -keyform DER -inkey test-public.der \
  -in assets/update.json -sigfile assets/update.json.sig
openssl pkeyutl -verify -rawin -pubin -keyform DER -inkey test-public.der \
  -in assets/update-v2.json -sigfile assets/update-v2.json.sig
(cd assets && sha256sum --check --strict SHA256SUMS.txt)
```

These commands check consistency with the bundled key. Anyone can create a
new test bundle and key. Never trust that key for production updates.

## Activate production

Leave the repository variable `AUTO_RELEASE_ENABLED` unset during setup.
A disabled push stops before packaging or signing.

1. Protect `main` and review changes to workflows, release scripts, packages and
   the updater. Create a GitHub Actions environment named `release`. Allow only
   the `main` branch. Keep repository-wide workflow permissions read-only.
   The publisher requests write access only for its own job. Environment
   reviewers can require approval for every signature if desired.
2. Use a dedicated Ed25519 signing key. Keep it outside the checkout and back
   it up securely. Create an independent recovery key and keep it offline.
   For each **public** PEM, compare its DER SHA-256 fingerprint independently
   with the signer, then run from the workspace root:

   ```sh
   openssl pkey -pubin -in /path/to/public.pem -outform DER | openssl dgst -sha256
   python3 -B -m scripts.release.publish import-public /path/to/public.pem
   ```

   Review the printed fingerprint and commit only the public key list in
   `crates/update/src/trusted-keys.bin` (concatenated 32-byte public keys).
   Both the IDE and DEB helper compile this file into the binary. An empty
   list disables live updates and production releases. Never import a test key.
3. Set **environment secret** `RELEASE_SIGNING_KEY` to the dedicated signing
   key's unencrypted PKCS#8 PEM, including header, footer and line breaks.
   Use a protected secret input. Never paste it into a command, chat, issue,
   artifact or workflow input. Keep the recovery private key offline.
4. Prepare a reviewed PR into `main` with the public keys, the proposed version,
   matching lockfile and final dated changelog. Rehearse the candidate on
   `dev` after its PR checks pass. Verify the packages and preview before launch.
5. When ready to ship, set the **repository Actions variable**
   `AUTO_RELEASE_ENABLED` to `true` and merge the launch PR. The variable
   alone does not trigger a run. The next push to `main` starts the same
   process used for all versions, including the first. Check the public assets,
   the website after cache refresh and the installed IDE.

## Release selection

On every enabled push to `main`, compare the workspace version with the highest
published stable version across all pages of GitHub Releases. With no stable
release, only `0.0.1` qualifies. Equal versions skip packaging. Older versions,
conflicting tags, drafts and prereleases using the requested tag block publishing.
A new version waits for successful push CI on the current main SHA.
Any push to main can retry an unpublished version. Restrict direct pushes.

For subsequent releases, update the workspace version, regenerate `Cargo.lock`
with `cargo check --workspace`, and add a dated `## [X.Y.Z] - YYYY-MM-DD` section
with notes to `CHANGELOG.md`. Review and merge through the normal PR process.
The public title, download rows and verification links come from the brand,
changelog and verified asset list.

The signer verifies all three packages and both manifests before signing. A separate job
checks both signatures against the embedded key list, creates a draft at the
selected SHA, downloads it again and compares all eight files byte for byte.
It checks main and CI again before making the draft public and latest.
The website picks up the latest public stable release after its cache refreshes.

If main advances during a release, check the next push run. To retry a failed
run for the current main commit, rerun that push workflow. Inspect any existing
draft or tag before retrying. Never overwrite an existing release or promote a
rehearsal artifact. To pause, disable the variable and cancel any active runs.

## Trust and rotation

Keep production signing disabled until the owner approves a protected signer
and independently verifies the public-key fingerprint. Keep private material
outside source, build logs, PRs and artifacts. Restrict signing to an approved
release environment and a reviewed commit. Separate the signer from the
GitHub draft writer. Only the latter should receive repository write permission.
Keep the switch disabled until the first reviewed version is ready to ship.

Embed approved Ed25519 public keys in the IDE. Reject overrides from the network,
environment and downloaded files. Plan a second, independently protected recovery
key before distribution. For planned rotation, ship both public keys under the
old signature, confirm rollout, then switch signers and retire the old key.
If a signing key is lost, suspend publication and use a pretrusted recovery key.
If compromised, revoke access and distribute a build that removes the compromised
key through an independently authenticated channel. Without a trusted recovery
path, require a manually verified reinstall.

The client should fetch `update.json` and its signature from the branded repository's
`releases/latest/download/` path. Cap the manifest at 64 KiB, signature at 64 bytes
and each package at 512 MiB. Verify the signature before parsing. If the release
changes between requests, discard the pair and retry discovery once. Derive
package links from the repository, validated tag and exact filename. Verify the
downloaded size and digest against the signed record before installation.

Prefer [immutable releases](https://docs.github.com/en/code-security/concepts/supply-chain-security/immutable-releases)
after a successful rehearsal. They protect published assets and tags against
replacement. Complete the five-file draft before publication and correct any
later errors in a higher version. No repository setting is changed by this workflow.
