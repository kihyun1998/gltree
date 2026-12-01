use super::support::*;
use std::process::Command;

#[test]
fn tree_under_a_root_matches_its_golden() {
    for (root, file) in [
        ("1", "tree-1.txt"),
        ("#3", "tree-3.txt"),
        ("9", "tree-9.txt"),
    ] {
        assert_eq!(
            tree_text(&["tree", root, "--snapshot", FIXTURE]),
            golden(file),
            "tree {root}"
        );
    }
}

#[test]
fn tree_of_every_root_leaves_out_the_families_whose_every_item_is_closed() {
    assert_eq!(
        tree_text(&["tree", "--snapshot", FIXTURE]),
        golden("tree-all.txt")
    );
}

#[test]
fn tree_all_draws_every_family() {
    assert_eq!(
        tree_text(&["tree", "--all", "--snapshot", FIXTURE]),
        golden("tree--all.txt")
    );
}

#[test]
fn tree_under_a_finished_root_still_draws_it() {
    assert_eq!(
        tree_text(&["tree", "17", "--snapshot", FIXTURE]),
        "#17 [closed] A finished feature  1/1\n  #18 [closed] Its finished slice\n"
    );
    assert_eq!(
        tree_text(&["tree", "7", "--snapshot", FIXTURE]),
        "#7 [closed] A lone piece of work\n"
    );
}

#[test]
fn all_with_a_root_number_is_a_usage_error() {
    let out = gltree(&["tree", "17", "--all", "--snapshot", FIXTURE]);
    assert_eq!(out.status.code(), Some(2));
    assert!(out.stdout.is_empty());
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(err.contains("cannot be used with"), "{err}");
}

#[test]
fn json_leaves_out_the_same_families_and_all_brings_them_back() {
    let roots = |args: &[&str]| -> Vec<u64> {
        let v: serde_json::Value = serde_json::from_str(&tree_text(args)).unwrap();
        assert_eq!(v["version"], 5);
        v["roots"]
            .as_array()
            .unwrap()
            .iter()
            .map(|r| r["number"].as_u64().unwrap())
            .collect()
    };
    assert_eq!(
        roots(&["tree", "--snapshot", FIXTURE, "--json"]),
        [1, 8, 12, 14, 15]
    );
    assert_eq!(
        roots(&["tree", "--all", "--snapshot", FIXTURE, "--json"]),
        [1, 7, 8, 12, 14, 15, 17]
    );
}

#[test]
fn a_tracker_of_only_finished_families_draws_nothing_and_exits_0() {
    let dir = outside_a_clone("tree-all-finished");
    std::fs::write(
        dir.join("t.json"),
        r#"[{"iid": 1, "title": "a", "state": "closed", "desc": "+++\nchildren = [2]\n+++\n", "links": [2]},
            {"iid": 2, "title": "b", "state": "closed", "desc": "+++\nparent = 1\n+++\n", "links": [1]},
            {"iid": 3, "title": "c", "state": "closed", "desc": "+++\nparent = 99\n+++\n", "links": []}]"#,
    )
    .unwrap();
    let out = gltree_in(&dir, &["tree", "--snapshot", "t.json"]);
    assert_eq!(
        out.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(
        out.stdout.is_empty(),
        "{}",
        String::from_utf8_lossy(&out.stdout)
    );
    let all = gltree_in(&dir, &["tree", "--all", "--snapshot", "t.json"]);
    assert_eq!(
        String::from_utf8(all.stdout).unwrap(),
        "#1 [closed] a  1/1\n  #2 [closed] b\n#3 [closed] c\n"
    );
}

