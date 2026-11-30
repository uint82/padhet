use std::path::Path;

use assert_cmd::Command;

pub fn pdh() -> Command {
    let mut command = Command::cargo_bin("pdh").expect("pdh binary");
    command.env_remove("CLICOLOR_FORCE");
    command.env_remove("CLICOLOR");
    command.env_remove("NO_COLOR");
    command
}

pub fn pdh_in(dir: &Path) -> Command {
    let mut command = pdh();
    command.current_dir(dir);
    command
}
