use super::support::*;

fn json_in(dir: &std::path::Path, name: &str) -> serde_json::Value {
    serde_json::from_slice(&std::fs::read(dir.join(name)).unwrap()).unwrap()
}

#[test]
fn migrate_plans_from_a_snapshot_saves_the_result_and_the_result_checks_clean() {
    let dir = outside_a_clone("migrate");
    let old = dir.join("old.json");
    let new = dir.join("new.json");
    std::fs::write(
        &old,
        r#"[{"iid": 1, "title": "a", "state": "open", "desc": "", "links": [2]},
            {"iid": 2, "title": "b", "state": "open", "desc": "Parent: #1\n\nFrom: #3 (seen)\n\nbody", "links": [1]},
            {"iid": 3, "title": "c", "state": "open", "desc": "", "links": []}]"#,
    )
    .unwrap();
    let text = stdout_of_success(gltree(&[
        "migrate",
        "--snapshot",
        old.to_str().unwrap(),
        "--out",
        new.to_str().unwrap(),
    ]));
    assert!(
        text.contains("  - Parent: #1")
            && text.contains("  + parent = 1")
            && text.contains("  + from = \"seen\""),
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
fn migrate_lists_an_item_whose_from_names_two_numbers_and_leaves_its_description() {
    let dir = outside_a_clone("migrate-undecided");
    std::fs::write(
        dir.join("old.json"),
        r##"[{"iid": 1, "title": "a", "state": "open", "desc": "", "links": [2, 3]},
            {"iid": 2, "title": "b", "state": "open", "desc": "Parent: #1\n\nb", "links": [1]},
            {"iid": 3, "title": "c", "state": "open", "desc": "Parent: #1\nFrom: #1·#2 code review\n\nc", "links": [1]}]"##,
    )
    .unwrap();
    let run = |more: &[&str]| {
        stdout_of_success(gltree_in(
            &dir,
            &[&["migrate", "--snapshot", "old.json"], more].concat(),
        ))
    };
    let text = run(&["--out", "new.json"]);
    assert!(
        text.ends_with(
            "#3 needs a decision: Parent and From take one number each; edit the old head, then run migrate again
  ? From: #1·#2 code review
dry run: derived 1, items 2, links 0, parent 1, undecided 1\n"
        ),
        "{text}"
    );
    let json: serde_json::Value = serde_json::from_str(&run(&["--json"])).unwrap();
    assert_eq!(json["version"], 2);
    assert_eq!(
        json["undecided"],
        serde_json::json!([{ "item": 3, "lines": ["From: #1·#2 code review"] }])
    );
    assert_eq!(json["counts"]["undecided"], 1);
    let new: serde_json::Value = json_in(&dir, "new.json");
    assert_eq!(new[2]["desc"], "Parent: #1\nFrom: #1·#2 code review\n\nc");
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
    stdout_of_success(gltree_in(
        &dir,
        &["migrate", "--snapshot", "old.json", "--out", "new.json"],
    ));
    let new: serde_json::Value = json_in(&dir, "new.json");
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

#[derive(Debug, Clone, Copy, PartialEq)]
enum Outcome {
    Moved,
    NeedsADecision,
    Stays,
}

#[test]
fn check_reports_exactly_the_old_head_lines_migrate_moves_or_lists() {
    use Outcome::*;
    let lines = [
        ("Parent: #1", Moved),
        ("Parent: #1, #1", Moved),
        ("Parent: #1.", Moved),
        ("Parent: #1 (a reason)", NeedsADecision),
        ("Parent: #1 (split from #2)", NeedsADecision),
        ("Parent: #1 (once #1)", NeedsADecision),
        ("Parent: #1 (a), #1", NeedsADecision),
        ("Parent: #1 — a reason", NeedsADecision),
        ("Parent: #1. A reason", NeedsADecision),
        ("Parent: #1 / #2", NeedsADecision),
        ("Parent: #1 and #2", NeedsADecision),
        ("Parent: #1 is not #2", NeedsADecision),
        ("Parent: #1 -1 is a reason", NeedsADecision),
        ("Parent: #me", NeedsADecision),
        ("Parent: #1 is quoted here", Stays),
        ("Parent: #1's state is quoted here", Stays),
        ("Parent: #me is quoted here", Stays),
        ("Parent: #1 \"as quoted\"", Stays),
        ("Parent: #1 + a", Stays),
        ("Parent: `../PRD.md` · decision", Stays),
        ("Parent: #0", Stays),
        ("From: #1", Moved),
        ("From: #1 is quoted here", Moved),
        ("From: #1 (seen in #2)", Moved),
        ("From: #1 (found while reviewing #me)", Moved),
        ("From: #1 and #2", NeedsADecision),
        ("From: #1·#2 code review", NeedsADecision),
        ("From: #1 (seen), #2", NeedsADecision),
        ("From: #me (seen)", NeedsADecision),
        ("Origin: #1 (a find)", Moved),
        ("Origin: #1 says so, as #2 does", NeedsADecision),
        ("Related: #1, #2 / #3·#4", Moved),
        ("Related: #1 → #2", Moved),
        ("Related: #1 `f()`, #2", Moved),
        ("Related: #1, #me", NeedsADecision),
        ("Related: #1abc", Stays),
        ("Blocked by: #1 (a), #2 (b).", Moved),
        ("Blocked by:  #1", Moved),
        ("Blocked by: #1, #me", NeedsADecision),
        ("Blocked by: none — #1 landed", Stays),
        ("Blocked by: #0", Stays),
        ("Depends on: #1: a", Moved),
        ("marker: K-1 (x)", Moved),
        ("Marker: none", Moved),
        ("Fixed with: #1 (the reader) + #2 (the writer)", Stays),
        ("Mentions Parent: #1 on its first line", Stays),
        ("Body.", Stays),
    ];
    let dir = clone_without_config("migrate-and-check");
    std::fs::write(
        dir.join(".gltree.toml"),
        "extra_keys = [\"marker\"]\nold_head_keys = [\"Origin\"]\n",
    )
    .unwrap();
    let items: Vec<serde_json::Value> = (101u64..)
        .zip(lines)
        .map(|(iid, (line, _))| {
            let desc = format!("\n{}\r\n\nbody", line.replace("#me", &format!("#{iid}")));
            serde_json::json!({ "iid": iid, "title": "t", "state": "open", "desc": desc, "links": [] })
        })
        .collect();
    std::fs::write(dir.join("old.json"), serde_json::to_vec(&items).unwrap()).unwrap();
    let json = |args: &[&str]| -> serde_json::Value {
        let out = gltree_in(
            &dir,
            &[args, &["--snapshot", "old.json", "--json"]].concat(),
        );
        serde_json::from_slice(&out.stdout).unwrap()
    };
    let plan = json(&["migrate", "--from-word", "Origin"]);
    let found = json(&["check"]);
    let has = |list: &serde_json::Value, iid: u64, more: &dyn Fn(&serde_json::Value) -> bool| {
        let list = list.as_array().unwrap();
        list.iter().any(|v| v["item"] == iid && more(v))
    };
    let (mut read, mut reported) = (Vec::new(), Vec::new());
    for (iid, (line, _)) in (101u64..).zip(lines) {
        let moved = has(&plan["changes"], iid, &|c| {
            c["old_head"] != serde_json::json!([])
        });
        let listed = has(&plan["undecided"], iid, &|_| true);
        assert!(!(moved && listed), "{line}");
        read.push(match (moved, listed) {
            (true, _) => (line, Moved),
            (_, true) => (line, NeedsADecision),
            _ => (line, Stays),
        });
        let reports = has(&found["findings"], iid, &|f| f["kind"] == "old-header");
        reported.push((line, reports));
    }
    assert_eq!(read, lines);
    let expected: Vec<(&str, bool)> = lines
        .iter()
        .map(|&(line, is)| (line, is != Stays))
        .collect();
    assert_eq!(reported, expected);
    assert_eq!(plan["links"], serde_json::json!([]));
}

#[test]
fn migrate_reads_an_old_head_under_related_unless_the_mirror_cannot_be_written() {
    let dir = outside_a_clone("migrate-mirror");
    std::fs::write(
        dir.join("old.json"),
        r##"[{"iid": 1, "title": "a", "state": "open", "desc": "", "links": []},
            {"iid": 3, "title": "c", "state": "open", "desc": "+++\nrelated = [5]\n+++\n\nFrom: #1\n\nc", "links": [5]},
            {"iid": 4, "title": "d", "state": "open", "desc": "+++\nrelated = [60]\n+++\n\nFrom: #1\n\nd", "links": [60]},
            {"iid": 5, "title": "e", "state": "open", "desc": "+++\nrelated = [3]\n+++\n", "links": [3]},
            {"iid": 6, "title": "f", "state": "open", "desc": "", "links": [7]},
            {"iid": 7, "title": "g", "state": "open", "desc": "+++\nrelated = [6]\n+++\n\nFrom: #1\n\ng", "links": [6]}]"##,
    )
    .unwrap();
    let migrate = |more: &[&str]| {
        stdout_of_success(gltree_in(
            &dir,
            &[&["migrate", "--snapshot"], more].concat(),
        ))
    };
    let old_headers = |file: &str| -> Vec<serde_json::Value> {
        let out = gltree_in(&dir, &["check", "--snapshot", file, "--json"]);
        let found: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
        let found = found["findings"].as_array().unwrap().iter();
        found
            .filter(|f| f["kind"] == "old-header")
            .map(|f| f["item"].clone())
            .collect()
    };
    let text = migrate(&["old.json", "--out", "new.json"]);
    assert!(text.contains("  + from = 1\n  + related = [5]\n"), "{text}");
    assert!(text.contains("  + from = 1\n  + related = [6]\n"), "{text}");
    assert_eq!(old_headers("old.json"), [3, 4, 7]);
    assert_eq!(old_headers("new.json"), [4]);
    assert!(migrate(&["new.json"]).ends_with("dry run: items 0, links 0\n"));
}

