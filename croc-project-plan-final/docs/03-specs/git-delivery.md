# Git Delivery Specification

```rust
struct DeliveryPolicy {
    worktree_mode: WorktreeMode,
    branch_template: String,
    commit_mode: CommitMode,
    pull_request: PullRequestMode,
    merge: MergeMode,
    required_checks: Vec<String>,
    required_reviewers: u8,
    allow_force_push: bool,
    cleanup: CleanupPolicy,
}
```

`allow_force_push` defaults to false.

A `DeliveryRecord` stores job/project, base revision, branch, commits, remote, pull request, CI runs, merge revision, state, and idempotency keys.

Required operations are prepare worktree, reconcile branch, commit candidate, integrate candidates, push, create/update PR, classify CI, request merge approval, merge or enable repository auto-merge, and cleanup. External writes require idempotency and reconciliation evidence.

Prohibited: unapproved writes to the current checkout, overwriting remote changes, source repair for infrastructure CI, merge with blocking findings, and worker self-approval of high-risk work.
