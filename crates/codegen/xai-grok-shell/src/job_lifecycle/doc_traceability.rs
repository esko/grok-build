//! CROC-058 documentation traceability and completeness checks.
//!
//! Keeps architecture decisions, specifications, CLI/configuration
//! reference, examples, and issue delivery synchronized. This module owns
//! the deterministic, in-process check surface:
//!
//! - [`extract_links`] / [`extract_links_from_file`]: markdown link
//!   extraction (inline, reference-style, anchor-only) with 1-based line
//!   numbers, skipping fenced code blocks, images, and external URLs.
//! - [`check_links`] / [`check_docs`]: broken-link classification — target
//!   missing ([`LinkFailure::NotFound`]), anchor absent
//!   ([`LinkFailure::InvalidAnchor`]), or target not committed to git
//!   ([`LinkFailure::NotCommitted`]).
//! - [`check_adr_traceability`]: one [`AdrMapping`] per ADR under
//!   `croc-project-plan-final/docs/06-adrs/` mapping the accepted decision
//!   to its implementation issues (`docs/implementation/issues/*/intent.md`
//!   naming the ADR id) and their verification evidence
//!   (`verification.md` records).
//! - [`extract_capability_statuses`]: maturity of each documented
//!   capability (`Implemented` / `Experimental` / `Postponed`) parsed from
//!   the ADR index sections, with its sourcing issue.
//!
//! Everything here is read-only and deterministic: ADR mappings and issue
//! lists are sorted, capability statuses follow ADR index order, and git is
//! only queried read-only via `git ls-files` (waited, never spawned
//! detached) to detect uncommitted targets.

use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::OnceLock;

use regex::Regex;

/// A markdown link extracted from a documentation file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DocLink {
    /// File the link appears in, repo-relative when known; empty when the
    /// link was extracted from raw markdown text via [`extract_links`].
    pub source_file: PathBuf,
    /// Target path exactly as written in the link, relative to the source
    /// file's directory; empty for anchor-only links (`[x](#sec)`).
    pub target_file: PathBuf,
    /// Fragment anchor after `#`, when present.
    pub anchor: Option<String>,
    /// 1-based line number of the link in the source file.
    pub line_number: usize,
}

/// Why a doc link is broken.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LinkFailure {
    /// The target file does not exist on disk.
    NotFound,
    /// The target file exists but does not contain the referenced anchor.
    InvalidAnchor,
    /// The target file exists but is not committed to the repository.
    NotCommitted,
}

/// A broken doc link with the reason it fails.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BrokenLink {
    /// The offending link, including its source file and line number.
    pub link: DocLink,
    /// Why the link is broken.
    pub reason: LinkFailure,
}

/// One ADR and its implementation trace.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AdrMapping {
    /// ADR file, repo-relative (e.g. `croc-project-plan-final/docs/06-adrs/ADR-0023-....md`).
    pub adr_file: PathBuf,
    /// Sorted issue ids whose `intent.md` names the ADR id
    /// (e.g. `CROC-024`); empty when the ADR has no implementation issue.
    pub implementation_issues: Vec<String>,
    /// Sorted repo-relative verification records of the implementing
    /// issues that have one (`docs/implementation/issues/<issue>/verification.md`).
    pub verification_evidence: Vec<String>,
}

impl AdrMapping {
    /// Whether the ADR is mapped to at least one implementation issue.
    /// An accepted ADR with no implementation issue is flagged here.
    pub fn is_implemented(&self) -> bool {
        !self.implementation_issues.is_empty()
    }

    /// Whether at least one implementing issue carries a verification record.
    pub fn has_verification(&self) -> bool {
        !self.verification_evidence.is_empty()
    }
}

/// Maturity of a documented capability.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CapabilityState {
    /// The capability is delivered and part of the supported surface.
    Implemented,
    /// The capability is opt-in and still being calibrated.
    Experimental,
    /// The capability is explicitly not an implementation commitment.
    Postponed,
}

