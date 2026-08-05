#[path = "branch.rs"]
mod branch;

#[test]
fn accepts_release_with_a_nonempty_suffix() {
    assert!(branch::is_release_branch("release/1.2.3"));
    assert!(branch::is_release_branch("release/candidate"));
}

#[test]
fn rejects_near_misses() {
    for branch in ["release", "release/", "releases/1.2.3", "main"] {
        assert!(
            !branch::is_release_branch(branch),
            "{branch:?} must not be considered a release branch"
        );
    }
}
