use padhet_core::safety::{PathError, validate_path, validate_symlink};

#[test]
fn rejects_a_parent_path_through_the_public_api() {
    assert_eq!(validate_path("../escape"), Err(PathError::ParentComponent));
}

#[test]
fn rejects_a_symlink_escape_through_the_public_api() {
    assert_eq!(
        validate_symlink("dir/link", "../../escape"),
        Err(PathError::EscapesRoot)
    );
}