/// One documented capability with its maturity and sourcing issue.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CapabilityStatus {
    /// Capability name, e.g. `Use current xAI Grok Build as permanent upstream`.
    pub name: String,
    /// Maturity state.
    pub status: CapabilityState,
    /// First (sorted) issue whose intent names the ADR, or empty when none.
    pub source_issue: String,
}

fn inline_link_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r"!?\[[^\[\]]*\]\(\s*([^)]*?)\s*\)").expect("valid inline link regex")
    })
}

fn reference_link_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r"!?\[([^\[\]]+)\]\[([^\[\]]*)\]").expect("valid reference link regex")
    })
}

fn reference_definition_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r"^\[([^\[\]]+)\]:\s*(.+?)\s*$").expect("valid reference definition regex")
    })
}

fn explicit_anchor_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r"^\s*\{#([a-zA-Z0-9_-]+)\}\s*$").expect("valid explicit anchor regex")
    })
}

fn html_anchor_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r#"<(?:a|div|span)[^>]*\b(?:name|id)\s*=\s*"([^"]+)""#)
            .expect("valid html anchor regex")
    })
}

fn adr_id_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"ADR-\d{4}").expect("valid ADR id regex"))
}

fn capability_line_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r"^-\s+\[(ADR-\d{4}):\s*(.+?)\]\(([^)]+)\)")
            .expect("valid capability line regex")
    })
}

/// Parse the destination of one markdown link target into
/// `(path, anchor)`; `None` for external URLs or empty destinations.
fn parse_destination(raw: &str) -> Option<(String, Option<String>)> {
    let mut dest = raw.trim();
    if dest.starts_with('<') && dest.ends_with('>') {
        dest = &dest[1..dest.len() - 1];
    }
    // Drop a trailing `"title"` / `'title'` / `(title)` on inline links.
    if let Some((path, _)) = dest.split_once(char::is_whitespace) {
        dest = path;
    }
    if dest.is_empty()
        || dest.contains("://")
        || dest.starts_with("mailto:")
        || dest.starts_with("data:")
        || dest.starts_with("javascript:")
    {
        return None;
    }
    match dest.split_once('#') {
        Some((path, anchor)) if !anchor.is_empty() => {
            Some((path.trim().to_string(), Some(anchor.to_string())))
        }
        Some((path, _)) => Some((path.trim().to_string(), None)),
        None => Some((dest.to_string(), None)),
    }
}

/// Extract every markdown link from `markdown` (inline, reference-style,
/// and anchor-only) with its 1-based line number. Links inside fenced code
/// blocks, images, and external URLs are skipped; reference definitions
/// are resolved when they appear anywhere in the text. `source_file` is
/// left empty; use [`extract_links_from_file`] to attach the source path.
pub fn extract_links(markdown: &str) -> Vec<DocLink> {
    // Pass 1: collect reference-style definitions (`[ref]: target`).
    // Definitions inside fenced code blocks are not real links.
    let mut definitions: Vec<(String, String, Option<String>)> = Vec::new();
    let mut in_fence = false;
    for line in markdown.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with("```") || trimmed.starts_with("~~~") {
            in_fence = !in_fence;
            continue;
        }
        if in_fence {
            continue;
        }
        let Some(caps) = reference_definition_re().captures(trimmed) else {
            continue;
        };
        if let Some((path, anchor)) = parse_destination(&caps[2]) {
            definitions.push((caps[1].to_lowercase(), path, anchor));
        }
    }

    // Pass 2: scan lines for inline and reference-style links.
    let mut links = Vec::new();
    let mut in_fence = false;
    for (index, line) in markdown.lines().enumerate() {
        let line_number = index + 1;
        let trimmed = line.trim_start();
        if trimmed.starts_with("```") || trimmed.starts_with("~~~") {
            in_fence = !in_fence;
            continue;
        }
        if in_fence {
            continue;
        }
        for caps in inline_link_re().captures_iter(line) {
            if caps.get(0).is_some_and(|m| m.as_str().starts_with('!')) {
                continue;
            }
            if let Some((path, anchor)) = parse_destination(&caps[1]) {
                links.push(DocLink {
                    source_file: PathBuf::new(),
                    target_file: PathBuf::from(path),
                    anchor,
                    line_number,
                });
            }
        }
        for caps in reference_link_re().captures_iter(line) {
            if caps.get(0).is_some_and(|m| m.as_str().starts_with('!')) {
                continue;
            }
            let name = if caps[2].is_empty() {
                caps[1].to_lowercase()
            } else {
                caps[2].to_lowercase()
            };
            if let Some((path, anchor)) = definitions
                .iter()
                .find(|(ref_name, _, _)| ref_name == &name)
                .map(|(_, path, anchor)| (path.clone(), anchor.clone()))
            {
                links.push(DocLink {
                    source_file: PathBuf::new(),
                    target_file: PathBuf::from(path),
                    anchor,
                    line_number,
                });
            }
        }
    }
    links
}

