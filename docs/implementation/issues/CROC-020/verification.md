# CROC-020 verification record

Status: focused verification passed; composition verification blocked by unchanged upstream
`sqlite-vec`/musl failure and host resource exhaustion; neutral review completed

## Exact commands

```sh
cargo test -p xai-grok-config --lib croc_project_registry -- --nocapture
cargo test -p xai-grok-config --lib croc_jobs_core_gate -- --nocapture
cargo test -p xai-grok-pager --lib croc_projects_cli -- --nocapture
cargo test -p xai-grok-pager-bin --bin croc croc_projects -- --nocapture
cargo test -p xai-grok-pager --lib app::cli::tests -- --nocapture
cargo test -p xai-grok-config --lib
cargo check -p xai-grok-pager --lib
git diff --check
```

## Required evidence

- The persisted registry is schema version 1, canonically ordered, mode 0600 on Unix, and unchanged
  after parse, validation, lock, or publication failure.
- Registration and resolution cover a repository path containing spaces; duplicate IDs and
  canonical roots; missing, regular non-Git, bare, and stale repositories; root and descendant cwd;
  `..` and symlink escapes; a sibling whose name shares the registered prefix; and a separate
  neighboring unregistered repository.
- Every successful resolved value contains the stable project ID, registered canonical root, and
  canonical cwd. No workflow spawn claim is made in this issue.
- Command string input normalizes to exact argv and canonical persistence emits arrays. Empty argv,
  empty executable, malformed quoting, and invalid command names fail closed.
- Repository-owned defaults fill only absent commands and can only narrow `auto_merge`,
  `max_parallel_writers`, and `allow_network`. Identity fields and unknown schema fields are rejected.
- Two stores contending for the registry lock cannot lose updates; a bounded lock timeout is surfaced
  as an error. Corrupt registry data is not overwritten and atomic-write temporary files do not
  become authoritative.
- The built-in feature gate is false; user config can enable it; project config has final precedence;
  malformed and symlinked gate inputs fail closed.
- `projects add|list|show|validate` parse under the `croc` executable identity, support deterministic
  text and JSON where declared, and reject `remove`/`policy`. Existing `grok` and `agent` parser tests
  remain unchanged.
- Project subcommands return without provider initialization, model loading, agent startup, or TUI
  startup. The primary checkout remains clean.

## Environment classification

The accepted baseline records that any target compiling the full `xai-grok-shell` dependency graph
may fail before Rust test execution on this Alpine/musl host in unchanged upstream
`sqlite-vec 0.1.7-alpha.2`. The focused registry/gate implementation is placed at the existing
configuration boundary so its deterministic core tests can execute independently. Any pager or
composition-root command stopped by `sqlite-vec` will be recorded separately as an infrastructure
limitation, not treated as Croc verification and not repaired in CROC-020.

No test or application behavior makes a provider call or application network request. Cargo fetched
locked test dependencies that were absent from the local cache during the pager-test attempt.

## Results

- `cargo test -p xai-grok-config --lib croc_project_registry -- --nocapture`: 15 passed, 0
  failed. This includes the audit regressions for explicit in-root `..`, unregistered neighboring
  repositories, hand-edited noncanonical roots, unknown registry fields, symlinked XDG Croc roots,
  and concurrent no-lost-update behavior.
- `cargo test -p xai-grok-config --lib croc_jobs_core_gate -- --nocapture`: 2 passed, 0 failed.
- `cargo test -p xai-grok-config --lib`: 198 passed, 0 failed.
- `cargo fmt --all`, `cargo fmt --all -- --check`, and `git diff --check`: exit 0 with no output.
- `cargo check -p xai-grok-pager --lib`: exit 101 before pager or Croc Rust compilation in
  unchanged `sqlite-vec 0.1.7-alpha.2`. The target was `x86_64-unknown-linux-musl`; its C
  amalgamation failed on unavailable BSD `u_int8_t`, `u_int16_t`, and `u_int64_t` aliases,
  conflicting standard integer typedefs, and the resulting bitmap pointer mismatches. This exactly
  reproduces the CROC-001/CROC-005 infrastructure limitation.
- `CARGO_NET_OFFLINE=true cargo test -p xai-grok-pager --lib croc_projects_cli -- --nocapture`
  initially exited 101 before build because locked dev dependency `alacritty_terminal` was absent
  from the local cache. The normal retry fetched only locked test dependencies and then exited 137
  after approximately 68 minutes of active compilation, with no diagnostic and before Rust test
  execution. Immediately before termination Cargo had four CPU-active `rustc` children compiling
  the unchanged full pager dependency graph, including `xai-grok-tools`, `xai-grok-agent`, and
  `xai-fast-worktree`; the exit is classified as host resource exhaustion, not a Croc test result.
  No provider was invoked.

The shell/pager/parser/bin focused tests are not claimed as passing. They share the full shell
dependency graph and remain subject to the same pre-test `sqlite-vec` failure. Their parser and
early-dispatch regressions are present for a compatible host or CI runner.
