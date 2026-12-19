# Linux release signing

## Review a rehearsal

The manual Release workflow starts from a commit with successful CI. The two
package jobs produce the AppImage and DEB. Four subsequent jobs run in order.

1. **checksums** streams both packages to generate GNU-compatible `SHA256SUMS.txt`.
2. **manifest** rechecks the sums and records the exact filenames, byte counts,
   SHA-256 values and targets in `update.json`. Schema 1 requires exactly one Linux
   x86_64 package per format. Versions are stable numeric triples.
3. **sign** recomputes both files and uses OpenSSL 3 Ed25519 to sign the exact
   UTF-8 bytes, including the final newline. The detached `update.json.sig`
   contains 64 raw bytes. A fresh key exists only in temporary storage on that
   runner. Only the signature is uploaded. The job passes the public key to the
   verifier through a separate output.
4. **draft** checks the signature, regenerates the expected metadata from the
   two packages and rejects missing or extra files. The review bundle includes
   the changelog entry and expected URLs. All artifact inputs come from this run.

From the unpacked test bundle, run the following checks.

```sh
openssl pkeyutl -verify -rawin -pubin -keyform DER -inkey test-public.der \
  -in assets/update.json -sigfile assets/update.json.sig
(cd assets && sha256sum --check --strict SHA256SUMS.txt)
```

These commands check consistency with the bundled key. Anyone can create a
new test bundle and key. Never trust that key for production updates.

## Production prerequisites

Keep production signing disabled until the owner approves a protected signer
and independently verifies the public-key fingerprint. Keep private material
outside source, build logs, PRs and artifacts. Restrict signing to an approved
release environment and a reviewed commit. Separate the signer from the
GitHub draft writer. Only the latter should receive repository write permission.
Require an explicit maintainer decision to publish.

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
