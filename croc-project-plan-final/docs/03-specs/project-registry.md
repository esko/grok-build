# Project Registry Specification

## Example

```toml
[[project]]
id = "api"
path = "/work/acme-api"
default_branch = "main"
risk = "medium"

[project.commands]
test = ["cargo test --workspace"]
lint = ["cargo clippy --workspace --all-targets -- -D warnings"]

[project.ui]
launch = "just dev"
base_url = "http://127.0.0.1:3000"
seed = "just seed-test-data"
reset = "just reset-test-data"

[project.policy]
auto_merge = false
max_parallel_writers = 8
allow_network = true
```

## Required behavior

- Paths are canonicalized and validated.
- Project IDs are stable and unique.
- Commands are argument arrays internally even when TOML supports convenient strings.
- Per-project concurrency and approval policy override global defaults.
- UI launch and reset commands are optional and only used in declared sandboxes.
- The registry may be global, while `.croc/project.toml` adds repository-owned defaults.
