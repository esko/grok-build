//! CROC-081 release verification: release assets, checksums, signatures,
//! version metadata, and the supported update path.
//!
//! A release is a [`ReleaseManifest`] plus the files it names. The manifest
//! declares the release version, channel, per-asset SHA-256 checksums, and
//! detached GPG signatures. [`verify_release_assets`] is the deterministic,
//! fail-closed gate that release tooling and the self-update path run over a
//! staged release before anything is installed:
//!
//! - every asset file must exist, resolve inside the assets directory, and
//!   match its declared SHA-256 checksum;
//! - every asset must declare a detached signature, the signature file must
//!   exist and stay inside the assets directory, and the signature must
//!   verify against the asset with `gpg`;
//! - the manifest must declare a non-empty version and at least one asset;
//! - every violation is reported in [`VerificationResult::failures`] and the
//!   result fails closed (`passed == false`).
//!
//! Update path semantics (package manager vs self-update):
//!
//! - **Self-update**: stage the manifest and assets, run
//!   [`verify_release_assets`]; any failure aborts the install before files
//!   are touched. This is the Croc-owned install path and it cannot bypass
//!   checksum/signature validation — unsigned assets are refused.
//! - **Package manager**: npm (`@xai-official/grok`), GitHub Releases
//!   (`gh release download`), or the install script consume the same
//!   published artifacts; integrity is the package manager's own contract
//!   (npm integrity, release checksums). Those paths are documented, not
//!   driven by this module.
//!
//! Signature verification shells out to the system `gpg` binary
//! (`$CROC_GPG_BIN`, default `gpg`), which verifies detached OpenPGP
//! signatures against the operator's keyring; the module is standalone (no
//! network, no store, no provider calls) and deterministic given the
//! filesystem and `gpg`.

use std::fmt;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::str::FromStr;

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

/// Environment variable naming the `gpg` binary used by [`verify_signature`].
/// Overridable for tests and for systems where gpg is installed under
/// another name (for example `gpg2`).
pub const GPG_BIN_ENV: &str = "CROC_GPG_BIN";

/// Release channel of a [`ReleaseManifest`].
///
/// Wire names are lowercase (`stable`, `beta`, `nightly`); parsing is
/// trimmed and case-insensitive. Anything else fails closed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ReleaseChannel {
    Stable,
    Beta,
    Nightly,
}

impl ReleaseChannel {
    /// Parse a channel name: `stable`, `beta`, or `nightly`, trimmed and
    /// case-insensitive. Unknown names are an error.
    pub fn parse(s: &str) -> Result<Self, String> {
        match s.trim().to_ascii_lowercase().as_str() {
            "stable" => Ok(Self::Stable),
            "beta" => Ok(Self::Beta),
            "nightly" => Ok(Self::Nightly),
            other => Err(format!("unknown release channel: {other:?}")),
        }
    }
}

impl FromStr for ReleaseChannel {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Self::parse(s)
    }
}

impl fmt::Display for ReleaseChannel {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let name = match self {
            Self::Stable => "stable",
            Self::Beta => "beta",
            Self::Nightly => "nightly",
        };
        f.write_str(name)
    }
}

/// One release asset: a distributable file plus its integrity claims.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReleaseAsset {
    /// Human-readable asset name, for example `"croc-darwin-arm64.tar.gz"`.
    pub name: String,
    /// Path of the asset file relative to the assets directory. Paths that
    /// escape the assets directory are rejected during verification.
    pub path: PathBuf,
    /// Hex SHA-256 checksum of the asset file (case-insensitive).
    pub checksum_sha256: String,
    /// File name of the detached GPG signature, for example
    /// `"croc-darwin-arm64.tar.gz.sig"`. Verification refuses assets without
    /// a signature so the release gate cannot be bypassed.
    pub signature: Option<String>,
}

/// A release definition: version metadata plus the assets it ships.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReleaseManifest {
    /// Release version (semver).
    pub version: String,
    /// Release channel.
    pub channel: ReleaseChannel,
    /// The assets shipped by this release.
    pub assets: Vec<ReleaseAsset>,
    /// Minimum supported Rust toolchain, for example `"1.94.0"`. Metadata
    /// for the update path; not enforced by this module.
    pub min_rust_version: String,
    /// Release notes for user-facing display during update.
    pub release_notes: String,
}

