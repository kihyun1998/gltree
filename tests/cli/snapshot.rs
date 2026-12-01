use super::support::*;

#[test]
fn comments_in_the_file_change_nothing_tree_check_and_roots_print() {
    let dir = outside_a_clone("comments-silent");
    let mut items: Vec<serde_json::Value> =
        serde_json::from_str(&std::fs::read_to_string(FIXTURE).unwrap()).unwrap();
    for it in &mut items {
        it["comments"] = serde_json::json!([
            {"author": "mina", "created_at": "2026-01-02T03:04:05Z", "body": "Parent: #1", "internal": false}
        ]);
    }
    let with = dir.join("with.json");
    std::fs::write(&with, serde_json::to_vec(&items).unwrap()).unwrap();
    let with = with.to_str().unwrap();
    for (cmd, extra) in [
        ("tree", vec![]),
        ("tree", vec!["1"]),
        ("tree", vec!["--json"]),
        ("check", vec![]),
        ("check", vec!["--json"]),
        ("roots", vec![]),
        ("roots", vec!["--json"]),
    ] {
        let run = |file: &str| {
            let mut args = vec![cmd, "--snapshot", file];
            args.extend(&extra);
            let out = gltree(&args);
            (out.status.code(), out.stdout)
        };
        assert_eq!(run(FIXTURE), run(with), "{cmd} {extra:?}");
    }
}

#[test]
fn a_snapshot_that_cannot_read_the_server_leaves_the_previous_file_byte_for_byte() {
    let dir = outside_a_clone("snapshot-failed-fetch");
    std::fs::write(dir.join("t.json"), "the previous bytes").unwrap();
    let out = gltree_in(&dir, &["snapshot", "t.json"]);
    assert_eq!(out.status.code(), Some(2));
    assert_eq!(
        std::fs::read(dir.join("t.json")).unwrap(),
        b"the previous bytes"
    );
    let left: Vec<_> = std::fs::read_dir(&dir).unwrap().collect();
    assert_eq!(left.len(), 1);
}

#[test]
fn a_bare_file_name_as_the_target_works_and_leaves_nothing_beside_it() {
    let dir = outside_a_clone("migrate-bare-name");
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
    let mut names: Vec<String> = std::fs::read_dir(&dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .collect();
    names.sort();
    assert_eq!(names, ["new.json", "old.json"]);
}
