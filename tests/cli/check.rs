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
    let dir = outside_a_clone("clean");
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

#[test]
fn a_version_axis_reports_a_root_closed_since_versioning_began_unless_its_label_says_dropped() {
    let dir = clone_without_config("check-no-version-closed");
    std::fs::write(
        dir.join(".gltree.toml"),
        "[[badges]]\nprefix = \"target::\"\nname = \"Target\"\nversion = true\ndropped = [\"wontfix\"]\n",
    )
    .unwrap();
    let snap = dir.join("tracker.json");
    std::fs::write(
        &snap,
        r#"[{"iid": 1, "title": "a", "state": "closed", "closed_at": "2026-12-01T09:00:00Z", "labels": ["bug"], "links": []},
            {"iid": 2, "title": "b", "state": "closed", "closed_at": "2026-12-02T09:00:00Z", "labels": ["target::1.0"], "links": []},
            {"iid": 3, "title": "c", "state": "closed", "closed_at": "2026-12-03T09:00:00Z", "labels": ["bug"], "links": []},
            {"iid": 4, "title": "d", "state": "closed", "closed_at": "2026-12-03T09:00:00Z", "labels": ["wontfix"], "links": []},
            {"iid": 5, "title": "e", "state": "open", "labels": [], "links": []}]"#,
    )
    .unwrap();
    let args = ["check", "--snapshot", snap.to_str().unwrap()];
    let out = gltree_in(&dir, &args);
    assert_eq!(out.status.code(), Some(1));
    assert_eq!(
        String::from_utf8(out.stdout).unwrap(),
        "no-version                 #3  closed root with no `target::` label\n\
         no-version                 #5  open root with no `target::` label\n\
         2 anomalies\n"
    );
    let out = gltree_in(&dir, &[&args[..], &["--json"]].concat());
    assert_eq!(out.status.code(), Some(1));
    let v: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(
        v,
        serde_json::json!({"version": 1, "findings": [
            {"kind": "no-version", "item": 3, "detail": "closed root with no `target::` label"},
            {"kind": "no-version", "item": 5, "detail": "open root with no `target::` label"},
        ]})
    );
}

#[test]
fn an_item_naming_its_own_number_is_never_reported_as_unlinked_to_itself() {
    let dir = outside_a_clone("check-self-reference");
    let snap = dir.join("tracker.json");
    std::fs::write(
        &snap,
        r#"[{"iid": 1, "title": "a", "state": "open", "desc": "+++\nparent = 1\n+++\n", "links": []},
            {"iid": 2, "title": "b", "state": "open", "desc": "+++\nfrom = 2\n+++\n", "links": []},
            {"iid": 3, "title": "c", "state": "open", "desc": "+++\nrelated = [3]\n+++\n", "links": []},
            {"iid": 4, "title": "d", "state": "open", "desc": "+++\nblocked_by = [4]\n+++\n", "links": []},
            {"iid": 5, "title": "e", "state": "open", "desc": "+++\nfrom = 6\nrelated = [5]\n+++\n", "links": []},
            {"iid": 6, "title": "f", "state": "open", "desc": "+++\nfrom = 5\nrelated = [6]\n+++\n", "links": []},
            {"iid": 7, "title": "g", "state": "open", "desc": "+++\nparnet = 1\nfrom = 7\n+++\n", "links": []}]"#,
    )
    .unwrap();
    let out = gltree(&["check", "--snapshot", snap.to_str().unwrap()]);
    assert_eq!(out.status.code(), Some(1));
    assert_eq!(
        String::from_utf8(out.stdout).unwrap(),
        "\
header                     #1  `parent` names the item itself
cycle                      #1  following parents leads back here
header                     #2  `from` names the item itself
header                     #3  `related` names the item itself
header                     #4  `blocked_by` names the item itself
blocker-cycle              #4  following blocked_by leads back here
header                     #5  `related` names the item itself
unlinked                   #5  no relates_to link to #6, named by `from`
header                     #6  `related` names the item itself
unlinked                   #6  no relates_to link to #5, named by `from`
header                     #7  unknown key `parnet`
11 anomalies
"
    );
}
