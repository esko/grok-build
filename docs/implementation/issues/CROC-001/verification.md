# CROC-001 verification record

Status: accepted

Verified: 2026-08-05

Fork point: `ed6d543643628663873c5de28298e022ed634238`

## Deterministic results

| Check | Exact command | Result |
|---|---|---|
| Fork identity | `git rev-parse HEAD` | Exit 0; exact fork point above. |
| Remote boundary | `git remote -v` | Exit 0; `upstream` fetch URL is xAI Grok Build, push URL is `DISABLED`; no `origin`. |
| Workspace shape | `cargo metadata --no-deps --format-version 1 \| jq '.packages \| length'` | Exit 0; 81 packages. |
| Workflow behavior | `cargo test -p xai-workflow --quiet` | Exit 0; 59 passed, 0 failed. Includes replay divergence, torn-tail restoration, pause/cancel, budget and host-call bounds. |
| Built-in orchestrator | `cargo test -p xai-grok-agent orchestrator --quiet` | Exit 0; 2 passed, 0 failed, 573 filtered. |
| Hashline behavior | `cargo test -p xai-grok-tools --lib grok_build_hashline:: --quiet` | Exit 0; 210 passed, 0 failed, 2,695 filtered. |
| Worktree resume isolation | `cargo test -p xai-grok-shell --lib create_worktree_for_resume_produces_independent_worktree --quiet` | Exit 101 before test execution in unchanged `sqlite-vec 0.1.7-alpha.2`; same Alpine/musl C portability failure classified below. |
| Manifest parse | `jq empty docs/implementation/baselines/upstream-manifest.json` | Exit 0. |
| Manifest source paths | Extract every JSON string beginning with `crates/` or `Cargo.toml`, sort uniquely, and test each with `test -e` | Exit 0; no missing paths. |

The focused tests exercise the upstream implementation directly. They do not make live provider
calls and do not depend on model confidence.

## Installed build prerequisites

| Probe | Result |
|---|---|
| `rustc --version` | Exit 0; `rustc 1.94.0 (4a4ef493e 2026-03-02)`. |
| `dotslash --version` | Exit 0; `DotSlash 0.5.7`. |
| `./bin/protoc --version` | Exit 0; `libprotoc 29.3`. |
| `bwrap --version` | Exit 0; `bubblewrap 0.11.0`. |

## Environment and composition-root finding

The actual capability probe was:

```text
bwrap --unshare-user --ro-bind / / /bin/true
```

It exited 1 with: `Creating new namespace failed, likely because the kernel does not support user
namespaces. bwrap must be installed setuid on such systems.` C1 therefore uses worktree/process
isolation. This is retained as an environment limitation for the resource-scheduler milestone.

The README-prescribed `cargo check -p xai-grok-pager-bin` was also executed using the pinned
toolchain. It exited 101 while compiling the unchanged upstream dependency
`sqlite-vec 0.1.7-alpha.2`: its C amalgamation uses BSD `u_int8_t`, `u_int16_t`, and `u_int64_t`
aliases that are unavailable under this Alpine/musl host, then conflicts with `<stdint.h>` types.
The focused Rust crates above pass. This target-specific upstream dependency failure is classified
as build infrastructure/portability evidence, not repaired as a Croc source defect under CROC-001.

The exact upstream worktree tests
`create_worktree_for_resume_produces_independent_worktree` and
`cleanup_worktree_on_failure_removes_created_worktree` exist in
`crates/codegen/xai-grok-shell/src/session/worktree.rs`. The first was selected with the focused
command in the results table, but Cargo failed in `sqlite-vec` before it could execute any shell
test. The second has the same package build prerequisite and was therefore not redundantly invoked.
This record cites the tests as upstream coverage visible in source, not as locally passing evidence.

## Absence probes

- A runtime-scoped search for `croc`, C1 type names, `jobs_core`, and `owner_epoch` across Rust and
  Cargo sources returned zero paths.
- A scoped search for a `ProjectRegistry` type returned zero paths.
- The bounded upstream `AgentOpts` definition contains no `project_id` or `cwd`; the workflow host
  has `cwd: None` in its `SubagentRequest` construction.

These probes support only the gaps stated in the inventory; they are not claims about unrelated
future reference documentation.

## Reviewer findings repaired

- Split the 1,024-item per-call validation bound from the 16-agent live concurrency limit and
  recorded the 2,048 maximum attempted runs with one schema retry.
- Marked `max_output_tokens` as deprecated and ignored, with logical agent calls as the actual
  workflow budget.
- Enumerated all 12 `BuiltinAgentName` variants.
- Added the missing 10,000-entry journal bound and source-evidence paths to the machine manifest.
- Added scoped, reproducible evidence for absence and environment claims.

## Remaining risks

- A complete composition-root check is unavailable on this Alpine/musl host without changing the
  pinned upstream dependency or build environment. No such change is authorized in this inventory
  issue.
- Focused `xai-grok-shell` worktree tests are likewise unexecutable on this host because the package
  build stops at the same unchanged `sqlite-vec` C dependency before test execution.
- Bubblewrap sandboxing is unavailable here. Worktree/process isolation is not equivalent to a
  kernel namespace and must not be represented as one.

Rollback remains deletion of CROC-001 governance, inventory, and verification artifacts; no
upstream runtime source changed.
