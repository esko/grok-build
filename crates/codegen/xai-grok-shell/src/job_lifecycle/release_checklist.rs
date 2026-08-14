//! CROC-057 release readiness checklist.
//!
//! A deterministic, in-process release gate: [`release_checklist`] builds
//! the items a release must satisfy before shipping (documentation,
//! tests, security, compatibility), and [`verify_release_readiness`]
//! reports exactly which items are not yet satisfied.
//!
//! The checks are read-only filesystem probes against the repository:
//! release docs exist, key markers are present, the generated reference
//! layer (CROC-073) and its drift gate exist. Nothing here makes network
//! or provider calls, and the module is standalone (std only) so it can
//! compile and test even where sibling `job_lifecycle` modules are not yet
//! integrated.
//!
//! The human-facing companion is `docs/release/RELEASE-CHECKLIST.md`,
//! which mirrors these items; the markdown is the checklist people read,
//! this module is the checklist machines run.

use std::fs;
use std::path::{Path, PathBuf};

/// A deterministic probe that computes a checklist item's `verified` flag.
///
/// Probes are data, not closures: each variant names the file and, for
/// marker checks, the required content. They are read-only, pure given
/// the filesystem, and fail closed (a missing or unreadable file is never
/// verified).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ReleaseCheck {
    /// `root/<file>` must exist as a file.
    FileExists(&'static str),
    /// Every `root/<file>` must exist as a file.
    FilesExist(&'static [&'static str]),
    /// `root/<file>` must exist and its bytes must contain `needle`.
    FileContains { file: &'static str, needle: &'static str },
}

impl ReleaseCheck {
    /// Run the probe against `root`.
    pub fn check(&self, root: &Path) -> bool {
        match self {
            ReleaseCheck::FileExists(file) => root.join(file).is_file(),
            ReleaseCheck::FilesExist(files) => files
                .iter()
                .all(|file| root.join(file).is_file()),
            ReleaseCheck::FileContains { file, needle } => {
                match fs::read(root.join(file)) {
                    Ok(bytes) => bytes
                        .windows(needle.len())
                        .any(|window| window == needle.as_bytes()),
                    Err(_) => false,
                }
            }
        }
    }
}

/// The full release readiness checklist.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReleaseChecklist {
    /// All items, in stable construction order.
    pub items: Vec<ChecklistItem>,
}

/// One release checklist item.
///
/// `verified` is computed by running [`ChecklistItem::check`] against the
/// repository root when the item is built; it is public so callers can
/// render the checklist without re-running probes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChecklistItem {
    /// Release area: one of `docs`, `tests`, `security`, `compat`.
    pub category: String,
    /// A concrete, actionable description of what must be true.
    pub description: String,
    /// Whether the item's probe passed on the current tree.
    pub verified: bool,
    /// The deterministic probe that computed `verified`.
    pub check: ReleaseCheck,
}

impl ChecklistItem {
    /// Build one item and run its probe against `root` immediately.
    pub fn new(
        category: impl Into<String>,
        description: impl Into<String>,
        check: ReleaseCheck,
        root: &Path,
    ) -> Self {
        Self {
            category: category.into(),
            description: description.into(),
            verified: check.check(root),
            check,
        }
    }
}

/// The full release readiness checklist for the repository containing the
/// current crate, with every item's `verified` flag already computed.
pub fn release_checklist() -> ReleaseChecklist {
    release_checklist_for_root(&repository_root())
}

