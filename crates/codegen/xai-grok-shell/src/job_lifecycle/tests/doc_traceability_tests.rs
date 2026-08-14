//! Tests for the CROC-058 documentation traceability checks: link
//! extraction, broken-link classification, ADR-to-issue traceability, and
//! capability status extraction.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use crate::croc::job_lifecycle::doc_traceability::{
    CapabilityState, LinkFailure, check_adr_traceability, check_links, extract_capability_statuses,
    extract_links, extract_links_from_file,
};

fn write(root: &Path, rel: &str, contents: &str) {
    let path = root.join(rel);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, contents).unwrap();
}

fn fixture(root: &Path) {
    write(
        root,
        "docs/a.md",
        "# A Heading\n\n## Here\n\n[a](b.md)\n[c](b.md#a-heading)\n[g](#here)\n",
    );
    write(
        root,
        "docs/b.md",
        "# B Heading\n\n## A Heading\n\ncontent\n",
    );
}

fn git_available() -> bool {
    Command::new("git").arg("--version").output().is_ok()
}

#[test]
fn extract_links_parses_inline_reference_and_anchor_links() {
    let markdown = r#"
# Title

[inline](target.md)
[anchored](target.md#sec) and [ref-style][ref]

[ref]: ref-target.md
![image](image.png)
[external](https://example.com/a.md)
[in-file](#local-anchor)

```rust
[fenced](not-a-link.md)
```
"#;
    let links = extract_links(markdown);
    let targets: Vec<(&str, Option<&str>, usize)> = links
        .iter()
        .map(|l| {
            (
                l.target_file.to_str().unwrap(),
                l.anchor.as_deref(),
                l.line_number,
            )
        })
        .collect();
    assert!(targets.contains(&("target.md", None, 4)));
    assert!(targets.contains(&("target.md", Some("sec"), 5)));
    assert!(targets.contains(&("ref-target.md", None, 5)));
    assert!(targets.contains(&("", Some("local-anchor"), 10)));
    // Images, external URLs, and fenced content are skipped.
    assert!(!targets.iter().any(|(t, _, _)| *t == "image.png"));
    assert!(
        !targets
            .iter()
            .any(|(t, _, _)| *t == "https://example.com/a.md")
    );
    assert!(!targets.iter().any(|(t, _, _)| *t == "not-a-link.md"));
}

#[test]
fn valid_link_and_anchor_pass() {
    let dir = tempfile::tempdir().unwrap();
    fixture(dir.path());
    let links = extract_links_from_file(&dir.path().join("docs/a.md"), dir.path());
    assert_eq!(check_links(&links, dir.path()), Vec::new());
}

#[test]
fn broken_link_detected() {
    let dir = tempfile::tempdir().unwrap();
    write(dir.path(), "docs/a.md", "[missing](does-not-exist.md)\n");
    let links = extract_links_from_file(&dir.path().join("docs/a.md"), dir.path());
    let broken = check_links(&links, dir.path());
    assert_eq!(broken.len(), 1);
    assert_eq!(broken[0].reason, LinkFailure::NotFound);
    assert_eq!(broken[0].link.line_number, 1);
}

#[test]
fn missing_anchor_caught() {
    let dir = tempfile::tempdir().unwrap();
    write(
        dir.path(),
        "docs/a.md",
        "[bad](b.md#nope)\n[in-file](#nope)\n",
    );
    write(dir.path(), "docs/b.md", "# B Heading\n");
    let links = extract_links_from_file(&dir.path().join("docs/a.md"), dir.path());
    let broken = check_links(&links, dir.path());
    assert_eq!(broken.len(), 2);
    assert!(
        broken
            .iter()
            .all(|b| b.reason == LinkFailure::InvalidAnchor)
    );
}

#[test]
fn uncommitted_target_reported_not_committed() {
    if !git_available() {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let git_env = [
        ("GIT_CONFIG_GLOBAL", "/dev/null"),
        ("GIT_CONFIG_SYSTEM", "/dev/null"),
    ];
    let init = Command::new("git")
        .args(["-c", "init.defaultBranch=main", "init", "-q"])
        .arg(root)
        .envs(git_env)
        .output()
        .unwrap();
    assert!(init.status.success(), "git init failed: {init:?}");
    write(root, "docs/committed.md", "# Committed\n");
    Command::new("git")
        .arg("-C")
        .arg(root)
        .args(["add", "docs/committed.md"])
        .envs(git_env)
        .output()
        .unwrap();
    let commit = Command::new("git")
        .arg("-C")
        .arg(root)
        .args([
            "-c",
            "user.name=Doc Traceability Test",
            "-c",
            "user.email=doc-traceability@test.local",
            "-c",
            "commit.gpgsign=false",
            "commit",
            "-q",
            "-m",
            "init",
        ])
        .envs(git_env)
        .output()
        .unwrap();
    assert!(commit.status.success(), "git commit failed: {commit:?}");
    // Untracked target.
    write(root, "docs/untracked.md", "# Untracked\n");
    write(
        root,
        "docs/a.md",
        "[committed](committed.md)\n[untracked](untracked.md)\n",
    );
    let links = extract_links_from_file(&root.join("docs/a.md"), root);
    let broken = check_links(&links, root);
    assert_eq!(broken.len(), 1);
    assert_eq!(broken[0].reason, LinkFailure::NotCommitted);
    assert_eq!(broken[0].link.target_file, PathBuf::from("untracked.md"));
}

#[test]
fn adr_without_implementation_is_flagged() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    write(
        root,
        "croc-project-plan-final/docs/06-adrs/ADR-0099-unimplemented.md",
        "---\nid: ADR-0099\nstatus: accepted\n---\n\n# ADR-0099\n",
    );
    write(
        root,
        "croc-project-plan-final/docs/06-adrs/ADR-0098-implemented.md",
        "---\nid: ADR-0098\nstatus: accepted\n---\n\n# ADR-0098\n",
    );
    write(
        root,
        "croc-project-plan-final/docs/06-adrs/README.md",
        "# ADRs\n",
    );
    write(
        root,
        "docs/implementation/issues/CROC-098/intent.md",
        "# CROC-098\nImplements the ADR-0098 rules for fixtures.\n",
    );
    write(
        root,
        "docs/implementation/issues/CROC-098/verification.md",
        "# CROC-098 verification\n",
    );
    // No issue names ADR-0099.
    let mappings = check_adr_traceability(root);
    let unimplemented = mappings
        .iter()
        .find(|m| m.adr_file.to_string_lossy().contains("0099"))
        .unwrap();
    assert!(unimplemented.implementation_issues.is_empty());
    assert!(
        !unimplemented.is_implemented(),
        "ADR without implementation must be flagged"
    );
    let implemented = mappings
        .iter()
        .find(|m| m.adr_file.to_string_lossy().contains("0098"))
        .unwrap();
    assert_eq!(implemented.implementation_issues, vec!["CROC-098"]);
    assert_eq!(
        implemented.verification_evidence,
        vec!["docs/implementation/issues/CROC-098/verification.md"]
    );
    assert!(implemented.is_implemented());
    assert!(implemented.has_verification());
}

#[test]
fn capability_status_extraction() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    write(
        root,
        "croc-project-plan-final/docs/06-adrs/README.md",
        r#"# Architecture Decision Records

## Accepted invariants

- [ADR-0001: Use current xAI Grok Build as permanent upstream](ADR-0001-use-current-xai-grok-build-as-permanent-upstream.md)

## Proposed implementation choices

- [ADR-0015: Specify Git, PR, CI, and Merge Delivery](ADR-0015-specify-git-pr-ci-and-merge-delivery.md)

## Experimental decisions

- [ADR-0010: Scale populations by marginal verified yield](ADR-0010-scale-populations-by-marginal-verified-yield.md)

## Postponed decisions

- [ADR-0014: Postpone Morph and semantic memory](ADR-0014-postpone-morph-and-semantic-memory.md)
"#,
    );
    write(
        root,
        "docs/implementation/issues/CROC-999/intent.md",
        "# CROC-999\nFollows ADR-0001 exactly.\n",
    );
    let statuses = extract_capability_statuses(root);
    let names: Vec<(&str, CapabilityState)> = statuses
        .iter()
        .map(|s| (s.name.as_str(), s.status))
        .collect();
    assert!(names.contains(&(
        "Use current xAI Grok Build as permanent upstream",
        CapabilityState::Implemented
    )));
    assert!(names.contains(&(
        "Specify Git, PR, CI, and Merge Delivery",
        CapabilityState::Experimental
    )));
    assert!(names.contains(&(
        "Scale populations by marginal verified yield",
        CapabilityState::Experimental
    )));
    assert!(names.contains(&(
        "Postpone Morph and semantic memory",
        CapabilityState::Postponed
    )));
    // source_issue resolves to the issue naming the ADR.
    let implemented = statuses
        .iter()
        .find(|s| s.status == CapabilityState::Implemented)
        .unwrap();
    assert_eq!(implemented.source_issue, "CROC-999");
}
