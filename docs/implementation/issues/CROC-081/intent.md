# CROC-081 intent — Signed release and update lifecycle

Status: implemented (verification layer); update/download command surface owned by a later issue.

Intent version: 1

Updated: 2026-08-08

## Objective

Define the release asset model, checksums/signatures, version metadata, and the
supported update path for Croc releases, and implement the deterministic
verification gate that release tooling and the future self-update path run before
any asset is installed. Tampered assets fail verification; package-manager and
self-update behavior are unambiguous.

## Acceptance criteria (from the issue)

- Tampered assets fail verification; package-manager and self-update behavior are
  unambiguous.

## Evidence claims

- Valid checksum passes: `valid_checksum_passes` computes the real SHA-256 of a
  written file and `verify_checksum` accepts it.
- Tampered file fails checksum: `tampered_file_fails_checksum` flips one byte and
  verification refuses; `missing_asset_file_fails` fails closed on a missing file.
- Missing signature file is a verification failure: `missing_signature_file_is_a_failure`
  declares a `.sig` in the manifest, writes no such file, and `verify_release_assets`
  reports `passed == false` naming the asset.
- Unsigned assets are refused: `unsigned_asset_is_refused` proves the update path
  cannot bypass signature validation by omitting a signature.
- Signature verification is fail-closed and deterministic: `signature_verification_fails_closed_without_gpg`
  and `signature_verification_respects_gpg_exit_code` drive a fake `gpg` (via the
  `CROC_GPG_BIN` override) so accept/reject/missing-binary behavior is exercised
  without a real keyring.
- Manifest JSON round-trips: `manifest_json_round_trips` writes a full manifest with
  `serde_json::to_string_pretty` and reads it back byte-for-byte semantically
  (field equality, channel, asset list, signature option).
- Channel parsing is stable/beta/nightly: `channel_parsing_stable_beta_nightly`
  parses the three canonical names and rejects unknown values; `channel_wire_names_are_lowercase`
  pins the JSON wire names.

## Constraints

- In-process Rust; reuse existing Grok crates. Only already-present dependencies:
  `sha2` (SHA-256, already a `xai-grok-shell` dependency), `serde`/`serde_json`
  (workspace, derive enabled), std. No new dependency, no ADR required.
- The module is standalone like `release_checklist` (CROC-057): no network calls,
  no provider calls, no store writes; deterministic given the filesystem.
- `verify_signature` verifies detached OpenPGP signatures with the system `gpg`
  binary (keyring-based trust). The fixed manifest schema carries no public key,
  so an in-process OpenPGP crate would need a manifest extension plus an ADR;
  that is explicitly out of scope and recorded as an open question.
- The task-fixed API is implemented as specified; no extra public surface beyond
  serde derives, `FromStr`/`Display` for `ReleaseChannel`, and a manifest
  constructor used by tests.

## Explicit exclusions

- No `croc update`/`croc version` CLI command, no downloader, no installer, no
  signing tooling, no key management. `xai-grok-update` (upstream updater) is not
  modified.
- No changes to `xai-grok-version`, the job store, ship report, or the release
  checklist (CROC-057). CROC-057 gates *readiness*; this issue gates *asset
  integrity*.
- No migration of `.grok` content, no new workspace crate.
- No persisted state; verification results are computed, never stored.

## Decisions

- `job_lifecycle::release_verify` owns the release asset schema
  (`ReleaseAsset`, `ReleaseManifest`, `ReleaseChannel`), the checksum/signature
  primitives, and `verify_release_assets` which returns a `VerificationResult`
  listing every failure (not just the first).
- Policy — fail closed on every ambiguity: an unreadable/missing asset, a checksum
  mismatch, a declared `.sig` file that is missing, a signature that does not
  verify, an unavailable `gpg`, and an asset that declares no signature all produce
  failures. `signature: Option<String>` stays in the schema (manifests may be
  authored without signatures, e.g. internal fixture builds), but the release gate
  refuses unsigned assets so the self-update path cannot bypass signature
  validation.
- Checksum comparison is hex, case-insensitive, over the trimmed expected string;
  the file is read once and hashed with `sha2::Sha256`.
- `verify_signature` runs `gpg --batch --verify <sig> <file>`; the binary is
  `$CROC_GPG_BIN` or `gpg`. Exit 0 is the only success; spawn errors and nonzero
  exits are failures. Trust level is keyring policy (out of band), matching how
  detached signatures are verified today; `--batch` avoids any tty interaction.
- Supported update path (documented in the module and here): **self-update** —
  stage the release manifest and assets, run `verify_release_assets`; any failure
  aborts the install before files are touched. **Package-manager path** — npm
  (`@xai-official/grok`), GitHub Releases (`gh release download`), or the install
  script consume the same published artifact set; their integrity is the package
  manager's own contract (npm integrity / release checksums), and Croc documents
  that external installers must use the published checksums. No install path may
  skip verification when Croc itself performs the download.
- `min_rust_version` and `release_notes` are manifest metadata defined here; the
  update path that consumes them (e.g. refusing to install on older toolchains,
  rendering upgrade notes) is a later issue.
- Channel wire names are lowercase (`stable`, `beta`, `nightly`) via serde
  `rename_all = "lowercase"`; `FromStr` accepts the three names after trimming and
  lowercasing, rejecting anything else.

## Open product questions

- Whether the release manifest itself should be signed (authenticating version,
  channel, and per-asset checksums end to end) and whether a public key should be
  embedded in the manifest for in-process OpenPGP verification (`pgp` or
  `sequoia-openpgp` crate) instead of the system `gpg`. Requires an ADR and a
  manifest schema bump if taken.
- Whether `croc update check|apply` should compare `ReleaseManifest.version`
  against `xai_grok_version::installed()` and honor `min_rust_version`; owned by
  the update-command issue, this issue only defines the metadata.

## Verification

- `cargo test -p xai-grok-shell --lib job_lifecycle -j1` passes (includes the new
  `release_verify_tests`), `rustfmt --check` on the new files, and
  `git diff --check`. See `verification.md` for exact commands and results.

## Rollback / disable path

- Rollback is deletion of `job_lifecycle/release_verify.rs`,
  `job_lifecycle/tests/release_verify_tests.rs`, the two `mod.rs` entries
  (`release_verify`, `release_verify_tests`), and
  `docs/implementation/issues/CROC-081/`. No migration, no persisted state, no
  other crate depends on the module, and the `croc.jobs_core` gate is unchanged.