/// Extract links from a file on disk, attaching the repo-relative source
/// path (falling back to the absolute path when outside `repo_root`).
pub fn extract_links_from_file(path: &Path, repo_root: &Path) -> Vec<DocLink> {
    let Ok(text) = fs::read_to_string(path) else {
        return Vec::new();
    };
    let source_file = path.strip_prefix(repo_root).unwrap_or(path).to_path_buf();
    extract_links(&text)
        .into_iter()
        .map(|mut link| {
            link.source_file = source_file.clone();
            link
        })
        .collect()
}

/// GFM-style heading slug: lowercase, keep `[a-z0-9 _-]`, drop other
/// punctuation, spaces become hyphens. `# A Heading` -> `a-heading`.
fn slugify(heading: &str) -> String {
    let mut out = String::new();
    for ch in heading.to_lowercase().chars() {
        if ch.is_alphanumeric() || ch == '-' || ch == '_' {
            out.push(ch);
        } else if ch.is_whitespace() {
            out.push('-');
        }
    }
    out
}

/// All anchor names a markdown text defines: heading slugs, explicit
/// `{#custom}` suffixes, and `<a name|id="...">` markers.
fn anchors_in(text: &str) -> HashSet<String> {
    let mut anchors = HashSet::new();
    for line in text.lines() {
        let trimmed = line.trim();
        let heading = trimmed
            .strip_prefix('#')
            .map(|rest| rest.trim_start_matches('#').trim());
        if let Some(heading) = heading {
            if let Some(caps) = explicit_anchor_re().captures(heading) {
                anchors.insert(caps[1].to_string());
            }
            let without_suffix = explicit_anchor_re().replace(heading, "").trim().to_string();
            if !without_suffix.is_empty() {
                anchors.insert(slugify(&without_suffix));
            }
        }
        for caps in html_anchor_re().captures_iter(trimmed) {
            anchors.insert(caps[1].to_string());
        }
    }
    anchors
}

/// Resolve the target file of a link against `repo_root`; `None` when the
/// link carries no source location to resolve from.
fn resolve_target(link: &DocLink, repo_root: &Path) -> Option<PathBuf> {
    let base = if link.source_file.as_os_str().is_empty() {
        repo_root.to_path_buf()
    } else if link.source_file.is_absolute() {
        link.source_file.parent()?.to_path_buf()
    } else {
        repo_root.join(&link.source_file).parent()?.to_path_buf()
    };
    if link.target_file.as_os_str().is_empty() {
        // Anchor-only link: the anchor lives in the source file itself.
        let name = link.source_file.file_name()?;
        Some(base.join(name))
    } else {
        Some(base.join(&link.target_file))
    }
}

/// Whether `target` (repo-relative) is committed to the git repository at
/// `repo_root`. Returns `true` when the root is not a git repository or
/// git cannot be queried, so a plain docs tree never hard-fails.
fn is_committed(repo_root: &Path, target: &Path) -> bool {
    let Ok(output) = Command::new("git")
        .arg("-C")
        .arg(repo_root)
        .args(["ls-files", "--error-unmatch", "--"])
        .arg(target)
        .output()
    else {
        return true;
    };
    // 0: tracked; 1: not tracked; 128: not a git repository (skip).
    output.status.code() == Some(0) || output.status.code() == Some(128)
}

