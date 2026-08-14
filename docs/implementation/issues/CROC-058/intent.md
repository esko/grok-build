# CROC-058 intent — Documentation traceability and completeness

Status: in progress on `croc/integration`
Intent version: 1
Updated: 2026-08-07

## Objective

Keep architecture decisions, specifications, CLI/configuration reference, examples, and issue delivery synchronized. This slice ships the deterministic, in-process check surface: markdown link/anchor extraction with line numbers, broken-link classification (missing file, invalid anchor, uncommitted target), ADR-to-issue-to-evidence traceability, and capability maturity extraction (`implemented`/`experimental`/`postponed`) from the ADR index.

## Acceptance criteria

- `doc_traceability::extract_links(markdown)` returns every markdown link (inline, reference-style, anchor-only) with its 1-based line number, skipping fenced code blocks, images, and external URLs.
- `doc_traceability::check_links(links, repo_root)` classifies each broken link as `NotFound` (target file missing), `InvalidAnchor` (file exists, anchor absent), or `NotCommitted` (file exists but not tracked by git); a valid link with a valid `#anchor` passes.
- `doc_traceability::check_adr_traceability(repo_root)` returns one `AdrMapping { adr_file, implementation_issues, verification_evidence }` per ADR under `croc-project-plan-final/docs/06-adrs/`; an accepted ADR with no referencing issue intent is flagged (`implementation_issues` empty), and the verification record of each implementing issue is listed as evidence when present.
- `doc_traceability::extract_capability_statuses(repo_root)` maps the ADR index sections (accepted invariants / proposed choices / experimental decisions / postponed decisions) to `Implemented` / `Experimental` / `Postponed` capability statuses, each with its sourcing issue when one exists.
- Relevant tests, telemetry, documentation, and rollback/disable path are included.

## Constraints

- Mutable scope: `crates/codegen/xai-grok-shell/src/job_lifecycle/{doc_traceability.rs, mod.rs}`, `crates/codegen/xai-grok-shell/src/job_lifecycle/tests/{doc_traceability_tests.rs, mod.rs}`, and `docs/implementation/issues/CROC-058/`.
- No new dependencies: `regex`, `walkdir`, `tempfile` are already workspace dependencies of `xai-grok-shell`.
- No network, no provider calls; git is only queried read-only via `git ls-files` (waited, never spawned detached) to detect uncommitted targets.
- Deterministic output: ADR mappings and issue lists are sorted; capability statuses follow ADR index order.
- Do not modify any documentation content in this issue; the check surface only reads.

## Explicit exclusions

- No CI workflow file, no `just`/script wiring (the checker is a library surface CI can call).
- No code-fence, generated-reference drift, manifest-coverage, or unfinished-ending checks in this slice (later CROC-058 work).
- No mutation/repair of broken links; the checker reports only.
- No crawling of `.worktrees/`, `third_party/`, `fixtures/`, or upstream docs outside the three Croc doc trees.

## Decisions

- `extract_links` takes only the markdown text and returns links with an empty `source_file`; `extract_links_from_file(path, repo_root)` fills `source_file` with the repo-relative path so `check_links` can resolve relative targets against `repo_root`.
- Target resolution: relative targets resolve against the source file's directory under `repo_root`; anchor-only links (`[x](#sec)`) are checked against the source file itself.
- Anchor validity uses GFM-style heading slugification (lowercase, punctuation stripped, spaces to hyphens), explicit `{#custom}` suffixes, and `<a name|id="...">` markers.
- `NotCommitted` is reported only when the repo is a git repository and the target is untracked; non-git or unresolvable states pass silently so the checker never hard-fails a plain docs tree.
- ADR ids come from front matter `id:` (fallback: leading digits of the `ADR-NNNN-` filename); issue intents mentioning the id on a word boundary map the ADR to issues; each mapped issue's `verification.md` is the evidence.
- Capability maturity is extracted from the ADR index (`06-adrs/README.md`) sections, the only authoritative source that distinguishes the three states; `source_issue` is the first (sorted) issue whose intent names the ADR.

## Open product questions

- Whether the link checker should also verify undefined reference-style links and duplicate headings (they are currently skipped/ignored).
- Whether CI should run the checker as a cargo test binary or a dedicated `croc docs check` command when CROC-057 defines the CLI reference surface.
