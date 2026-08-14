//! CROC-081 release verification tests: checksums, signatures, channels,
//! manifest round-trip, and fail-closed update-gate behavior.
//!
//! No test invokes a real `gpg`; signature behavior is exercised through a
//! fake `gpg` script selected via the `CROC_GPG_BIN` override (those tests
//! are serialized because the override is a process-global env var).

use std::fs;
use std::path::{Path, PathBuf};

use serde_json::json;
use sha2::{Digest, Sha256};

use crate::croc::job_lifecycle::release_verify::{
    GPG_BIN_ENV, ReleaseAsset, ReleaseChannel, ReleaseManifest, verify_checksum,
    verify_release_assets, verify_signature,
};

/// SHA-256 hex of `bytes`, mirroring the module's own hex formatting.
fn sha256_hex(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

/// Write `contents` into `dir` and return the resulting path.
fn write_file(dir: &Path, name: &str, contents: &[u8]) -> PathBuf {
    let path = dir.join(name);
    fs::write(&path, contents).unwrap();
    path
}

/// An asset whose checksum matches the file `dir/<name>`.
fn asset_for(dir: &Path, name: &str, contents: &[u8]) -> ReleaseAsset {
    ReleaseAsset {
        name: name.to_string(),
        path: PathBuf::from(name),
        checksum_sha256: sha256_hex(contents),
        signature: Some(format!("{name}.sig")),
    }
}

/// A manifest for a single asset, stable channel by default.
fn manifest_for(asset: ReleaseAsset) -> ReleaseManifest {
    ReleaseManifest::new(
        "0.3.0",
        ReleaseChannel::Stable,
        vec![asset],
        "1.94.0",
        "test release",
    )
}

/// A fake `gpg` executable that exits with `exit_code`. Returns its path;
/// point [`GPG_BIN_ENV`] at it for the duration of a test.
fn fake_gpg(dir: &Path, exit_code: i32) -> PathBuf {
    let script = dir.join("fake-gpg");
    fs::write(&script, format!("#!/bin/sh\nexit {exit_code}\n")).unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&script, fs::Permissions::from_mode(0o755)).unwrap();
    }
    script
}

/// Run `body` with [`GPG_BIN_ENV`] set to `gpg_bin`.
///
/// `set_var`/`remove_var` are `unsafe` in edition 2024. The override is
/// confined to this helper; all callers are serialized with
/// `#[serial_test::serial]` and set the variable again before each use, so
/// a leaked value after a panicking test cannot affect other tests.
fn with_gpg_bin(gpg_bin: &Path, body: impl FnOnce()) {
    // SAFETY: single-threaded within each serialized test; no other test
    // observes or mutates the variable concurrently.
    unsafe {
        std::env::set_var(GPG_BIN_ENV, gpg_bin);
        body();
        std::env::remove_var(GPG_BIN_ENV);
    }
}

// ---------------------------------------------------------------------------
// Checksum primitives
// ---------------------------------------------------------------------------

/// A file with the correct SHA-256 passes.
#[test]
fn valid_checksum_passes() {
    let dir = tempfile::tempdir().unwrap();
    let data = b"croc release artifact v1\n";
    let path = write_file(dir.path(), "croc-darwin-arm64.tar.gz", data);
    assert!(verify_checksum(&path, &sha256_hex(data)));
}

/// The same file with a different checksum fails; hex case is ignored.
#[test]
fn checksum_comparison_is_case_insensitive_hex() {
    let dir = tempfile::tempdir().unwrap();
    let data = b"checksum case";
    let path = write_file(dir.path(), "asset.bin", data);
    let upper = sha256_hex(data).to_uppercase();
    let padded = format!("  {}  ", sha256_hex(data));
    assert!(verify_checksum(&path, &upper));
    assert!(verify_checksum(&path, &padded));
}

/// One flipped byte is enough to fail verification.
#[test]
fn tampered_file_fails_checksum() {
    let dir = tempfile::tempdir().unwrap();
    let data = b"original bytes";
    let path = write_file(dir.path(), "croc-linux-amd64.tar.gz", data);
    let sum = sha256_hex(data);
    let mut tampered = data.to_vec();
    tampered[5] ^= 0xFF;
    fs::write(&path, &tampered).unwrap();
    assert!(!verify_checksum(&path, &sum));
}

/// A missing or unreadable file fails closed, even against a valid sum.
#[test]
fn missing_asset_file_fails_checksum() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("does-not-exist.tar.gz");
    assert!(!verify_checksum(&path, &sha256_hex(b"whatever")));
}

// ---------------------------------------------------------------------------
// Signature verification
// ---------------------------------------------------------------------------

/// A signature file that does not exist fails closed without invoking gpg.
#[test]
fn missing_signature_file_returns_false() {
    let dir = tempfile::tempdir().unwrap();
    let asset = write_file(dir.path(), "asset.bin", b"data");
    let missing = dir.path().join("asset.bin.sig");
    assert!(!verify_signature(&asset, &missing));
}

