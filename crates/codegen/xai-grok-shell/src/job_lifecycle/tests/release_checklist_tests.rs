//! CROC-057 release checklist tests: category coverage, actionable items,
//! clean-tree readiness, and fail-closed reporting.

use std::collections::HashSet;

use crate::croc::job_lifecycle::release_checklist::{RELEASE_CATEGORIES, verify_release_readiness};

/// Every required category is covered by at least one checklist item.
#[test]
fn checklist_covers_all_categories() {
    let checklist = crate::croc::job_lifecycle::release_checklist::release_checklist();
    let covered: HashSet<&str> = checklist
        .items
        .iter()
        .map(|item| item.category.as_str())
        .collect();
    let expected: HashSet<&str> = RELEASE_CATEGORIES.iter().copied().collect();
    assert_eq!(covered, expected, "every release category must be covered");
}

/// Every item has a concrete, non-placeholder description: non-empty,
/// trimmed, unique, and naming a deliverable rather than an aspiration.
#[test]
fn checklist_items_are_actionable() {
    let checklist = crate::croc::job_lifecycle::release_checklist::release_checklist();
    let mut seen = HashSet::new();
    for item in &checklist.items {
        let description = item.description.trim();
        assert!(
            !description.is_empty(),
            "item in category {} has an empty description",
            item.category
        );
        assert!(
            description.contains(':'),
            "item description must name a concrete deliverable: {description:?}"
        );
        for placeholder in ["TODO", "TBD", "todo", "lorem", "placeholder"] {
            assert!(
                !description.contains(placeholder),
                "placeholder text in item description: {description:?}"
            );
        }
        assert!(
            seen.insert(description.to_string()),
            "duplicate item description: {description:?}"
        );
    }
    assert!(checklist.items.len() >= RELEASE_CATEGORIES.len());
}

/// The release gate passes on the clean tree: every release doc and gate
/// file referenced by the checklist exists in this repository.
#[test]
fn verify_release_readiness_passes_on_clean_tree() {
    assert_eq!(
        verify_release_readiness(),
        Ok(()),
        "release docs in docs/release/ must exist and carry their markers"
    );
}

/// A tree missing a release doc fails the gate, and the error names the
/// unverified item with its category.
#[test]
fn unverified_items_are_reported_with_category() {
    let root = tempfile::tempdir().unwrap();
    let checklist = crate::croc::job_lifecycle::release_checklist::release_checklist_for_root(
        root.path(),
    );
    assert!(
        checklist.items.iter().all(|item| !item.verified),
        "an empty tree must fail every probe"
    );

    let unverified: Vec<String> = checklist
        .items
        .iter()
        .filter(|item| !item.verified)
        .map(|item| format!("{}: {}", item.category, item.description))
        .collect();
    assert!(
        unverified
            .iter()
            .any(|line| line.starts_with("docs: ") && line.contains("user-guide.md")),
        "missing user guide must be reported, got: {unverified:?}"
    );
}

/// Partial trees verify only what is present: a root with just the user
/// guide satisfies the user-guide item while the rest stays unverified.
#[test]
fn partial_tree_verifies_only_present_items() {
    let root = tempfile::tempdir().unwrap();
    let guide = root.path().join("docs/release/user-guide.md");
    std::fs::create_dir_all(guide.parent().unwrap()).unwrap();
    std::fs::write(&guide, "# Croc user guide\n\ncroc.jobs_core\n").unwrap();

    let checklist = crate::croc::job_lifecycle::release_checklist::release_checklist_for_root(
        root.path(),
    );
    let user_guide_item = checklist
        .items
        .iter()
        .find(|item| item.description.contains("user-guide.md"))
        .expect("user guide item exists");
    assert!(
        user_guide_item.verified,
        "a present user guide must be verified"
    );
    let config_item = checklist
        .items
        .iter()
        .find(|item| item.description.contains("config-reference.md"))
        .expect("config reference item exists");
    assert!(
        !config_item.verified,
        "a missing config reference must stay unverified"
    );
}

/// A marker probe fails closed on content absence: the file existing is
/// not enough when the load-bearing marker is missing.
#[test]
fn marker_probes_fail_closed_on_missing_content() {
    let root = tempfile::tempdir().unwrap();
    let guide = root.path().join("docs/release/user-guide.md");
    std::fs::create_dir_all(guide.parent().unwrap()).unwrap();
    std::fs::write(&guide, "# Croc user guide\n").unwrap();

    let checklist = crate::croc::job_lifecycle::release_checklist::release_checklist_for_root(
        root.path(),
    );
    let gate_item = checklist
        .items
        .iter()
        .find(|item| item.description.contains("jobs_core gate"))
        .expect("gate documentation item exists");
    assert!(
        !gate_item.verified,
        "user guide without the croc.jobs_core marker must not verify"
    );
}

/// The category set exposed by the module is the four documented areas.
#[test]
fn categories_are_docs_tests_security_compat() {
    assert_eq!(
        RELEASE_CATEGORIES,
        ["docs", "tests", "security", "compat"]
    );
    let checklist = crate::croc::job_lifecycle::release_checklist::release_checklist();
    assert!(!checklist.items.is_empty());
}
