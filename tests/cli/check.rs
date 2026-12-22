use super::support::*;

#[test]
fn check_matches_its_golden_and_exits_1() {
    let dir = clone_declaring_extra_marker("check-golden");
    let out = gltree_in(&dir, &["check", "--snapshot", &fixture_path()]);
    assert_eq!(out.status.code(), Some(1));
    assert_eq!(String::from_utf8(out.stdout).unwrap(), golden("check.txt"));
}

#[test]
fn check_json_lists_each_finding() {
    let dir = clone_declaring_extra_marker("check-json");
    let out = gltree_in(&dir, &["check", "--snapshot", &fixture_path(), "--json"]);
    let v: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(v["version"], 1);
    assert_eq!(v["findings"].as_array().unwrap().len(), 9);
    assert_eq!(v["findings"][0]["kind"], "old-header");
    assert_eq!(v["findings"][0]["item"], 4);
}

#[test]
fn a_clean_tracker_checks_with_exit_0() {
    let dir = scratch("clean");
    std::fs::create_dir_all(&dir).unwrap();
    let snap = dir.join("clean.json");
    std::fs::write(
        &snap,
        r#"[{"iid": 1, "title": "a", "state": "open", "desc": "+++\nchildren = [2]\n+++\n", "links": [2]},
            {"iid": 2, "title": "b", "state": "open", "desc": "+++\nparent = 1\n+++\n", "links": [1]}]"#,
    )
    .unwrap();
    let out = gltree(&["check", "--snapshot", snap.to_str().unwrap()]);
    assert_eq!(out.status.code(), Some(0));
    assert_eq!(String::from_utf8(out.stdout).unwrap(), "0 anomalies\n");
}

#[test]
fn a_version_axis_in_the_config_reports_an_open_root_without_its_label() {
    let dir = clone_without_config("check-no-version");
    std::fs::write(
        dir.join(".gltree.toml"),
        "[[badges]]\nprefix = \"target::\"\nname = \"Target\"\nversion = true\n",
    )
    .unwrap();
    let snap = dir.join("tracker.json");
    std::fs::write(
        &snap,
        r#"[{"iid": 1, "title": "a", "state": "open", "desc": "", "labels": ["target::1.0"], "links": []},
            {"iid": 2, "title": "b", "state": "open", "desc": "", "labels": ["bug"], "links": []}]"#,
    )
    .unwrap();
    let out = gltree_in(&dir, &["check", "--snapshot", snap.to_str().unwrap()]);
    assert_eq!(out.status.code(), Some(1));
    assert_eq!(
        String::from_utf8(out.stdout).unwrap(),
        "no-version                 #2  open root with no `target::` label\n1 anomalies\n"
    );
}