impl ReleaseManifest {
    /// Build a manifest; convenience for release tooling and tests.
    pub fn new(
        version: impl Into<String>,
        channel: ReleaseChannel,
        assets: Vec<ReleaseAsset>,
        min_rust_version: impl Into<String>,
        release_notes: impl Into<String>,
    ) -> Self {
        Self {
            version: version.into(),
            channel,
            assets,
            min_rust_version: min_rust_version.into(),
            release_notes: release_notes.into(),
        }
    }
}

/// Outcome of verifying a release. `passed` is true only when there are no
/// failures.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct VerificationResult {
    pub passed: bool,
    /// Human-readable failure descriptions, one per violated check.
    pub failures: Vec<String>,
}

/// Verify a release staged in `assets_dir`: every asset must exist inside
/// the directory, match its declared SHA-256 checksum, and carry a detached
/// GPG signature that verifies. Fail-closed: any violation yields
/// `passed == false` with a description in `failures`.
pub fn verify_release_assets(manifest: &ReleaseManifest, assets_dir: &Path) -> VerificationResult {
    let mut failures = Vec::new();
    if manifest.version.trim().is_empty() {
        failures.push("manifest version is empty".to_string());
    }
    if manifest.assets.is_empty() {
        failures.push("manifest declares no assets".to_string());
    }
    for asset in &manifest.assets {
        let Some(path) = resolve_asset_path(assets_dir, &asset.path) else {
            failures.push(format!(
                "asset '{}': file missing or outside the assets directory",
                asset.name
            ));
            continue;
        };
        if !verify_checksum(&path, &asset.checksum_sha256) {
            failures.push(format!("asset '{}': SHA-256 checksum mismatch", asset.name));
            continue;
        }
        let Some(sig_name) = &asset.signature else {
            failures.push(format!(
                "asset '{}': release assets must declare a detached GPG signature",
                asset.name
            ));
            continue;
        };
        let Some(sig_path) = resolve_asset_path(assets_dir, Path::new(sig_name)) else {
            failures.push(format!(
                "asset '{}': signature file '{}' missing or outside the assets directory",
                asset.name, sig_name
            ));
            continue;
        };
        if !verify_signature(&path, &sig_path) {
            failures.push(format!(
                "asset '{}': detached signature verification failed",
                asset.name
            ));
        }
    }
    VerificationResult {
        passed: failures.is_empty(),
        failures,
    }
}

/// Compute the SHA-256 of the file at `path` and compare it to
/// `expected_sha256` (hex, case-insensitive, trimmed). Unreadable files
/// fail closed.
pub fn verify_checksum(path: &Path, expected_sha256: &str) -> bool {
    let Ok(bytes) = fs::read(path) else {
        return false;
    };
    let digest = Sha256::digest(&bytes);
    to_hex(&digest).eq_ignore_ascii_case(expected_sha256.trim())
}

/// Verify a detached GPG signature: `sig_path` must exist and
/// `gpg --batch --verify <sig_path> <path>` must exit 0. Fails closed when
/// `gpg` is unavailable (missing binary, spawn error) or when the signature
/// does not verify. Trust of the signing key is the operator's keyring
/// policy, reported by `gpg`, not by this module.
pub fn verify_signature(path: &Path, sig_path: &Path) -> bool {
    if !sig_path.is_file() {
        return false;
    }
    let status = Command::new(gpg_bin())
        .arg("--batch")
        .arg("--verify")
        .arg(sig_path)
        .arg(path)
        .status();
    matches!(status, Ok(status) if status.success())
}

/// The `gpg` binary to invoke, from [`GPG_BIN_ENV`] or the default `gpg`.
fn gpg_bin() -> std::ffi::OsString {
    match std::env::var_os(GPG_BIN_ENV) {
        Some(bin) => bin,
        None => "gpg".into(),
    }
}

/// Resolve `rel` against `assets_dir`, requiring the result to be a regular
/// file inside `assets_dir` after canonicalization. Returns `None` when the
/// file is missing, unreadable, or escapes the assets directory.
fn resolve_asset_path(assets_dir: &Path, rel: &Path) -> Option<PathBuf> {
    let base = assets_dir.canonicalize().ok()?;
    let resolved = assets_dir.join(rel);
    let canon = resolved.canonicalize().ok()?;
    if canon.starts_with(&base) && canon.is_file() {
        Some(canon)
    } else {
        None
    }
}

/// Lowercase hex of `bytes`.
fn to_hex(bytes: &[u8]) -> String {
    use std::fmt::Write as _;
    let mut out = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        let _ = write!(out, "{byte:02x}");
    }
    out
}
