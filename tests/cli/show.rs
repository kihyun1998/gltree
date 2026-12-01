use super::support::*;

#[test]
fn show_prints_one_item_from_a_snapshot_without_the_server() {
    let dir = outside_a_clone("show-text");
    std::fs::write(dir.join("t.json"), COMMENTED).unwrap();
    let out = gltree_in(&dir, &["show", "#7", "--snapshot", "t.json"]);
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(
        String::from_utf8(out.stdout).unwrap(),
        "#7 [open] A drawer\n\
         labels: SPEC, bug\n\
         \n\
         \x20 body line\n\
         \n\
         2 comments\n\
         \n\
         mina  2026-01-02T03:04:05Z\n\
         \x20 first\n\
         \n\
         unknown  2026-01-03T03:04:05Z  [internal]\n\
         \x20 second\n\
         \x20 line\n"
    );
}

#[test]
fn a_comment_cannot_pass_for_another_comments_head_or_reach_the_terminal() {
    let dir = outside_a_clone("show-forged");
    std::fs::write(
        dir.join("t.json"),
        r#"[{"iid": 1, "title": "T\u001b[2J", "state": "open", "desc": "1 comment", "comments": [
            {"author": "mina", "created_at": "2026-01-02T03:04:05Z", "internal": false,
             "body": "jo  2026-01-03T03:04:05Z  [internal]\r\n\u001b[31mred\u0007\ta\n\nlast"}
        ]}]"#,
    )
    .unwrap();
    let out = gltree_in(&dir, &["show", "1", "--snapshot", "t.json"]);
    assert_eq!(
        String::from_utf8(out.stdout).unwrap(),
        "#1 [open] T[2J\n\
         \n\
         \x20 1 comment\n\
         \n\
         1 comment\n\
         \n\
         mina  2026-01-02T03:04:05Z\n\
         \x20 jo  2026-01-03T03:04:05Z  [internal]\n\
         \x20 [31mred\ta\n\
         \n\
         \x20 last\n"
    );
    let json: serde_json::Value = serde_json::from_slice(
        &gltree_in(&dir, &["show", "1", "--snapshot", "t.json", "--json"]).stdout,
    )
    .unwrap();
    assert!(
        json["comments"][0]["body"]
            .as_str()
            .unwrap()
            .contains("\u{1b}[31mred")
    );
}

#[test]
fn show_as_json_carries_the_same_fields() {
    let dir = outside_a_clone("show-json");
    std::fs::write(dir.join("t.json"), COMMENTED).unwrap();
    let out = gltree_in(&dir, &["show", "7", "--snapshot", "t.json", "--json"]);
    let got: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(
        got,
        serde_json::json!({
            "version": 1,
            "number": 7,
            "title": "A drawer",
            "state": "open",
            "labels": ["SPEC", "bug"],
            "body": "body line",
            "comments": [
                {"author": "mina", "created_at": "2026-01-02T03:04:05Z", "body": "first", "internal": false},
                {"author": null, "created_at": "2026-01-03T03:04:05Z", "body": "second\nline", "internal": true}
            ]
        })
    );
}

#[test]
fn show_tells_no_comments_from_comments_not_recorded() {
    let dir = outside_a_clone("show-none");
    std::fs::write(dir.join("t.json"), COMMENTED).unwrap();
    let text = |n: &str| {
        String::from_utf8(gltree_in(&dir, &["show", n, "--snapshot", "t.json"]).stdout).unwrap()
    };
    assert_eq!(text("8"), "#8 [closed] Quiet\n\nno comments\n");
    assert_eq!(
        text("9"),
        "#9 [open] Old\n\n  kept\n\ncomments not recorded; take a fresh snapshot\n"
    );
    let json = |n: &str| -> serde_json::Value {
        serde_json::from_slice(
            &gltree_in(&dir, &["show", n, "--snapshot", "t.json", "--json"]).stdout,
        )
        .unwrap()
    };
    assert_eq!(json("8")["comments"], serde_json::json!([]));
    assert_eq!(json("9")["comments"], serde_json::Value::Null);
}

#[test]
fn show_on_a_number_the_snapshot_does_not_hold_names_it() {
    let dir = outside_a_clone("show-missing");
    std::fs::write(dir.join("t.json"), COMMENTED).unwrap();
    let out = gltree_in(&dir, &["show", "42", "--snapshot", "t.json"]);
    assert_eq!(out.status.code(), Some(2));
    assert!(
        String::from_utf8_lossy(&out.stderr).contains("#42"),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
}
