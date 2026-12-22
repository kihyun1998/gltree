use super::support::*;
use std::process::Command;

#[test]
fn new_in_a_repo_without_a_repo_config_is_refused_before_reaching_the_server() {
    let dir = clone_without_config("no-config");
    std::fs::write(dir.join("body.md"), "x").unwrap();
    let out = gltree_in(
        &dir,
        &[
            "new",
            "--parent",
            "1",
            "--title",
            "t",
            "--body-file",
            "body.md",
        ],
    );
    assert_eq!(out.status.code(), Some(2));
    assert_eq!(
        stderr_of(&out),
        "gltree: this repo has no .gltree.toml; gltree writes only to a tracker whose repo commits one\n"
    );
}

#[test]
fn new_refuses_a_body_file_that_is_not_utf8() {
    let dir = scratch("bad-body");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("body.md"), [0xff, 0xfe, 0x41]).unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_gltree"))
        .args(["new", "--title", "t", "--body-file", "body.md"])
        .current_dir(&dir)
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&out.stderr).contains("UTF-8"));
}

#[test]
fn move_needs_exactly_one_of_to_and_to_root() {
    for args in [
        vec!["move", "2"],
        vec!["move", "2", "--to", "1", "--to-root"],
    ] {
        let out = gltree(&args);
        assert_eq!(out.status.code(), Some(2), "{args:?}");
    }
}

#[test]
fn move_in_a_repo_without_a_repo_config_is_refused_before_reaching_the_server() {
    let dir = clone_without_config("move-no-config");
    assert_refused_without_config(&gltree_in(&dir, &["move", "2", "--to-root"]));
}

#[test]
fn edit_in_a_repo_without_a_repo_config_is_refused_before_reaching_the_server() {
    let dir = clone_without_config("edit-no-config");
    assert_refused_without_config(&gltree_in(&dir, &["edit", "2", "--add-related", "3"]));
}

#[test]
fn a_write_in_a_repo_with_a_repo_config_goes_on_to_the_remote() {
    let dir = clone_declaring_extra_marker("move-with-config");
    let out = gltree_in(&dir, &["move", "2", "--to-root"]);
    assert_eq!(out.status.code(), Some(2));
    let err = stderr_of(&out);
    assert!(
        !err.contains(".gltree.toml") && err.contains("origin"),
        "{err}"
    );
}

#[test]
fn sync_writes_only_with_a_repo_config_and_a_dry_run_needs_none() {
    let dir = clone_without_config("sync-no-config");
    assert_refused_without_config(&gltree_in(&dir, &["sync", "2"]));
    // a dry run passes the opt-in and stops only at the missing remote
    let out = gltree_in(&dir, &["sync", "2", "--dry-run"]);
    assert_eq!(out.status.code(), Some(2));
    let err = stderr_of(&out);
    assert!(
        !err.contains(".gltree.toml") && err.contains("origin"),
        "{err}"
    );
}