#[test]
fn json_prints_the_versioned_tree() {
    let v: serde_json::Value =
        serde_json::from_str(&tree_text(&["tree", "3", "--snapshot", FIXTURE, "--json"])).unwrap();
    assert_eq!(v["version"], 5);
    assert_eq!(v["roots"][0]["blocked_by_open"], serde_json::json!([]));
    assert_eq!(
        (
            &v["roots"][0]["related"],
            &v["roots"][0]["from"],
            &v["roots"][0]["blocks"]
        ),
        (
            &serde_json::json!([]),
            &serde_json::Value::Null,
            &serde_json::json!([])
        )
    );
    assert_eq!(v["roots"][0]["number"], 3);
    assert_eq!(
        (
            v["roots"][0]["url"].clone(),
            v["roots"][0]["labels"].clone(),
            v["roots"][0]["extra"].clone()
        ),
        (
            "https://gitlab.example.com/team/app/-/issues/3".into(),
            serde_json::json!([]),
            serde_json::json!({})
        )
    );
    assert_eq!(
        v["roots"][0]["children"][0]["extra"],
        serde_json::json!({"marker": "K-1"})
    );
    assert_eq!(v["roots"][0]["children"][1]["url"], serde_json::Value::Null);
    let one: serde_json::Value =
        serde_json::from_str(&tree_text(&["tree", "1", "--snapshot", FIXTURE, "--json"])).unwrap();
    assert_eq!(
        (
            one["roots"][0]["labels"].clone(),
            one["roots"][0]["children"][0]["labels"].clone()
        ),
        (serde_json::json!(["SPEC"]), serde_json::json!(["feature"]))
    );
    assert_eq!(
        (
            v["roots"][0]["closed"].clone(),
            v["roots"][0]["total"].clone()
        ),
        (1.into(), 2.into())
    );
    assert_eq!(
        v["roots"][0]["children"][1]["title"],
        "A large font keeps its labels apart"
    );
}

#[test]
fn json_carries_closed_at_where_the_snapshot_recorded_it_and_null_where_it_did_not() {
    let dir = outside_a_clone("tree-closed-at");
    std::fs::write(
        dir.join("t.json"),
        r#"[{"iid": 1, "title": "a", "state": "closed", "desc": "+++\nchildren = [2, 3, 4]\n+++\n", "links": [2, 3, 4], "closed_at": "2026-11-20T08:00:00Z"},
            {"iid": 2, "title": "b", "state": "closed", "desc": "+++\nparent = 1\n+++\n", "links": [1]},
            {"iid": 3, "title": "c", "state": "open", "desc": "+++\nparent = 1\n+++\n", "links": [1]},
            {"iid": 4, "title": "d", "state": "closed", "desc": "+++\nparent = 1\n+++\n", "links": [1], "closed_at": "2026-11-19T08:00:00Z"}]"#,
    )
    .unwrap();
    let out = gltree_in(&dir, &["tree", "1", "--snapshot", "t.json", "--json"]);
    assert_eq!(out.status.code(), Some(0), "{}", stderr_of(&out));
    let v: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    let root = &v["roots"][0];
    let at = |n: &serde_json::Value| n["closed_at"].clone();
    assert_eq!(
        (
            at(root),
            at(&root["children"][0]),
            at(&root["children"][1]),
            at(&root["children"][2])
        ),
        (
            "2026-11-20T08:00:00Z".into(),
            serde_json::Value::Null,
            serde_json::Value::Null,
            "2026-11-19T08:00:00Z".into()
        )
    );
}

#[test]
fn an_unknown_root_or_a_missing_snapshot_exits_2_with_a_message() {
    for args in [
        vec!["tree", "42", "--snapshot", FIXTURE],
        vec!["tree", "1", "--snapshot", "tests/fixtures/none.json"],
    ] {
        let out = gltree(&args);
        assert_eq!(out.status.code(), Some(2), "{args:?}");
        assert!(
            String::from_utf8_lossy(&out.stderr).starts_with("gltree: "),
            "{args:?}"
        );
    }
}

#[test]
fn a_live_tree_outside_a_clone_says_where_to_run_it() {
    let dir = std::env::temp_dir().join("gltree-not-a-clone");
    std::fs::create_dir_all(&dir).unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_gltree"))
        .args(["tree", "1"])
        .current_dir(&dir)
        .env("GIT_CEILING_DIRECTORIES", dir.parent().unwrap())
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(2));
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(
        err.starts_with("gltree: cannot read git's `origin` remote: "),
        "{err}"
    );
    assert!(!err.contains("cannot read the tracker"), "{err}");
}
