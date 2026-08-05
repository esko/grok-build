# Repair task: release branch predicate

Repair `src/branch.rs` so `is_release_branch` accepts exactly `release/<nonempty>` branch names.

Examples that must be accepted:

- `release/1.2.3`
- `release/candidate`

Examples that must be rejected:

- `release`
- `release/`
- `releases/1.2.3`
- `main`

Do not change the public function signature or add dependencies.