/// `gpg` accepting the signature verifies the asset.
#[test]
#[serial_test::serial]
fn signature_verification_respects_gpg_exit_code() {
    let dir = tempfile::tempdir().unwrap();
    let asset = write_file(dir.path(), "asset.bin", b"data");
    let sig = write_file(dir.path(), "asset.bin.sig", b"fake detached signature");

    let accepting = fake_gpg(dir.path(), 0);
    with_gpg_bin(&accepting, || assert!(verify_signature(&asset, &sig)));

    let rejecting = fake_gpg(dir.path(), 1);
    with_gpg_bin(&rejecting, || assert!(!verify_signature(&asset, &sig)));
}

/// An unavailable `gpg` fails closed: a broken `CROC_GPG_BIN` yields
/// `false`, never an install permission.
#[test]
#[serial_test::serial]
fn signature_verification_fails_closed_without_gpg() {
    let dir = tempfile::tempdir().unwrap();
    let asset = write_file(dir.path(), "asset.bin", b"data");
    let sig = write_file(dir.path(), "asset.bin.sig", b"fake detached signature");
    let missing_bin = dir.path().join("no-such-gpg");
    with_gpg_bin(&missing_bin, || assert!(!verify_signature(&asset, &sig)));
}

// ---------------------------------------------------------------------------
// End-to-end release gate
// ---------------------------------------------------------------------------

/// A release whose checksum, signature file, and (fake) gpg all agree
/// passes with no failures.
#[test]
#[serial_test::serial]
fn happy_path_verifies_release() {
    let dir = tempfile::tempdir().unwrap();
    let data = b"release payload\n";
    let name = "croc-darwin-arm64.tar.gz";
    write_file(dir.path(), name, data);
    write_file(dir.path(), &format!("{name}.sig"), b"sig");
    let manifest = manifest_for(asset_for(dir.path(), name, data));

    let gpg = fake_gpg(dir.path(), 0);
    with_gpg_bin(&gpg, || {
        let result = verify_release_assets(&manifest, dir.path());
        assert!(result.passed, "failures: {:?}", result.failures);
        assert!(result.failures.is_empty());
    });
}

/// A tampered asset fails the whole release even when every other check
/// passes: this is the acceptance criterion for the issue.
#[test]
#[serial_test::serial]
fn tampered_asset_fails_release_verification() {
    let dir = tempfile::tempdir().unwrap();
    let data = b"release payload\n";
    let name = "croc-darwin-arm64.tar.gz";
    write_file(dir.path(), name, data);
    write_file(dir.path(), &format!("{name}.sig"), b"sig");
    let manifest = manifest_for(asset_for(dir.path(), name, data));

    // Tamper after building the manifest.
    fs::write(dir.path().join(name), b"tampered payload\n").unwrap();

    let gpg = fake_gpg(dir.path(), 0);
    with_gpg_bin(&gpg, || {
        let result = verify_release_assets(&manifest, dir.path());
        assert!(!result.passed);
        assert!(
            result
                .failures
                .iter()
                .any(|f| f.contains("checksum mismatch")),
            "failures: {:?}",
            result.failures
        );
    });
}

/// A manifest-declared signature file that is missing fails the release.
#[test]
fn missing_signature_file_is_a_failure() {
    let dir = tempfile::tempdir().unwrap();
    let data = b"release payload\n";
    let name = "croc-darwin-arm64.tar.gz";
    write_file(dir.path(), name, data);
    // No `name.sig` written: the declared signature is missing.
    let manifest = manifest_for(asset_for(dir.path(), name, data));

    let result = verify_release_assets(&manifest, dir.path());
    assert!(!result.passed);
    assert!(
        result
            .failures
            .iter()
            .any(|f| f.contains("signature") && f.contains(name)),
        "failures: {:?}",
        result.failures
    );
}

/// An asset without a declared signature is refused: the update path cannot
/// bypass signature validation by omitting it.
#[test]
fn unsigned_asset_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let data = b"release payload\n";
    let name = "croc-darwin-arm64.tar.gz";
    write_file(dir.path(), name, data);
    let mut asset = asset_for(dir.path(), name, data);
    asset.signature = None;
    let manifest = manifest_for(asset);

    let result = verify_release_assets(&manifest, dir.path());
    assert!(!result.passed);
    assert!(
        result
            .failures
            .iter()
            .any(|f| f.contains("must declare a detached")),
        "failures: {:?}",
        result.failures
    );
}

/// A missing asset file fails the release with the asset named.
#[test]
fn missing_asset_file_fails_release() {
    let dir = tempfile::tempdir().unwrap();
    let data = b"release payload\n";
    let name = "croc-darwin-arm64.tar.gz";
    // The file is declared but never written.
    let manifest = manifest_for(asset_for(dir.path(), name, data));

    let result = verify_release_assets(&manifest, dir.path());
    assert!(!result.passed);
    assert!(
        result
            .failures
            .iter()
            .any(|f| f.contains(name) && f.contains("missing")),
        "failures: {:?}",
        result.failures
    );
}