#[test]
fn migrate_leaves_a_line_naming_its_own_item_and_a_parent_with_a_reason_for_a_person() {
    let dir = outside_a_clone("migrate-own-number");
    std::fs::write(
        dir.join("old.json"),
        r##"[{"iid": 4, "title": "d", "state": "open", "desc": "", "links": []},
            {"iid": 7, "title": "g", "state": "open", "desc": "From: #4\nBlocked by: #4, #7\n\ng", "links": []},
            {"iid": 8, "title": "h", "state": "open", "desc": "From: #4\n\nParent: #4 (a reason)\n\nh", "links": []},
            {"iid": 9, "title": "i", "state": "open", "desc": "Parent: #9 (a), #4\n\ni", "links": []}]"##,
    )
    .unwrap();
    let text = stdout_of_success(gltree_in(
        &dir,
        &["migrate", "--snapshot", "old.json", "--out", "new.json"],
    ));
    assert_eq!(
        text,
        "#7 needs a decision: an item cannot name itself; edit the old head, then run migrate again
  ? Blocked by: #4, #7
#8 needs a decision: Parent takes no reason; edit the old head, then run migrate again
  ? Parent: #4 (a reason)
#9 needs a decision: Parent and From take one number each, Parent takes no reason, an item cannot name itself; edit the old head, then run migrate again
  ? Parent: #9 (a), #4
dry run: items 0, links 0, undecided 3\n"
    );
    let (old, new) = (json_in(&dir, "old.json"), json_in(&dir, "new.json"));
    for i in 0..4 {
        assert_eq!(new[i]["desc"], old[i]["desc"]);
    }
}