/// Check every link against `repo_root`: target existence, anchor
/// validity, and (for git repositories) commit status. Failure precedence
/// is `NotFound` > `InvalidAnchor` > `NotCommitted`.
pub fn check_links(links: &[DocLink], repo_root: &Path) -> Vec<BrokenLink> {
    let mut broken = Vec::new();
    for link in links {
        let Some(resolved) = resolve_target(link, repo_root) else {
            continue;
        };
        if !resolved.is_file() {
            broken.push(BrokenLink {
                link: link.clone(),
                reason: LinkFailure::NotFound,
            });
            continue;
        }
        if let Some(anchor) = &link.anchor {
            let Ok(text) = fs::read_to_string(&resolved) else {
                broken.push(BrokenLink {
                    link: link.clone(),
                    reason: LinkFailure::InvalidAnchor,
                });
                continue;
            };
            if !anchors_in(&text).contains(anchor) {
                broken.push(BrokenLink {
                    link: link.clone(),
                    reason: LinkFailure::InvalidAnchor,
                });
                continue;
            }
        }
        let Ok(target) = resolved.strip_prefix(repo_root) else {
            continue;
        };
        if !is_committed(repo_root, target) {
            broken.push(BrokenLink {
                link: link.clone(),
                reason: LinkFailure::NotCommitted,
            });
        }
    }
    broken
}

/// Check every markdown file under the three Croc-owned doc trees
/// (`docs/`, `croc-project-plan-final/docs/`, `croc-user-docs-final/docs/`).
/// This is the CI entry point: a non-empty result means broken links.
pub fn check_docs(repo_root: &Path) -> Vec<BrokenLink> {
    let mut links = Vec::new();
    for dir in [
        "docs",
        "croc-project-plan-final/docs",
        "croc-user-docs-final/docs",
    ] {
        let root = repo_root.join(dir);
        if !root.is_dir() {
            continue;
        }
        for entry in walkdir::WalkDir::new(&root)
            .into_iter()
            .filter_map(Result::ok)
        {
            let path = entry.path();
            if entry.file_type().is_file() && path.extension().is_some_and(|ext| ext == "md") {
                links.extend(extract_links_from_file(path, repo_root));
            }
        }
    }
    check_links(&links, repo_root)
}

/// All ADR files under `croc-project-plan-final/docs/06-adrs/` (excluding
/// `README.md`) with ids from front matter `id:` (fallback: the leading
/// digits of the `ADR-NNNN-...` filename).
fn adr_files(repo_root: &Path) -> Vec<(String, PathBuf)> {
    let adrs_dir = repo_root.join("croc-project-plan-final/docs/06-adrs");
    let Ok(entries) = fs::read_dir(&adrs_dir) else {
        return Vec::new();
    };
    let mut adrs = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        let Some(file_name) = path.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        if file_name == "README.md" || !file_name.ends_with(".md") {
            continue;
        }
        let id = fs::read_to_string(&path)
            .ok()
            .and_then(|text| {
                text.lines().find_map(|line| {
                    let trimmed = line.trim();
                    let id = trimmed.strip_prefix("id:")?.trim().trim_matches('"');
                    if adr_id_re().is_match(id) {
                        Some(id.to_string())
                    } else {
                        None
                    }
                })
            })
            .unwrap_or_else(|| {
                // Fallback: `ADR-NNNN-rest.md` -> `ADR-NNNN`.
                file_name
                    .strip_prefix("ADR-")
                    .and_then(|rest| {
                        let digits: String =
                            rest.chars().take_while(|c| c.is_ascii_digit()).collect();
                        (digits.len() == 4).then(|| format!("ADR-{digits}"))
                    })
                    .unwrap_or_default()
            });
        if !id.is_empty() {
            let rel = path.strip_prefix(repo_root).unwrap_or(&path).to_path_buf();
            adrs.push((id, rel));
        }
    }
    adrs
}