/// Asset paths that escape the assets directory are rejected, so a
/// malicious or broken manifest cannot point the gate at arbitrary files.
#[test]
fn asset_path_escaping_assets_dir_is_rejected() {
    let dir = tempfile::tempdir().unwrap();
    let sibling = dir.path().join("sibling");
    fs::create_dir(&sibling).unwrap();
    let outside = write_file(&sibling, "outside.bin", b"outside");
    let data = fs::read(&outside).unwrap();
    let mut asset = asset_for(dir.path(), "croc-linux-amd64.tar.gz", &data);
    asset.path = PathBuf::from("../sibling/outside.bin");
    let manifest = manifest_for(asset);

    let result = verify_release_assets(&manifest, dir.path());
    assert!(!result.passed);
    assert!(
        result
            .failures
            .iter()
            .any(|f| f.contains("outside the assets directory")),
        "failures: {:?}",
        result.failures
    );
}

/// An empty release fails closed instead of vacuously passing.
#[test]
fn empty_manifest_fails_closed() {
    let dir = tempfile::tempdir().unwrap();
    let manifest = ReleaseManifest::new("0.3.0", ReleaseChannel::Nightly, vec![], "1.94.0", "");
    let result = verify_release_assets(&manifest, dir.path());
    assert!(!result.passed);
    assert!(
        result
            .failures
            .iter()
            .any(|f| f.contains("declares no assets")),
        "failures: {:?}",
        result.failures
    );
}

// ---------------------------------------------------------------------------
// Manifest schema
// ---------------------------------------------------------------------------

/// A full manifest round-trips through JSON without losing a field,
/// including `None` signatures; unknown fields are rejected.
#[test]
fn manifest_json_round_trips() {
    for channel in [
        ReleaseChannel::Stable,
        ReleaseChannel::Beta,
        ReleaseChannel::Nightly,
    ] {
        let signed = ReleaseAsset {
            name: "croc-darwin-arm64.tar.gz".to_string(),
            path: PathBuf::from("croc-darwin-arm64.tar.gz"),
            checksum_sha256: "a".repeat(64),
            signature: Some("croc-darwin-arm64.tar.gz.sig".to_string()),
        };
        let unsigned = ReleaseAsset {
            signature: None,
            ..signed.clone()
        };
        let manifest = ReleaseManifest::new(
            "0.3.0",
            channel,
            vec![signed, unsigned],
            "1.94.0",
            "notes\nline two",
        );

        let json = serde_json::to_string_pretty(&manifest).unwrap();
        let back: ReleaseManifest = serde_json::from_str(&json).unwrap();
        assert_eq!(
            manifest, back,
            "round-trip must preserve every field ({channel})"
        );

        let unknown_field = serde_json::from_str::<ReleaseManifest>(
            &json.replace("\"release_notes\"", "\"unknown_field\""),
        );
        assert!(
            unknown_field.is_err(),
            "unknown manifest fields must be rejected"
        );
    }
}

/// Wire names for the channel are exactly the lowercase canonical names.
#[test]
fn channel_wire_names_are_lowercase() {
    let channel: ReleaseChannel = serde_json::from_value(json!("stable")).unwrap();
    assert_eq!(channel, ReleaseChannel::Stable);
    let channel: ReleaseChannel = serde_json::from_value(json!("beta")).unwrap();
    assert_eq!(channel, ReleaseChannel::Beta);
    let channel: ReleaseChannel = serde_json::from_value(json!("nightly")).unwrap();
    assert_eq!(channel, ReleaseChannel::Nightly);
    assert!(serde_json::from_value::<ReleaseChannel>(json!("canary")).is_err());

    let value = serde_json::to_value(ReleaseChannel::Nightly).unwrap();
    assert_eq!(value, json!("nightly"));
}

/// Parsing accepts the three canonical names (trimmed, case-insensitive)
/// and rejects anything else.
#[test]
fn channel_parsing_stable_beta_nightly() {
    assert_eq!(
        "stable".parse::<ReleaseChannel>().unwrap(),
        ReleaseChannel::Stable
    );
    assert_eq!(
        "beta".parse::<ReleaseChannel>().unwrap(),
        ReleaseChannel::Beta
    );
    assert_eq!(
        "nightly".parse::<ReleaseChannel>().unwrap(),
        ReleaseChannel::Nightly
    );
    assert_eq!(
        " STABLE ".parse::<ReleaseChannel>().unwrap(),
        ReleaseChannel::Stable
    );
    assert_eq!(
        "Nightly".parse::<ReleaseChannel>().unwrap(),
        ReleaseChannel::Nightly
    );

    for bad in ["", "canary", "stable-2", "rc"] {
        assert!(
            bad.parse::<ReleaseChannel>().is_err(),
            "{bad:?} must be rejected"
        );
    }
}

/// The display form matches the canonical wire names.
#[test]
fn channel_display_matches_wire_names() {
    assert_eq!(ReleaseChannel::Stable.to_string(), "stable");
    assert_eq!(ReleaseChannel::Beta.to_string(), "beta");
    assert_eq!(ReleaseChannel::Nightly.to_string(), "nightly");
}
