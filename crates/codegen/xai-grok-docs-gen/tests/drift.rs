//! CROC-073 drift gate: generated files must be byte-equal to generator output.
//! CI fails on drift. Run `cargo run -p xai-grok-docs-gen` to regenerate.

use std::path::PathBuf;

#[test]
fn generated_files_are_not_drifted() {
    let manifest_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let out_dir = manifest_dir.join("../../..").join("docs/generated");
    let out_dir = if let Ok(canonical) = out_dir.canonicalize() {
        canonical
    } else {
        out_dir
    };
    let generated = xai_grok_docs_gen::generate_all();
    let mut mismatches = Vec::new();
    let mut missing = Vec::new();
    for file in &generated {
        let path = out_dir.join(&file.relative_path);
        let existing = match std::fs::read_to_string(&path) {
            Ok(content) => content,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                missing.push(file.relative_path.display().to_string());
                continue;
            }
            Err(e) => panic!("failed to read {}: {e}", path.display()),
        };
        if existing != file.content {
            let existing_bytes = existing.as_bytes();
            let expected_bytes = file.content.as_bytes();
            let diff_at = existing_bytes
                .iter()
                .zip(expected_bytes.iter())
                .position(|(a, b)| a != b)
                .unwrap_or_else(|| existing_bytes.len().min(expected_bytes.len()));
            mismatches.push(format!("{}: byte mismatch at offset {} (expected {} bytes, found {} bytes). Run `cargo run -p xai-grok-docs-gen` to regenerate.", file.relative_path.display(), diff_at, expected_bytes.len(), existing_bytes.len()));
        }
    }
    if !missing.is_empty() || !mismatches.is_empty() {
        let mut msg = String::new();
        if !missing.is_empty() {
            msg.push_str("missing generated files:\n");
            for m in &missing {
                msg.push_str(&format!("  - {m}\n"));
            }
        }
        if !mismatches.is_empty() {
            msg.push_str("drifted generated files (run `cargo run -p xai-grok-docs-gen`):\n");
            for m in &mismatches {
                msg.push_str(&format!("  - {m}\n"));
            }
        }
        panic!("{msg}");
    }
}

#[test]
fn generate_is_deterministic() {
    let first = xai_grok_docs_gen::generate_all();
    let second = xai_grok_docs_gen::generate_all();
    assert_eq!(first.len(), second.len(), "file count must be stable");
    for (a, b) in first.iter().zip(second.iter()) {
        assert_eq!(a.relative_path, b.relative_path);
        assert_eq!(
            a.content,
            b.content,
            "non-deterministic output for {}",
            a.relative_path.display()
        );
    }
}