/// All issue intents under `docs/implementation/issues/` as
/// `(issue_id, text)` pairs, sorted by issue id.
fn issue_intents(repo_root: &Path) -> Vec<(String, String)> {
    let issues_dir = repo_root.join("docs/implementation/issues");
    let Ok(entries) = fs::read_dir(&issues_dir) else {
        return Vec::new();
    };
    let mut intents = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_dir() {
            continue;
        }
        let Some(issue_id) = path.file_name().and_then(|n| n.to_str()).map(String::from) else {
            continue;
        };
        let intent = path.join("intent.md");
        if let Ok(text) = fs::read_to_string(&intent) {
            intents.push((issue_id, text));
        }
    }
    intents.sort_by(|a, b| a.0.cmp(&b.0));
    intents
}

/// Issue ids whose intent text names `adr_id` on a word boundary.
fn issues_for_adr(adr_id: &str, intents: &[(String, String)]) -> Vec<String> {
    let Ok(pattern) = Regex::new(&format!(r"\b{}\b", regex::escape(adr_id))) else {
        return Vec::new();
    };
    intents
        .iter()
        .filter(|(_, text)| pattern.is_match(text))
        .map(|(issue_id, _)| issue_id.clone())
        .collect()
}

/// Map every ADR under `croc-project-plan-final/docs/06-adrs/` to its
/// implementation issues and their verification evidence. An ADR with no
/// implementation issue (an accepted decision nothing implements yet) is
/// flagged by an empty `implementation_issues` list — see
/// [`AdrMapping::is_implemented`].
pub fn check_adr_traceability(repo_root: &Path) -> Vec<AdrMapping> {
    let issues_dir = repo_root.join("docs/implementation/issues");
    let intents = issue_intents(repo_root);
    let mut mappings = Vec::new();
    for (adr_id, adr_file) in adr_files(repo_root) {
        let implementation_issues = issues_for_adr(&adr_id, &intents);
        let verification_evidence = implementation_issues
            .iter()
            .filter_map(|issue| {
                let evidence = issues_dir.join(issue).join("verification.md");
                evidence.is_file().then(|| {
                    evidence
                        .strip_prefix(repo_root)
                        .unwrap_or(&evidence)
                        .to_string_lossy()
                        .into_owned()
                })
            })
            .collect();
        mappings.push(AdrMapping {
            adr_file,
            implementation_issues,
            verification_evidence,
        });
    }
    mappings.sort_by(|a, b| a.adr_file.cmp(&b.adr_file));
    mappings
}

/// Extract capability maturity from the ADR index
/// (`croc-project-plan-final/docs/06-adrs/README.md`), the authoritative
/// source that distinguishes the three states. Section mapping:
/// `Accepted invariants` -> [`CapabilityState::Implemented`];
/// `Proposed implementation choices` and `Experimental decisions` ->
/// [`CapabilityState::Experimental`]; `Postponed decisions` ->
/// [`CapabilityState::Postponed`]. `source_issue` is the first (sorted)
/// issue whose intent names the ADR id, or empty.
pub fn extract_capability_statuses(repo_root: &Path) -> Vec<CapabilityStatus> {
    let readme = repo_root.join("croc-project-plan-final/docs/06-adrs/README.md");
    let Ok(text) = fs::read_to_string(&readme) else {
        return Vec::new();
    };
    let intents = issue_intents(repo_root);
    let mut statuses = Vec::new();
    let mut section: Option<CapabilityState> = None;
    for line in text.lines() {
        if let Some(heading) = line.trim().strip_prefix("## ") {
            section = match heading {
                "Accepted invariants" => Some(CapabilityState::Implemented),
                "Proposed implementation choices" | "Experimental decisions" => {
                    Some(CapabilityState::Experimental)
                }
                "Postponed decisions" => Some(CapabilityState::Postponed),
                _ => None,
            };
            continue;
        }
        let Some(caps) = capability_line_re().captures(line.trim()) else {
            continue;
        };
        let adr_id = caps[1].to_string();
        let name = caps[2].trim().to_string();
        let source_issue = issues_for_adr(&adr_id, &intents).into_iter().next();
        statuses.push(CapabilityStatus {
            name,
            status: section.unwrap_or(CapabilityState::Experimental),
            source_issue: source_issue.unwrap_or_default(),
        });
    }
    statuses
}
