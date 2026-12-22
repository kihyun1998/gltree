use super::support::*;

#[test]
fn migrate_plans_from_a_snapshot_saves_the_result_and_the_result_checks_clean() {
    let dir = scratch("migrate");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let old = dir.join("old.json");
    let new = dir.join("new.json");
    std::fs::write(
        &old,
        r#"[{"iid": 1, "title": "a", "state": "open", "desc": "", "links": [2]},
            {"iid": 2, "title": "b", "state": "open", "desc": "Parent: #1\n\nFrom: #3 (seen)\n\nbody", "links": [1]},
            {"iid": 3, "title": "c", "state": "open", "desc": "", "links": []}]"#,
    )
    .unwrap();
    let out = gltree(&[
        "migrate",
        "--snapshot",
        old.to_str().unwrap(),
        "--out",
        new.to_str().unwrap(),
    ]);
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let text = String::from_utf8(out.stdout).unwrap();
    assert!(
        text.contains("  - Parent: #1") && text.contains("  + parent = 1"),
        "{text}"
    );
    assert!(
        text.ends_with("dry run: derived 1, from 1, items 2, links 1, notes 1, parent 1\n"),
        "{text}"
    );
    let out = gltree(&["check", "--snapshot", new.to_str().unwrap()]);
    assert_eq!(String::from_utf8(out.stdout).unwrap(), "0 anomalies\n");
    let again = gltree(&["migrate", "--snapshot", new.to_str().unwrap()]);
    assert!(
        String::from_utf8(again.stdout)
            .unwrap()
            .ends_with("dry run: items 0, links 0\n")
    );
    let refused = gltree(&["migrate", "--snapshot", old.to_str().unwrap(), "--apply"]);
    assert_eq!(refused.status.code(), Some(2));
}

#[test]
fn migrate_apply_in_a_repo_without_a_repo_config_is_refused_before_reaching_the_server() {
    let dir = clone_without_config("migrate-no-config");
    assert_refused_without_config(&gltree_in(&dir, &["migrate", "--apply"]));
}

#[test]
fn migrate_out_keeps_the_comments_its_source_held() {
    let dir = outside_a_clone("migrate-comments");
    std::fs::write(dir.join("old.json"), COMMENTED).unwrap();
    let out = gltree_in(
        &dir,
        &["migrate", "--snapshot", "old.json", "--out", "new.json"],
    );
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let new: serde_json::Value =
        serde_json::from_slice(&std::fs::read(dir.join("new.json")).unwrap()).unwrap();
    let old: serde_json::Value = serde_json::from_str(COMMENTED).unwrap();
    assert_eq!(new[0]["comments"], old[0]["comments"]);
    assert_eq!(new[1]["comments"], serde_json::json!([]));
    assert!(new[2].get("comments").is_none(), "{}", new[2]);
}

#[test]
fn a_failed_migrate_out_write_leaves_no_temporary_file() {
    let dir = outside_a_clone("migrate-failed-write");
    std::fs::write(dir.join("old.json"), COMMENTED).unwrap();
    std::fs::create_dir(dir.join("taken")).unwrap();
    let out = gltree_in(
        &dir,
        &["migrate", "--snapshot", "old.json", "--out", "taken"],
    );
    assert_eq!(out.status.code(), Some(2));
    let names: Vec<String> = std::fs::read_dir(&dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .collect();
    assert_eq!(names.len(), 2, "{names:?}");
}

#[test]
fn migrate_out_replaces_the_file_rather_than_writing_into_it() {
    let dir = outside_a_clone("migrate-replaces");
    std::fs::write(dir.join("old.json"), COMMENTED).unwrap();
    std::fs::write(dir.join("new.json"), "the previous bytes").unwrap();
    // A second name for the same file sees a write into it, and does not see a replacement.
    std::fs::hard_link(dir.join("new.json"), dir.join("link.json")).unwrap();
    let out = gltree_in(
        &dir,
        &["migrate", "--snapshot", "old.json", "--out", "new.json"],
    );
    assert!(out.status.success());
    assert_eq!(
        std::fs::read(dir.join("link.json")).unwrap(),
        b"the previous bytes"
    );
    assert_ne!(
        std::fs::read(dir.join("new.json")).unwrap(),
        b"the previous bytes"
    );
}
