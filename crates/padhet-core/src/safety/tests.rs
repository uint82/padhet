use super::*;
use crate::format::MAX_PATH_LEN;

#[test]
fn accepts_a_relative_path() {
    assert_eq!(validate_path_for("docs/readme.txt", Platform::Unix), Ok(()));
}

#[test]
fn accepts_a_hidden_path_component() {
    assert_eq!(
        validate_path_for(".config/settings", Platform::Unix),
        Ok(())
    );
}

#[test]
fn accepts_a_path_at_the_limit() {
    let path = "a".repeat(MAX_PATH_LEN);

    assert_eq!(validate_path_for(&path, Platform::Unix), Ok(()));
}

#[test]
fn rejects_an_empty_path() {
    assert_eq!(validate_path_for("", Platform::Unix), Err(PathError::Empty));
}

#[test]
fn rejects_a_path_over_the_limit() {
    let path = "a".repeat(MAX_PATH_LEN + 1);

    assert_eq!(
        validate_path_for(&path, Platform::Unix),
        Err(PathError::TooLong(MAX_PATH_LEN + 1))
    );
}

#[test]
fn rejects_a_nul_byte() {
    assert_eq!(
        validate_path_for("a\0b", Platform::Unix),
        Err(PathError::Nul)
    );
}

#[test]
fn rejects_an_absolute_path() {
    assert_eq!(
        validate_path_for("/etc/passwd", Platform::Unix),
        Err(PathError::Absolute)
    );
}

#[test]
fn rejects_a_unc_path() {
    assert_eq!(
        validate_path_for("//server/share", Platform::Windows),
        Err(PathError::Absolute)
    );
}

#[test]
fn rejects_a_backslash() {
    assert_eq!(
        validate_path_for("a\\b", Platform::Unix),
        Err(PathError::Backslash)
    );
}

#[test]
fn rejects_a_drive_prefix() {
    assert_eq!(
        validate_path_for("C:file", Platform::Windows),
        Err(PathError::DrivePrefix)
    );
}

#[test]
fn rejects_an_empty_component() {
    assert_eq!(
        validate_path_for("a//b", Platform::Unix),
        Err(PathError::EmptyComponent)
    );
}

#[test]
fn rejects_a_trailing_slash() {
    assert_eq!(
        validate_path_for("dir/", Platform::Unix),
        Err(PathError::EmptyComponent)
    );
}

#[test]
fn rejects_a_current_component() {
    assert_eq!(
        validate_path_for("a/./b", Platform::Unix),
        Err(PathError::CurrentComponent)
    );
}

#[test]
fn rejects_a_parent_component() {
    assert_eq!(
        validate_path_for("a/../b", Platform::Unix),
        Err(PathError::ParentComponent)
    );
}

#[test]
fn rejects_a_windows_reserved_name() {
    assert_eq!(
        validate_path_for("CON", Platform::Windows),
        Err(PathError::WindowsReserved)
    );
}

#[test]
fn rejects_a_windows_reserved_name_with_an_extension() {
    assert_eq!(
        validate_path_for("con.txt", Platform::Windows),
        Err(PathError::WindowsReserved)
    );
}

#[test]
fn allows_a_windows_reserved_name_on_unix() {
    assert_eq!(validate_path_for("CON", Platform::Unix), Ok(()));
}

#[test]
fn rejects_a_windows_trailing_dot() {
    assert_eq!(
        validate_path_for("file.", Platform::Windows),
        Err(PathError::WindowsTrailingDotOrSpace)
    );
}

#[test]
fn rejects_a_windows_trailing_space() {
    assert_eq!(
        validate_path_for("file ", Platform::Windows),
        Err(PathError::WindowsTrailingDotOrSpace)
    );
}

#[test]
fn rejects_a_windows_colon() {
    assert_eq!(
        validate_path_for("file:stream", Platform::Windows),
        Err(PathError::WindowsColon)
    );
}

#[test]
fn accepts_a_relative_symlink_target() {
    assert_eq!(
        validate_symlink_for("dir/link", "target", Platform::Unix),
        Ok(())
    );
}

#[test]
fn accepts_a_symlink_target_inside_the_root() {
    assert_eq!(
        validate_symlink_for("dir/link", "../target", Platform::Unix),
        Ok(())
    );
}

#[test]
fn accepts_a_symlink_target_to_the_root() {
    assert_eq!(validate_symlink_for("link", ".", Platform::Unix), Ok(()));
}

#[test]
fn rejects_a_symlink_target_that_escapes_the_root() {
    assert_eq!(
        validate_symlink_for("dir/link", "../../target", Platform::Unix),
        Err(PathError::EscapesRoot)
    );
}

#[test]
fn rejects_a_symlink_target_through_too_many_parents() {
    assert_eq!(
        validate_symlink_for("dir/link", "a/../../../target", Platform::Unix),
        Err(PathError::EscapesRoot)
    );
}

#[test]
fn rejects_an_absolute_symlink_target() {
    assert_eq!(
        validate_symlink_for("dir/link", "/etc/passwd", Platform::Unix),
        Err(PathError::Absolute)
    );
}

#[test]
fn rejects_a_symlink_target_with_a_drive_prefix() {
    assert_eq!(
        validate_symlink_for("dir/link", "C:target", Platform::Windows),
        Err(PathError::DrivePrefix)
    );
}

#[test]
fn rejects_a_symlink_target_with_a_backslash() {
    assert_eq!(
        validate_symlink_for("dir/link", "..\\target", Platform::Unix),
        Err(PathError::Backslash)
    );
}

#[test]
fn rejects_an_empty_symlink_target() {
    assert_eq!(
        validate_symlink_for("dir/link", "", Platform::Unix),
        Err(PathError::Empty)
    );
}

#[test]
fn rejects_a_symlink_target_with_an_empty_component() {
    assert_eq!(
        validate_symlink_for("dir/link", "a//b", Platform::Unix),
        Err(PathError::EmptyComponent)
    );
}

#[test]
fn accepts_a_symlink_target_with_a_current_component() {
    assert_eq!(
        validate_symlink_for("dir/link", "./target", Platform::Unix),
        Ok(())
    );
}

#[test]
fn accepts_a_path_with_a_control_character() {
    assert_eq!(validate_path_for("a\nb", Platform::Unix), Ok(()));
}

#[test]
fn rejects_an_unsafe_symlink_path() {
    assert_eq!(
        validate_symlink_for("../link", "target", Platform::Unix),
        Err(PathError::ParentComponent)
    );
}

#[test]
fn rejects_a_windows_reserved_symlink_target() {
    assert_eq!(
        validate_symlink_for("dir/link", "NUL", Platform::Windows),
        Err(PathError::WindowsReserved)
    );
}

#[test]
fn validates_with_the_current_platform() {
    assert_eq!(validate_path("../escape"), Err(PathError::ParentComponent));
}
