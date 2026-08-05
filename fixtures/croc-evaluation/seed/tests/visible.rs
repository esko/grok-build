#[path = "../src/branch.rs"]
mod branch;

#[test]
fn rejects_a_release_prefix_lookalike() {
    assert!(
        !branch::is_release_branch("releases/1.2.3"),
        "only release/<nonempty> is valid"
    );
}
