/// Returns whether `branch` names a release branch.
pub fn is_release_branch(branch: &str) -> bool {
    branch.starts_with("release")
}