/// Build the checklist against an explicit repository root. Used by tests
/// to probe partial trees; also useful for tooling that stages a release
/// from a checkout elsewhere on disk.
#[doc(hidden)]
pub fn release_checklist_for_root(root: &Path) -> ReleaseChecklist {
    let items = vec![
        ChecklistItem::new(
            "docs",
            "User guide exists: docs/release/user-guide.md",
            ReleaseCheck::FileExists("docs/release/user-guide.md"),
            root,
        ),
        ChecklistItem::new(
            "docs",
            "Config reference exists: docs/release/config-reference.md",
            ReleaseCheck::FileExists("docs/release/config-reference.md"),
            root,
        ),
        ChecklistItem::new(
            "docs",
            "Worked examples exist: docs/release/examples.md",
            ReleaseCheck::FileExists("docs/release/examples.md"),
            root,
        ),
        ChecklistItem::new(
            "docs",
            "Upgrade path exists: docs/release/upgrade-path.md",
            ReleaseCheck::FileExists("docs/release/upgrade-path.md"),
            root,
        ),
        ChecklistItem::new(
            "docs",
            "Release checklist exists: docs/release/RELEASE-CHECKLIST.md",
            ReleaseCheck::FileExists("docs/release/RELEASE-CHECKLIST.md"),
            root,
        ),
        ChecklistItem::new(
            "docs",
            "Generated reference layer present (CROC-073): docs/generated/README.md and manifest.json",
            ReleaseCheck::FilesExist(&[
                "docs/generated/README.md",
                "docs/generated/manifest.json",
            ]),
            root,
        ),
        ChecklistItem::new(
            "tests",
            "Reference drift gate exists: crates/codegen/xai-grok-docs-gen/tests/drift.rs",
            ReleaseCheck::FileExists("crates/codegen/xai-grok-docs-gen/tests/drift.rs"),
            root,
        ),
        ChecklistItem::new(
            "tests",
            "Release checklist test suite exists: job_lifecycle/tests/release_checklist_tests.rs",
            ReleaseCheck::FileExists(
                "crates/codegen/xai-grok-shell/src/job_lifecycle/tests/release_checklist_tests.rs",
            ),
            root,
        ),
        ChecklistItem::new(
            "tests",
            "Release checklist tests are declared in job_lifecycle/tests/mod.rs",
            ReleaseCheck::FileContains {
                file: "crates/codegen/xai-grok-shell/src/job_lifecycle/tests/mod.rs",
                needle: "mod release_checklist_tests;",
            },
            root,
        ),
        ChecklistItem::new(
            "security",
            "The jobs_core gate is documented: user-guide.md mentions croc.jobs_core",
            ReleaseCheck::FileContains {
                file: "docs/release/user-guide.md",
                needle: "croc.jobs_core",
            },
            root,
        ),
        ChecklistItem::new(
            "security",
            "Gate fail-closed behavior is documented: config-reference.md mentions \"fails closed\"",
            ReleaseCheck::FileContains {
                file: "docs/release/config-reference.md",
                needle: "fails closed",
            },
            root,
        ),
        ChecklistItem::new(
            "security",
            "The release checklist covers security: RELEASE-CHECKLIST.md contains a security section",
            ReleaseCheck::FileContains {
                file: "docs/release/RELEASE-CHECKLIST.md",
                needle: "security",
            },
            root,
        ),
        ChecklistItem::new(
            "compat",
            "Upgrade path documents rollback: upgrade-path.md mentions \"rollback\"",
            ReleaseCheck::FileContains {
                file: "docs/release/upgrade-path.md",
                needle: "rollback",
            },
            root,
        ),
        ChecklistItem::new(
            "compat",
            "Upgrade path documents the no-migration rule for .grok content: upgrade-path.md mentions \".grok\"",
            ReleaseCheck::FileContains {
                file: "docs/release/upgrade-path.md",
                needle: ".grok",
            },
            root,
        ),
        ChecklistItem::new(
            "compat",
            "Upgrade path links the upstream maintenance strategy",
            ReleaseCheck::FileContains {
                file: "docs/release/upgrade-path.md",
                needle: "upstream-maintenance",
            },
            root,
        ),
    ];
    ReleaseChecklist { items }
}

/// The release readiness gate.
///
/// Returns `Ok(())` when every checklist item is verified, otherwise
/// `Err` with one entry per unverified item: `"<category>: <description>"`.
pub fn verify_release_readiness() -> Result<(), Vec<String>> {
    let checklist = release_checklist();
    let unverified: Vec<String> = checklist
        .items
        .iter()
        .filter(|item| !item.verified)
        .map(|item| format!("{}: {}", item.category, item.description))
        .collect();
    if unverified.is_empty() {
        Ok(())
    } else {
        Err(unverified)
    }
}

/// Every release area a checklist must cover, in canonical order.
pub const RELEASE_CATEGORIES: [&str; 4] = ["docs", "tests", "security", "compat"];

// ---------------------------------------------------------------------------
// Repository root resolution
// ---------------------------------------------------------------------------

/// Locate the repository root by walking up from the crate manifest dir.
///
/// `CARGO_MANIFEST_DIR` is the crate's manifest directory at compile time,
/// i.e. `<root>/crates/codegen/xai-grok-shell`. The repository root is the
/// first ancestor that contains both a `Cargo.toml` (workspace) and a
/// `docs` directory. If no such ancestor exists (for example a vendored
/// build outside the checkout), the manifest dir itself is returned and
/// every probe fails closed — a release gate must never silently pass.
fn repository_root() -> PathBuf {
    let manifest_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    for ancestor in manifest_dir.ancestors().take(12) {
        if ancestor.join("Cargo.toml").is_file() && ancestor.join("docs").is_dir() {
            return ancestor.to_path_buf();
        }
    }
    manifest_dir
}
