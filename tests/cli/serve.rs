use super::support::*;
use std::path::Path;
use std::process::{Command, Output};

struct Served {
    child: std::process::Child,
    base: String,
}

impl Drop for Served {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

const BADGES: &str = "extra_keys = [\"marker\"]\n\n[[badges]]\nprefix = \"SP\"\nname = \"Spec\"\nextra = \"marker\"\nmissing = \"none yet\"\n";

fn serve_in(dir: &Path, snapshot: &str) -> Served {
    serve_from(&mut gltree_cmd(
        dir,
        &["serve", "--snapshot", snapshot, "--port", "0"],
    ))
}

fn serve_from(cmd: &mut Command) -> Served {
    use std::io::BufRead;
    let mut child = cmd.stdout(std::process::Stdio::piped()).spawn().unwrap();
    let stdout = child.stdout.take().unwrap();
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let mut line = String::new();
        let _ = std::io::BufReader::new(stdout).read_line(&mut line);
        let _ = tx.send(line);
    });
    let mut served = Served {
        child,
        base: String::new(),
    };
    let line = rx
        .recv_timeout(std::time::Duration::from_secs(10))
        .expect("serve printed no address within 10 s");
    assert!(
        line.starts_with("http://127.0.0.1:") && line.ends_with("/\n"),
        "{line:?}"
    );
    served.base = line.trim_end().trim_end_matches('/').to_string();
    served
}

fn read_families(base: &str) -> serde_json::Value {
    let start = std::time::Instant::now();
    loop {
        let (status, v) = json_of("GET", &format!("{base}/api/families"));
        assert_eq!((status, &v["version"]), (200, &serde_json::json!(9)), "{v}");
        if v["state"] != "reading" {
            return v;
        }
        assert!(
            start.elapsed() < std::time::Duration::from_secs(30),
            "still reading: {v}"
        );
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
}

fn json_of(method: &str, url: &str) -> (u16, serde_json::Value) {
    let (status, body) = http(method, url);
    (status, serde_json::from_str(&body).unwrap())
}

fn refreshed(base: &str) -> serde_json::Value {
    let (status, v) = json_of("POST", &format!("{base}/api/refresh"));
    assert_eq!(status, 200, "{v}");
    v
}

fn family_numbers(v: &serde_json::Value) -> Vec<u64> {
    v["tree"]["roots"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| r["number"].as_u64().unwrap())
        .collect()
}

#[test]
fn serve_answers_the_page_every_family_with_the_badges_and_one_tree() {
    let dir = clone_with_config("serve-answers", BADGES);
    let s = serve_in(&dir, &fixture_path());
    let (status, page) = http("GET", &format!("{}/", s.base));
    assert_eq!(status, 200);
    assert!(page.contains("<title>gltree</title>"), "{page}");
    let v = read_families(&s.base);
    assert_eq!(
        (v["state"].clone(), v["tree"]["version"].clone()),
        ("ready".into(), 5.into())
    );
    assert_eq!(family_numbers(&v), [1, 7, 8, 12, 14, 15, 17]);
    assert_eq!(
        v["badges"],
        serde_json::json!([{"prefix": "SP", "name": "Spec", "extra": "marker", "missing": "none yet"}])
    );
    let (status, t) = json_of("GET", &format!("{}/api/tree/3", s.base));
    assert_eq!(status, 200);
    assert_eq!(t["version"], 5);
    assert_eq!(t["roots"][0]["number"], 3);
    assert_eq!(
        (&t["roots"][0]["state"], &t["roots"][0]["closed_at"]),
        (&serde_json::json!("closed"), &serde_json::Value::Null)
    );
    assert_eq!(
        (&t["roots"][0]["related"], &t["roots"][0]["from"]),
        (&serde_json::json!([]), &serde_json::Value::Null)
    );
    assert_eq!(
        t["roots"][0]["children"][0]["extra"],
        serde_json::json!({"marker": "K-1"})
    );
    let (status, e) = json_of("GET", &format!("{}/api/tree/42", s.base));
    assert_eq!(status, 404);
    assert!(e["error"].as_str().unwrap().contains("#42"), "{e}");
    lists_no_repo_over_a_snapshot(&s.base);
}

fn lists_no_repo_over_a_snapshot(base: &str) {
    let (status, mut v) = json_of("GET", &format!("{base}/api/repos"));
    let read_at = v.as_object_mut().unwrap().remove("read_at");
    assert!(read_at.is_some(), "{v}");
    let nothing = serde_json::json!({"version": 9, "showing": "snapshot", "clone": null, "error": null, "repos": []});
    assert_eq!((status, v), (200, nothing));
}

#[test]
fn serve_refresh_reads_the_snapshot_file_again() {
    let dir = clone_with_config("serve-refresh", "");
    let snap = dir.join("t.json");
    std::fs::copy(fixture_path(), &snap).unwrap();
    let s = serve_in(&dir, "t.json");
    assert_eq!(read_families(&s.base)["state"], "ready");
    let title = |v: &serde_json::Value| {
        v["tree"]["roots"]
            .as_array()
            .unwrap()
            .iter()
            .find(|r| r["number"] == 17)
            .unwrap()["title"]
            .clone()
    };
    let text = std::fs::read_to_string(&snap).unwrap();
    assert!(text.contains("\"A finished feature\""));
    std::fs::write(
        &snap,
        text.replace("\"A finished feature\"", "\"A renamed feature\""),
    )
    .unwrap();
    let (_, before) = json_of("GET", &format!("{}/api/families", s.base));
    assert_eq!(title(&before), "A finished feature");
    let after = refreshed(&s.base);
    assert_eq!(title(&after), "A renamed feature");
    let (_, kept) = json_of("GET", &format!("{}/api/families", s.base));
    assert_eq!(title(&kept), "A renamed feature");
}

const VERSIONED: &str = r#"[
 {"iid": 1, "title": "ten", "state": "open", "desc": "", "labels": ["target::v0.10.0"]},
 {"iid": 2, "title": "nine", "state": "open", "desc": "", "labels": ["target::v0.9.0", "bug"]},
 {"iid": 3, "title": "nine done", "state": "closed", "desc": "", "labels": ["target::v0.9.0"]},
 {"iid": 4, "title": "some day", "state": "open", "desc": "", "labels": ["target::someday"]},
 {"iid": 5, "title": "not planned", "state": "open", "desc": "", "labels": ["bug"]},
 {"iid": 6, "title": "patch 26", "state": "open", "desc": "", "labels": ["target::3.0.26"]},
 {"iid": 7, "title": "in two", "state": "open", "desc": "", "labels": ["target::3.0.9", "target::0.13"]},
 {"iid": 8, "title": "closed over an open child", "state": "closed", "desc": "+++\nchildren = [9]\n+++\n", "labels": ["target::0.13"]},
 {"iid": 9, "title": "a child", "state": "open", "desc": "+++\nparent = 8\n+++\n", "labels": ["target::1.0"]},
 {"iid": 10, "title": "one", "state": "closed", "desc": "", "labels": ["target::1.0"]},
 {"iid": 11, "title": "a word", "state": "open", "desc": "", "labels": ["target::alpha"]},
 {"iid": 12, "title": "one oh one", "state": "open", "desc": "", "labels": ["target::1.0.1"]},
 {"iid": 13, "title": "one oh, as a tag", "state": "open", "desc": "", "labels": ["target::v1.0"]}
]"#;

fn served_versions(name: &str, config: &str) -> serde_json::Value {
    served_with(name, config, VERSIONED)["versions"].clone()
}

fn group(value: Option<&str>, roots: &[u64], done: u64, released: bool) -> serde_json::Value {
    serde_json::json!({"value": value, "roots": roots, "done": done,
        "open": roots.len() as u64 - done, "released": released, "dropped": false})
}

#[test]
fn serve_groups_the_roots_by_the_version_axis_in_version_order_and_the_roots_with_none_last() {
    assert_eq!(
        served_versions("serve-versions", AXIS),
        serde_json::json!([
            group(Some("v0.9.0"), &[2, 3], 1, false),
            group(Some("v0.10.0"), &[1], 0, false),
            group(Some("0.13"), &[7, 8], 0, false),
            group(Some("1.0"), &[10], 1, false),
            group(Some("v1.0"), &[13], 0, false),
            group(Some("1.0.1"), &[12], 0, false),
            group(Some("3.0.9"), &[7], 0, false),
            group(Some("3.0.26"), &[6], 0, false),
            group(Some("alpha"), &[11], 0, false),
            group(Some("someday"), &[4], 0, false),
            group(None, &[5], 0, false),
        ])
    );
}

#[test]
fn serve_puts_the_released_versions_after_the_roots_with_none_newest_first() {
    let config = format!("{AXIS}released = [\"v0.9.0\", \"0.8\", \"1.0\"]\n");
    assert_eq!(
        served_versions("serve-released", &config),
        serde_json::json!([
            group(Some("v0.10.0"), &[1], 0, false),
            group(Some("0.13"), &[7, 8], 0, false),
            group(Some("v1.0"), &[13], 0, false),
            group(Some("1.0.1"), &[12], 0, false),
            group(Some("3.0.9"), &[7], 0, false),
            group(Some("3.0.26"), &[6], 0, false),
            group(Some("alpha"), &[11], 0, false),
            group(Some("someday"), &[4], 0, false),
            group(None, &[5], 0, false),
            group(Some("1.0"), &[10], 1, true),
            group(Some("v0.9.0"), &[2, 3], 1, true),
        ])
    );
}

#[test]
fn serve_refresh_regroups_the_roots_after_a_label_changes() {
    let dir = clone_with_config("serve-regroup", AXIS);
    let snap = dir.join("v.json");
    std::fs::write(&snap, VERSIONED).unwrap();
    let s = serve_in(&dir, "v.json");
    let last = |v: &serde_json::Value| v["versions"].as_array().unwrap().last().unwrap().clone();
    assert_eq!(last(&read_families(&s.base)), group(None, &[5], 0, false));
    std::fs::write(
        &snap,
        VERSIONED.replace(r#""labels": ["bug"]"#, r#""labels": ["target::0.13"]"#),
    )
    .unwrap();
    let v = refreshed(&s.base);
    assert_eq!(v["versions"][2], group(Some("0.13"), &[5, 7, 8], 0, false));
    assert_eq!(last(&v), group(None, &[], 0, false));
}

#[test]
fn serve_puts_a_root_closed_with_a_dropped_label_and_no_version_last_and_apart() {
    let config = format!("{AXIS}released = [\"1.0\"]\ndropped = [\"bug\"]\n");
    let dir = clone_with_config("serve-dropped", &config);
    let snap = dir.join("v.json");
    std::fs::write(&snap, VERSIONED).unwrap();
    let s = serve_in(&dir, "v.json");
    let from_someday = |v: &serde_json::Value| v["versions"].as_array().unwrap()[8..].to_vec();
    let open = read_families(&s.base);
    assert_eq!(open["badges"][0]["dropped"], serde_json::json!(["bug"]));
    assert_eq!(
        from_someday(&open),
        [
            group(Some("someday"), &[4], 0, false),
            group(None, &[5], 0, false),
            group(Some("1.0"), &[10], 1, true),
        ]
    );
    let text = r#""title": "not planned", "state": "open""#;
    assert!(VERSIONED.contains(text));
    std::fs::write(
        &snap,
        VERSIONED.replace(text, &text.replace("open", "closed")),
    )
    .unwrap();
    let closed = refreshed(&s.base);
    let mut dropped = group(None, &[5], 1, false);
    dropped["dropped"] = true.into();
    assert_eq!(
        from_someday(&closed),
        [
            group(Some("someday"), &[4], 0, false),
            group(None, &[], 0, false),
            group(Some("1.0"), &[10], 1, true),
            dropped,
        ]
    );
}

#[test]
fn serve_with_no_version_axis_answers_no_groups() {
    assert_eq!(
        served_versions(
            "serve-no-axis",
            "[[badges]]\nprefix = \"target::\"\nname = \"Target\"\n"
        ),
        serde_json::Value::Null
    );
}

#[test]
fn serve_refuses_a_second_version_axis_or_a_released_list_off_the_axis_and_prints_no_address() {
    for (name, config, words) in [
        (
            "serve-two-axes",
            format!("{AXIS}[[badges]]\nprefix = \"ver::\"\nname = \"Ver\"\nversion = true\n"),
            ["target::", "ver::"],
        ),
        (
            "serve-released-off-axis",
            format!(
                "{AXIS}[[badges]]\nprefix = \"area::\"\nname = \"Area\"\nreleased = [\"1.0\"]\n"
            ),
            ["area::", "released"],
        ),
    ] {
        let dir = clone_with_config(name, &config);
        let out = serve_that_stops(&dir, &["--snapshot", &fixture_path()]);
        assert_eq!(out.status.code(), Some(2), "{name}");
        assert!(out.stdout.is_empty(), "{name}");
        let err = String::from_utf8_lossy(&out.stderr);
        assert!(
            err.contains(".gltree.toml") && words.iter().all(|w| err.contains(w)),
            "{name}: {err}"
        );
    }
}

const PRIORITY: &str = "[[badges]]\nprefix = \"priority::\"\nname = \"Priority\"\norder = [\"high\", \"medium\", \"low\"]\n";

const PRIORITISED: &str = r#"[
 {"iid": 1, "title": "low", "state": "open", "desc": "", "labels": ["priority::low"]},
 {"iid": 2, "title": "medium", "state": "open", "desc": "", "labels": ["bug", "priority::medium"]},
 {"iid": 3, "title": "high", "state": "open", "desc": "", "labels": ["priority::high"]},
 {"iid": 4, "title": "not judged", "state": "open", "desc": "", "labels": ["bug"]},
 {"iid": 5, "title": "mistyped", "state": "open", "desc": "", "labels": ["priority::urgnet"]},
 {"iid": 6, "title": "another word", "state": "open", "desc": "", "labels": ["priority::asap"]},
 {"iid": 7, "title": "high and done", "state": "closed", "desc": "", "labels": ["priority::high"]}
]"#;

fn served_with(name: &str, config: &str, snapshot: &str) -> serde_json::Value {
    let dir = clone_with_config(name, config);
    std::fs::write(dir.join("s.json"), snapshot).unwrap();
    let s = serve_in(&dir, "s.json");
    let v = read_families(&s.base);
    assert_eq!(v["state"], "ready", "{v}");
    v
}

#[test]
fn serve_groups_the_roots_by_priority_as_the_badge_orders_it_then_other_values_then_none() {
    assert_eq!(
        served_with("serve-priorities", PRIORITY, PRIORITISED)["priorities"],
        serde_json::json!([
            {"value": "high", "roots": [3, 7]},
            {"value": "medium", "roots": [2]},
            {"value": "low", "roots": [1]},
            {"value": "asap", "roots": [6]},
            {"value": "urgnet", "roots": [5]},
            {"value": null, "roots": [4]},
        ])
    );
}

#[test]
fn serve_puts_a_root_with_two_priorities_in_the_group_of_the_more_urgent_only() {
    let snapshot = r#"[
 {"iid": 1, "title": "low and high", "state": "open", "desc": "", "labels": ["priority::low", "priority::high"]},
 {"iid": 2, "title": "high and medium", "state": "open", "desc": "", "labels": ["priority::high", "priority::medium"]},
 {"iid": 3, "title": "not listed and low", "state": "open", "desc": "", "labels": ["priority::asap", "priority::low"]},
 {"iid": 4, "title": "two not listed", "state": "open", "desc": "", "labels": ["priority::urgnet", "priority::asap"]}
]"#;
    assert_eq!(
        served_with("serve-two-priorities", PRIORITY, snapshot)["priorities"],
        serde_json::json!([
            {"value": "high", "roots": [1, 2]},
            {"value": "low", "roots": [3]},
            {"value": "asap", "roots": [4]},
            {"value": null, "roots": []},
        ])
    );
}

#[test]
fn serve_reads_no_priority_from_a_childs_label() {
    let snapshot = r#"[
 {"iid": 1, "title": "parent", "state": "open", "desc": "+++\nchildren = [2]\n+++\n", "labels": ["priority::low"]},
 {"iid": 2, "title": "child", "state": "open", "desc": "+++\nparent = 1\n+++\n", "labels": ["priority::high"]}
]"#;
    assert_eq!(
        served_with("serve-child-priority", PRIORITY, snapshot)["priorities"],
        serde_json::json!([
            {"value": "low", "roots": [1]},
            {"value": null, "roots": []},
        ])
    );
}

#[test]
fn serve_with_no_priority_order_answers_no_priorities_and_the_badge_as_the_config_has_it() {
    let config = "[[badges]]\nprefix = \"priority::\"\nname = \"Priority\"\n";
    let v = served_with("serve-no-order", config, PRIORITISED);
    assert_eq!(
        (&v["priorities"], &v["badges"]),
        (
            &serde_json::Value::Null,
            &serde_json::json!([{"prefix": "priority::", "name": "Priority", "extra": null, "missing": null}])
        )
    );
    assert!(v.as_object().unwrap().contains_key("priorities"), "{v}");
}

#[test]
fn serve_answers_no_priorities_until_a_read_succeeds() {
    let dir = clone_with_config("serve-priorities-unread", PRIORITY);
    std::fs::write(dir.join("s.json"), "not a snapshot").unwrap();
    let s = serve_in(&dir, "s.json");
    let failed = read_families(&s.base);
    assert_eq!(
        (&failed["state"], &failed["priorities"]),
        (&serde_json::json!("failed"), &serde_json::Value::Null)
    );
}

#[test]
fn serve_refresh_moves_a_root_to_the_priority_its_label_was_changed_to() {
    let dir = clone_with_config("serve-reprioritise", PRIORITY);
    let snap = dir.join("s.json");
    std::fs::write(&snap, PRIORITISED).unwrap();
    let s = serve_in(&dir, "s.json");
    let high = |v: &serde_json::Value| v["priorities"][0].clone();
    assert_eq!(
        high(&read_families(&s.base)),
        serde_json::json!({"value": "high", "roots": [3, 7]})
    );
    std::fs::write(
        &snap,
        PRIORITISED.replace(r#"["priority::low"]"#, r#"["priority::high"]"#),
    )
    .unwrap();
    assert_eq!(
        high(&refreshed(&s.base)),
        serde_json::json!({"value": "high", "roots": [1, 3, 7]})
    );
}

#[test]
fn serve_refuses_an_ambiguous_priority_order_naming_the_badge_and_prints_no_address() {
    let badge = |prefix: &str, rest: &str| {
        format!("[[badges]]\nprefix = \"{prefix}\"\nname = \"B\"\n{rest}\n")
    };
    for (name, config, why) in [
        (
            "serve-two-orders",
            badge("priority::", "order = [\"high\"]") + &badge("urgency::", "order = [\"now\"]"),
            "badges `priority::`, `urgency::` all set order; only one badge may be the priority axis",
        ),
        (
            "serve-order-on-the-version-axis",
            badge("target::", "version = true\norder = [\"1.0\"]"),
            "badge `target::` sets order but is the version axis, which has an order of its own",
        ),
        (
            "serve-empty-order",
            badge("priority::", "order = []"),
            "badge `priority::` lists no value in order",
        ),
        (
            "serve-repeated-order",
            badge("priority::", "order = [\"high\", \"low\", \"high\"]"),
            "badge `priority::` lists `high` twice in order",
        ),
    ] {
        let dir = clone_with_config(name, &config);
        let out = serve_that_stops(&dir, &["--snapshot", &fixture_path()]);
        assert_eq!(out.status.code(), Some(2), "{name}");
        assert!(out.stdout.is_empty(), "{name}");
        let err = String::from_utf8_lossy(&out.stderr);
        assert!(
            err.starts_with(&format!("gltree: .gltree.toml: {why}")),
            "{name}: {err}"
        );
    }
}

#[test]
fn serve_does_not_listen_beyond_loopback() {
    let dir = clone_with_config("serve-loopback", "");
    let s = serve_in(&dir, &fixture_path());
    let port: u16 = s.base.rsplit(':').next().unwrap().parse().unwrap();
    let probe = std::net::UdpSocket::bind("0.0.0.0:0").unwrap();
    probe
        .connect("192.0.2.1:9")
        .expect("this test needs a network address besides loopback");
    let ip = probe.local_addr().unwrap().ip();
    assert!(!ip.is_loopback() && !ip.is_unspecified(), "{ip}");
    assert_eq!(http("GET", &format!("{}/api/families", s.base)).0, 200);
    let outside = std::net::TcpStream::connect_timeout(
        &std::net::SocketAddr::new(ip, port),
        std::time::Duration::from_secs(3),
    );
    assert!(outside.is_err(), "{ip}:{port} answered");
}

fn serve_that_stops(dir: &Path, args: &[&str]) -> Output {
    let mut child = gltree_cmd(dir, &["serve"])
        .args(args)
        .args(["--port", "0"])
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    let start = std::time::Instant::now();
    while child.try_wait().unwrap().is_none() {
        if start.elapsed() > std::time::Duration::from_secs(30) {
            let _ = child.kill();
            let out = child.wait_with_output().unwrap();
            panic!(
                "serve kept running: {}",
                String::from_utf8_lossy(&out.stdout)
            );
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    child.wait_with_output().unwrap()
}

#[test]
fn serve_refuses_a_badge_whose_extra_key_is_not_declared_and_prints_no_address() {
    let dir = clone_with_config(
        "serve-bad-badge",
        "extra_keys = [\"marker\"]\n[[badges]]\nprefix = \"SP\"\nname = \"Spec\"\nextra = \"other\"\n",
    );
    let out = serve_that_stops(&dir, &["--snapshot", &fixture_path()]);
    assert_eq!(out.status.code(), Some(2));
    assert!(out.stdout.is_empty());
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(err.contains("other") && err.contains("extra_keys"), "{err}");
}

#[test]
fn serve_with_a_malformed_snapshot_prints_its_address_then_answers_failed_and_says_why() {
    use std::io::BufRead;
    use std::time::{Duration, Instant};
    let dir = clone_with_config("serve-malformed", "");
    std::fs::write(dir.join("bad.json"), "not a snapshot").unwrap();
    let mut s = serve_from(
        gltree_cmd(&dir, &["serve", "--snapshot", "bad.json", "--port", "0"])
            .stderr(std::process::Stdio::piped()),
    );
    let err = std::io::BufReader::new(s.child.stderr.take().unwrap());
    let (tx, lines) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        for line in err.lines().map_while(Result::ok) {
            if tx.send(line).is_err() {
                break;
            }
        }
    });
    let v = read_families(&s.base);
    assert_eq!(
        (&v["state"], &v["tree"]),
        (&serde_json::json!("failed"), &serde_json::Value::Null)
    );
    let why = v["error"].as_str().unwrap();
    assert!(why.contains("the snapshot file is malformed"), "{why}");
    let mut said = String::new();
    let until = Instant::now() + Duration::from_secs(10);
    while !said.contains("the first read failed") {
        let left = until.saturating_duration_since(Instant::now());
        match lines.recv_timeout(left) {
            Ok(line) => said += &(line + "\n"),
            Err(_) => break,
        }
    }
    let _ = s.child.kill();
    let _ = s.child.wait();
    assert!(
        said.contains("reading the whole tracker")
            && said.contains("the first read failed: the snapshot file is malformed"),
        "{said}"
    );
}

#[test]
fn serve_prints_its_address_while_the_first_read_still_waits_on_the_server() {
    let silent = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = silent.local_addr().unwrap().port();
    std::thread::spawn(move || {
        let held: Vec<_> = silent.incoming().collect();
        drop(held);
    });
    let dir = clone_with_origin("serve-address-first");
    glab_for(&dir, &[("gitlab.example.invalid", port)]);
    let s = serve_the_list(&dir, &dir, None);
    let base = &s.base;
    let (status, v) = json_of("GET", &format!("{base}/api/families"));
    assert_eq!(
        (status, &v["version"], &v["state"], &v["tree"]),
        (
            200,
            &serde_json::json!(9),
            &serde_json::json!("reading"),
            &serde_json::Value::Null
        ),
        "{v}"
    );
}

#[test]
fn serve_with_a_snapshot_it_cannot_read_stops_before_printing_an_address() {
    let dir = clone_with_config("serve-no-snapshot", "");
    let out = serve_that_stops(&dir, &["--snapshot", "none.json"]);
    assert_eq!(out.status.code(), Some(2));
    assert!(out.stdout.is_empty());
    assert!(String::from_utf8_lossy(&out.stderr).contains("none.json"));
}

fn toplevel(dir: &Path) -> String {
    let out = Command::new("git")
        .args(["rev-parse", "--show-toplevel"])
        .current_dir(dir)
        .output()
        .unwrap();
    assert!(out.status.success());
    String::from_utf8(out.stdout).unwrap().trim().to_string()
}

fn in_home(home: &Path, args: &[&str]) -> Output {
    let mut cmd = gltree_cmd(home, args);
    at_home(&mut cmd, home).output().unwrap()
}

#[test]
fn serve_add_list_and_remove_keep_the_list_in_the_home_folder() {
    let home = outside_a_clone("serve-list-home");
    let app = clone_of(
        "serve-list-app",
        "https://gitlab.example.invalid/team/app.git",
    );
    let web = clone_of(
        "serve-list-web",
        "git@gitlab.example.invalid:team/sub/web.git",
    );
    let (app_top, web_top) = (toplevel(&app), toplevel(&web));
    let app_path = app.to_string_lossy().into_owned();
    let web_path = web.to_string_lossy().into_owned();
    assert_eq!(
        text_of(&in_home(&home, &["serve", "list"])),
        (Some(0), String::new(), String::new())
    );
    assert_eq!(
        text_of(&in_home(&home, &["serve", "add", &app_path])),
        (
            Some(0),
            format!("registered app: {app_top}\n"),
            String::new()
        )
    );
    let (code, out, err) = text_of(&in_home(
        &home,
        &["serve", "add", &web_path, "--name", "app"],
    ));
    assert_eq!((code, out.as_str()), (Some(2), ""));
    assert!(err.contains("already registered as `app`"), "{err}");
    assert_eq!(
        text_of(&in_home(
            &home,
            &["serve", "add", &web_path, "--name", "site"]
        ))
        .1,
        format!("registered site: {web_top}\n")
    );
    assert_eq!(
        text_of(&in_home(&home, &["serve", "list"])).1,
        format!("app  {app_top}\nsite  {web_top}\n")
    );
    let file = home.join(".gltree").join("repos.toml");
    let kept = std::fs::read_to_string(&file).unwrap();
    assert!(kept.contains("name = \"site\""), "{kept}");
    assert_eq!(
        text_of(&in_home(&home, &["serve", "remove", "app"])),
        (Some(0), format!("removed app: {app_top}\n"), String::new())
    );
    let (code, _, err) = text_of(&in_home(&home, &["serve", "remove", "app"]));
    assert_eq!(code, Some(2));
    assert!(
        err.contains("`app`") && err.contains("registered: site"),
        "{err}"
    );
    assert_eq!(
        text_of(&in_home(&home, &["serve", "list"])).1,
        format!("site  {web_top}\n")
    );
    let (code, _, err) = text_of(&in_home(&home, &["serve", "list", "--port", "1"]));
    assert_eq!(code, Some(2), "{err}");
}

#[test]
fn serve_add_refuses_what_is_not_a_clone_of_a_gitlab_project_and_writes_nothing() {
    let home = outside_a_clone("serve-refuse-home");
    let plain = outside_a_clone("serve-refuse-plain");
    let bad = clone_of("serve-refuse-bad-origin", "notaurl");
    let bare = clone_without_config("serve-refuse-no-origin");
    let good = clone_of(
        "serve-refuse-good",
        "https://gitlab.example.invalid/team/app.git",
    );
    let gone = home.join("gone");
    for (path, name, says) in [
        (&*plain, None, "is not a git clone"),
        (gone.as_path(), None, "is not a git clone"),
        (&*bad, None, "names no host and project path"),
        (&*bare, None, "origin"),
        (&*good, Some("a b"), "cannot name a repo"),
        (&*good, Some("a&b=c"), "cannot name a repo"),
    ] {
        let path = path.to_string_lossy().into_owned();
        let mut args = vec!["serve", "add", path.as_str()];
        args.extend(name.iter().flat_map(|n| ["--name", n]));
        let (code, out, err) = text_of(&in_home(&home, &args));
        assert_eq!((code, out.as_str()), (Some(2), ""), "{args:?}");
        assert!(err.contains(says), "{args:?}: {err}");
        assert!(!home.join(".gltree").exists(), "{args:?} wrote the list");
    }
}

#[test]
fn a_repo_list_that_cannot_be_read_stops_serve_before_the_address_but_not_a_snapshot() {
    let home = outside_a_clone("serve-bad-list");
    std::fs::create_dir_all(home.join(".gltree")).unwrap();
    std::fs::write(home.join(".gltree").join("repos.toml"), "not toml").unwrap();
    let mut child = gltree_cmd(&home, &["serve", "--port", "0"]);
    let out = at_home(&mut child, &home).output().unwrap();
    let (code, out, err) = text_of(&out);
    assert_eq!((code, out.as_str()), (Some(2), ""));
    assert!(
        err.contains("repos.toml") && err.contains("malformed"),
        "{err}"
    );
    let s = serve_from(at_home(
        &mut gltree_cmd(
            &home,
            &["serve", "--snapshot", &fixture_path(), "--port", "0"],
        ),
        &home,
    ));
    assert_eq!(read_families(&s.base)["state"], "ready");
}

fn node(iid: u64, state: &str, title: &str, desc: &str, links: &[u64]) -> serde_json::Value {
    serde_json::json!({
        "iid": iid.to_string(),
        "title": title,
        "state": state,
        "webUrl": format!("https://gitlab.example.invalid/x/-/issues/{iid}"),
        "widgets": [
            {"description": desc},
            {"linkedItems": {"pageInfo": {"hasNextPage": false}, "nodes":
                links.iter().map(|l| serde_json::json!({"workItem": {"iid": l.to_string()}})).collect::<Vec<_>>()}}
        ]
    })
}

fn stand_in(
    nodes: Vec<serde_json::Value>,
) -> (u16, std::sync::Arc<std::sync::atomic::AtomicUsize>) {
    let (port, hits, _) = stand_in_keeping(nodes);
    (port, hits)
}

fn page_of(nodes: Vec<serde_json::Value>) -> String {
    serde_json::json!({"data": {"project": {"workItems": {
        "pageInfo": {"hasNextPage": false, "endCursor": null}, "nodes": nodes}}}})
    .to_string()
}

fn stand_in_keeping(
    nodes: Vec<serde_json::Value>,
) -> (
    u16,
    std::sync::Arc<std::sync::atomic::AtomicUsize>,
    std::sync::Arc<std::sync::Mutex<Vec<String>>>,
) {
    let hits = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let counted = std::sync::Arc::clone(&hits);
    let asked = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
    let kept = std::sync::Arc::clone(&asked);
    let body = page_of(nodes);
    let port = local_server(move |_| {
        move |request: Request| {
            kept.lock().unwrap().push(request.body);
            counted.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            Answer {
                status: 200,
                headers: vec![("Content-Type".into(), "application/json".into())],
                body: body.clone().into(),
            }
        }
    });
    (port, hits, asked)
}

fn read_repos(base: &str) -> serde_json::Value {
    let start = std::time::Instant::now();
    loop {
        let (status, v) = json_of("GET", &format!("{base}/api/repos"));
        assert_eq!((status, &v["version"]), (200, &serde_json::json!(9)), "{v}");
        if v["repos"]
            .as_array()
            .unwrap()
            .iter()
            .all(|r| r["state"] != "reading")
        {
            return v;
        }
        assert!(
            start.elapsed() < std::time::Duration::from_secs(30),
            "still reading: {v}"
        );
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
}

#[test]
fn serve_reads_an_item_with_the_html_gitlab_renders_for_the_repo_named() {
    let home = outside_a_clone("serve-item-home");
    let mut root = node(1, "OPEN", "app root", "+++\nchildren = []\n+++\nbody", &[]);
    root["widgets"][0]["descriptionHtml"] = serde_json::json!("<p>body</p>");
    root["widgets"]
        .as_array_mut()
        .unwrap()
        .push(serde_json::json!({"notes": {
            "pageInfo": {"hasNextPage": false, "endCursor": null},
            "nodes": [{"system": false, "internal": true, "createdAt": "2026-01-01T00:00:00Z",
                       "body": "a comment", "bodyHtml": "<p>a comment</p>",
                       "author": {"username": "mina"}}]}}));
    let (port, _, asked) = stand_in_keeping(vec![root]);
    let app = clone_of("serve-item-app", "https://app.example.invalid/team/app.git");
    let path = app.to_string_lossy().into_owned();
    assert_eq!(
        in_home(&home, &["serve", "add", path.as_str()])
            .status
            .code(),
        Some(0)
    );
    glab_for(&home, &[("app.example.invalid", port)]);
    let s = serve_the_list(&home, &home, None);
    read_repos(&s.base);
    let before = asked.lock().unwrap().len();
    let (status, v) = json_of("GET", &format!("{}/api/item/1?repo=app", s.base));
    assert_eq!(status, 200, "{v}");
    assert_eq!(
        (&v["version"], &v["number"], &v["title"], &v["body_html"]),
        (
            &serde_json::json!(9),
            &serde_json::json!(1),
            &serde_json::json!("app root"),
            &serde_json::json!("<p>body</p>")
        )
    );
    assert_eq!(
        v["comments"],
        serde_json::json!([{"author": "mina", "created_at": "2026-01-01T00:00:00Z",
            "internal": true, "body": "a comment", "body_html": "<p>a comment</p>"}])
    );
    let asked = asked.lock().unwrap();
    assert_eq!(asked.len(), before + 1);
    let query = &asked[before];
    assert!(
        query.contains("descriptionHtml") && query.contains("bodyHtml"),
        "{query}"
    );
    assert!(
        !asked[..before].iter().any(|q| q.contains("Html")),
        "the full read asked for HTML"
    );
    assert_eq!(json_of("GET", &format!("{}/api/item/1", s.base)).0, 400);
}

#[test]
fn serve_from_a_snapshot_reads_an_item_with_no_html() {
    let dir = clone_with_config("serve-item-snapshot", BADGES);
    let s = serve_in(&dir, &fixture_path());
    let (status, v) = json_of("GET", &format!("{}/api/item/1", s.base));
    assert_eq!((status, &v["number"]), (200, &serde_json::json!(1)), "{v}");
    assert!(v["body"].is_string(), "{v}");
    assert_eq!(v["body_html"], serde_json::Value::Null);
    assert_eq!(json_of("GET", &format!("{}/api/item/99999", s.base)).0, 404);
}

#[test]
fn serve_with_repos_registered_shows_each_wherever_it_runs_and_refreshes_the_one_named() {
    use std::sync::atomic::Ordering::SeqCst;
    let home = outside_a_clone("serve-registered-home");
    let (app_port, app_hits) = stand_in(vec![
        node(1, "OPEN", "app root", "+++\nchildren = [2]\n+++\n", &[2]),
        node(2, "OPEN", "app child", "+++\nparent = 1\n+++\n", &[1]),
        node(3, "CLOSED", "app done", "", &[]),
    ]);
    let (web_port, web_hits) = stand_in(vec![node(5, "OPEN", "web root", "", &[])]);
    let app = clone_of(
        "serve-registered-app",
        "https://app.example.invalid/team/app.git",
    );
    let web = clone_of(
        "serve-registered-web",
        "https://web.example.invalid/team/web.git",
    );
    let gone = clone_of(
        "serve-registered-gone",
        "https://app.example.invalid/team/gone.git",
    );
    std::fs::write(
        app.join(".gltree.toml"),
        "[[badges]]\nprefix = \"SP\"\nname = \"Spec\"\n",
    )
    .unwrap();
    for (dir, name) in [(&app, None), (&web, Some("site")), (&gone, None)] {
        let path = dir.to_string_lossy().into_owned();
        let mut args = vec!["serve", "add", path.as_str()];
        args.extend(name.iter().flat_map(|n| ["--name", n]));
        assert_eq!(in_home(&home, &args).status.code(), Some(0), "{args:?}");
    }
    std::fs::remove_dir_all(&gone).unwrap();
    glab_for(
        &home,
        &[
            ("app.example.invalid", app_port),
            ("web.example.invalid", web_port),
        ],
    );
    let s = serve_the_list(&home, &home, None);
    let v = read_repos(&s.base);
    let repos = v["repos"].as_array().unwrap();
    let field = |k: &str| repos.iter().map(|r| r[k].clone()).collect::<Vec<_>>();
    assert_eq!(field("name"), ["app", "site", "gone"]);
    assert_eq!(field("state"), ["ready", "ready", "failed"]);
    assert_eq!(
        field("open"),
        [
            serde_json::json!(2),
            serde_json::json!(1),
            serde_json::Value::Null
        ]
    );
    assert_eq!(
        field("families"),
        [
            serde_json::json!(2),
            serde_json::json!(1),
            serde_json::Value::Null
        ]
    );
    let why = repos[2]["error"].as_str().unwrap();
    assert!(why.contains("it is not there"), "{why}");
    let (status, f) = json_of("GET", &format!("{}/api/families?repo=site", s.base));
    assert_eq!(
        (status, &f["repo"], family_numbers(&f)),
        (200, &serde_json::json!("site"), vec![5])
    );
    let (status, f) = json_of("GET", &format!("{}/api/families?repo=app", s.base));
    assert_eq!((status, family_numbers(&f)), (200, vec![1, 3]));
    assert_eq!(f["badges"][0]["name"], "Spec");
    assert_eq!(json_of("GET", &format!("{}/api/families", s.base)).0, 400);
    assert_eq!(
        json_of("GET", &format!("{}/api/families?repo=nope", s.base)).0,
        404
    );
    let (status, g) = json_of("GET", &format!("{}/api/families?repo=gone", s.base));
    assert_eq!((status, &g["state"]), (200, &serde_json::json!("failed")));
    assert_eq!((app_hits.load(SeqCst), web_hits.load(SeqCst)), (1, 1));
    let (status, r) = json_of("POST", &format!("{}/api/refresh?repo=app", s.base));
    assert_eq!(
        (status, &r["repo"], &r["state"]),
        (200, &serde_json::json!("app"), &serde_json::json!("ready"))
    );
    assert_eq!((app_hits.load(SeqCst), web_hits.load(SeqCst)), (2, 1));
    std::fs::write(
        app.join(".gltree.toml"),
        "[[badges]]\nprefix = \"SP\"\nname = \"Specification\"\n",
    )
    .unwrap();
    let (_, f) = json_of("GET", &format!("{}/api/families?repo=app", s.base));
    assert_eq!(f["badges"][0]["name"], "Spec");
    let (status, r) = json_of("POST", &format!("{}/api/refresh?repo=app", s.base));
    assert_eq!(
        (status, &r["badges"][0]["name"]),
        (200, &serde_json::json!("Specification"))
    );
    let at = r["read_at"].clone();
    std::fs::write(app.join(".gltree.toml"), "root_lable = \"X\"\n").unwrap();
    let (status, r) = json_of("POST", &format!("{}/api/refresh?repo=app", s.base));
    let why = r["error"].as_str().unwrap();
    assert_eq!(status, 502, "{r}");
    assert!(
        why.contains("serve-registered-app")
            && why.contains(".gltree.toml: ")
            && why.contains("root_lable"),
        "{why}"
    );
    let (_, f) = json_of("GET", &format!("{}/api/families?repo=app", s.base));
    assert_eq!(
        (
            &f["state"],
            family_numbers(&f),
            &f["read_at"],
            &f["badges"][0]["name"]
        ),
        (
            &serde_json::json!("failed"),
            vec![1, 3],
            &at,
            &serde_json::json!("Specification")
        )
    );
    let (_, f) = json_of("GET", &format!("{}/api/families?repo=site", s.base));
    assert_eq!(
        (&f["state"], family_numbers(&f)),
        (&serde_json::json!("ready"), vec![5])
    );
    drop(s);
    let s = serve_in_home(&home, &["--snapshot", &fixture_path()]);
    lists_no_repo_over_a_snapshot(&s.base);
    assert_eq!(read_families(&s.base)["repo"], serde_json::Value::Null);
}

fn glab_for(home: &Path, hosts: &[(&str, u16)]) {
    glab_keeping("token: a-token", home, hosts);
}

fn glab_keeping(credential: &str, home: &Path, hosts: &[(&str, u16)]) {
    let glab = home.join("glab");
    std::fs::create_dir_all(&glab).unwrap();
    let hosts: String = hosts
        .iter()
        .map(|(host, port)| {
            format!(
                "    {host}:\n        api_host: 127.0.0.1:{port}\n        api_protocol: http\n        {credential}\n"
            )
        })
        .collect();
    write_glab_config(&glab.join("config.yml"), format!("hosts:\n{hosts}"));
}

fn serve_the_list(dir: &Path, home: &Path, token: Option<&str>) -> Served {
    serve_from(&mut serving_the_list(dir, home, token))
}

fn serving_the_list(dir: &Path, home: &Path, token: Option<&str>) -> Command {
    let mut cmd = gltree_cmd(dir, &["serve", "--port", "0"]);
    with_token(at_home(&mut cmd, home), token)
        .env("GLAB_CONFIG_DIR", home.join("glab"))
        .stderr(std::process::Stdio::null());
    cmd
}

#[test]
fn a_repo_whose_host_gitlab_token_is_withheld_from_fails_its_tab_only() {
    let home = outside_a_clone("serve-withheld-home");
    let (port, _) = stand_in(vec![node(1, "OPEN", "a root", "", &[])]);
    glab_for(&home, &[("app.example.invalid", port)]);
    let clones = ["app", "other"].map(|name| {
        let origin = format!("https://{name}.example.invalid/team/{name}.git");
        clone_of(&format!("serve-withheld-{name}"), &origin)
    });
    for clone in &clones {
        let path = clone.to_string_lossy();
        let out = in_home(&home, &["serve", "add", &path]);
        assert_eq!(out.status.code(), Some(0), "{}", stderr_of(&out));
    }
    let s = serve_the_list(&home, &home, Some("env-token"));
    let v = read_repos(&s.base);
    let states: Vec<_> = v["repos"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| (r["name"].as_str().unwrap(), r["state"].as_str().unwrap()))
        .collect();
    assert_eq!(states, [("app", "ready"), ("other", "failed")], "{v}");
    let (status, v) = json_of("POST", &format!("{}/api/refresh?repo=other", s.base));
    let why = v["error"].as_str().unwrap();
    assert_eq!(status, 502, "{v}");
    assert!(
        why.contains("GITLAB_TOKEN was withheld for other.example.invalid"),
        "{why}"
    );
}

#[cfg(unix)]
#[test]
fn repos_on_hosts_whose_tokens_glab_keeps_are_each_asked_for_in_their_clone_one_at_a_time() {
    let home = outside_a_clone("serve-keyring-home");
    let port = local_server(|_| {
        |request: Request| {
            let title = format!("sent {}", request.authorization);
            ok(page_of(vec![node(1, "OPEN", &title, "", &[])]))
        }
    });
    let names = ["app", "web", "docs"];
    let hosts = names.map(|name| format!("{name}.example.invalid"));
    let hosts = hosts.each_ref().map(|host| (host.as_str(), port));
    glab_keeping("use_keyring: \"true\"", &home, &hosts);
    let answer = glab_success(&format!("http://127.0.0.1:{port}"), "%s-token");
    let bin = stand_in_glab(
        &home,
        &format!(
            r#"mkdir "$here/running" || touch "$here/two-at-once"
sleep 0.2
rmdir "$here/running"
name=${{4#https://}}
name=${{name%%.*}}
pwd -P > "$here/$name-folder"
test -f "$GLAB_CONFIG_DIR/config.yml" || exit 1
printf '{answer}\n' "$name""#
        ),
    );
    let clones = names.map(|name| {
        let origin = format!("https://{name}.example.invalid/team/{name}.git");
        clone_of(&format!("serve-keyring-{name}"), &origin)
    });
    for clone in &clones {
        let out = in_home(&home, &["serve", "add", &clone.to_string_lossy()]);
        assert_eq!(out.status.code(), Some(0), "{}", stderr_of(&out));
    }
    let mut cmd = serving_the_list(&home, &home, None);
    cmd.env("GLAB_CONFIG_DIR", "glab");
    let s = serve_from(with_glab(&mut cmd, &bin));
    read_repos(&s.base);
    for (name, clone) in names.iter().zip(&clones) {
        let (_, v) = json_of("GET", &format!("{}/api/families?repo={name}", s.base));
        assert_eq!(
            v["tree"]["roots"][0]["title"],
            format!("sent Bearer {name}-token"),
            "{v}"
        );
        let folder = std::fs::read_to_string(bin.join(format!("{name}-folder"))).unwrap();
        assert_eq!(
            Path::new(folder.trim_end()),
            clone.canonicalize().unwrap(),
            "{name}"
        );
    }
    assert!(!bin.join("two-at-once").exists());
}

fn asked(method: &str, url: &str, sent: serde_json::Value) -> (u16, serde_json::Value) {
    let (status, body) = http_sending(method, url, &sent.to_string());
    (status, serde_json::from_str(&body).unwrap())
}

fn repo_names(v: &serde_json::Value) -> Vec<&str> {
    v["repos"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| r["name"].as_str().unwrap())
        .collect()
}

#[test]
fn a_change_from_the_command_line_and_one_from_the_page_are_both_kept_while_serving() {
    let home = outside_a_clone("serve-both-home");
    let (port, _) = stand_in(vec![node(1, "OPEN", "a root", "", &[])]);
    glab_for(&home, &[("app.example.invalid", port)]);
    let folders = ["app", "web", "docs"].map(|name| {
        let origin = format!("https://app.example.invalid/team/{name}.git");
        clone_of(&format!("serve-both-{name}"), &origin)
    });
    let clones = folders
        .each_ref()
        .map(|dir| dir.to_string_lossy().into_owned());
    let on_the_command_line = |args: &[&str]| {
        let out = in_home(&home, args);
        assert_eq!(out.status.code(), Some(0), "{args:?}: {}", stderr_of(&out));
    };
    on_the_command_line(&["serve", "add", &clones[0]]);
    let s = serve_the_list(&home, &home, None);
    let repos = format!("{}/api/repos", s.base);
    assert_eq!(repo_names(&read_repos(&s.base)), ["app"]);
    on_the_command_line(&["serve", "add", &clones[1]]);
    let (status, v) = asked("POST", &repos, serde_json::json!({"path": clones[2]}));
    assert_eq!((status, repo_names(&v)), (200, vec!["app", "web", "docs"]));
    let v = read_repos(&s.base);
    let states: Vec<_> = v["repos"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| &r["state"])
        .collect();
    assert_eq!(states, ["ready"; 3], "{v}");
    on_the_command_line(&["serve", "remove", "app"]);
    let (status, v) = json_of("DELETE", &format!("{repos}?repo=web"));
    assert_eq!((status, repo_names(&v)), (200, vec!["docs"]));
    let listed = text_of(&in_home(&home, &["serve", "list"])).1;
    assert_eq!(
        listed,
        format!("docs  {}\n", toplevel(Path::new(&clones[2])))
    );

    let (status, v) = asked(
        "POST",
        &repos,
        serde_json::json!({"path": clones[0], "name": "docs"}),
    );
    let why = v["error"].as_str().unwrap();
    assert_eq!(status, 409, "{v}");
    assert!(
        why.contains("already registered as `docs`") && !why.contains("--name"),
        "{why}"
    );
    let plain = home.to_string_lossy().into_owned();
    let (status, v) = asked("POST", &repos, serde_json::json!({"path": plain}));
    assert_eq!(status, 409);
    assert!(
        v["error"].as_str().unwrap().contains("is not a git clone"),
        "{v}"
    );

    let file = home.join(".gltree").join("repos.toml");
    std::fs::write(&file, "not toml").unwrap();
    let (status, v) = json_of("GET", &repos);
    assert_eq!((status, repo_names(&v)), (200, vec!["docs"]));
    assert!(v["error"].as_str().unwrap().contains("repos.toml"), "{v}");
    let (status, _) = asked("POST", &repos, serde_json::json!({"path": clones[0]}));
    assert_eq!(status, 409);
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "not toml");
}

#[test]
fn repos_added_by_commands_run_at_once_are_all_on_the_list() {
    let home = outside_a_clone("serve-at-once-home");
    let clone = clone_of(
        "serve-at-once-app",
        "https://app.example.invalid/team/app.git",
    );
    let path = clone.to_string_lossy().into_owned();
    let clones: Vec<Scratch> = (0..8)
        .map(|n| {
            clone_of(
                &format!("serve-at-once-{n}"),
                "https://app.example.invalid/team/app.git",
            )
        })
        .collect();
    let running: Vec<_> = clones
        .iter()
        .enumerate()
        .map(|(n, inside)| {
            let inside = inside.to_string_lossy().into_owned();
            let name = format!("r{n}");
            let mut cmd = gltree_cmd(&home, &["serve", "add", &inside, "--name", &name]);
            at_home(&mut cmd, &home)
                .stdout(std::process::Stdio::null())
                .spawn()
                .unwrap()
        })
        .collect();
    for mut child in running {
        assert!(child.wait().unwrap().success());
    }
    let out = in_home(&home, &["serve", "add", &path, "--name", "last"]);
    assert_eq!(out.status.code(), Some(0));
    let listed = text_of(&in_home(&home, &["serve", "list"])).1;
    assert_eq!(listed.lines().count(), 9, "{listed}");
}

#[test]
fn a_clone_joins_the_first_repo_registered_and_is_shown_again_when_the_last_one_goes() {
    let home = outside_a_clone("serve-last-home");
    let (port, _) = stand_in(vec![node(1, "OPEN", "a root", "", &[])]);
    glab_for(&home, &[("app.example.invalid", port)]);
    let here = clone_of(
        "serve-last-here",
        "https://app.example.invalid/team/here.git",
    );
    let web = clone_of("serve-last-web", "https://app.example.invalid/team/web.git");
    let s = serve_the_list(&here, &home, None);
    let repos = format!("{}/api/repos", s.base);
    let v = json_of("GET", &repos).1;
    assert_eq!(
        (&v["showing"], &v["clone"]),
        (
            &serde_json::json!("clone"),
            &serde_json::json!({"name": "here", "path": toplevel(&here)})
        )
    );
    let first = serde_json::json!({"path": web.to_path_buf(), "clone_too": true});
    let (status, v) = asked("POST", &repos, first);
    assert_eq!((status, repo_names(&v)), (200, vec!["here", "web"]));
    for (name, showing) in [("here", "registered"), ("web", "clone")] {
        let (status, v) = json_of("DELETE", &format!("{repos}?repo={name}"));
        assert_eq!((status, &v["showing"]), (200, &serde_json::json!(showing)));
    }
    let v = read_families(&s.base);
    assert_eq!(
        (&v["state"], family_numbers(&v)),
        (&serde_json::json!("ready"), vec![1])
    );
    let itself = serde_json::json!({"path": here.to_path_buf(), "clone_too": true});
    let (status, v) = asked("POST", &repos, itself);
    assert_eq!((status, repo_names(&v)), (200, vec!["here"]));
}

#[test]
fn serve_started_outside_a_clone_says_nothing_is_registered_once_the_last_repo_goes() {
    let home = outside_a_clone("serve-nothing-home");
    let (port, _) = stand_in(vec![node(1, "OPEN", "a root", "", &[])]);
    glab_for(&home, &[("app.example.invalid", port)]);
    let app = clone_of(
        "serve-nothing-app",
        "https://app.example.invalid/team/app.git",
    );
    let path = app.to_string_lossy().into_owned();
    assert_eq!(
        in_home(&home, &["serve", "add", &path]).status.code(),
        Some(0)
    );
    let s = serve_the_list(&home, &home, None);
    assert_eq!(repo_names(&read_repos(&s.base)), ["app"]);
    assert_eq!(
        in_home(&home, &["serve", "remove", "app"]).status.code(),
        Some(0)
    );
    let v = json_of("GET", &format!("{}/api/repos", s.base)).1;
    assert_eq!(
        v,
        serde_json::json!({"version": 9, "showing": "nothing", "clone": null, "read_at": null,
            "error": null, "repos": []})
    );
    assert_eq!(json_of("GET", &format!("{}/api/families", s.base)).0, 404);
}

#[test]
fn the_clone_registered_with_the_first_repo_and_named_like_it_is_said_to_be_the_reason() {
    let home = outside_a_clone("serve-same-name-home");
    let (port, _) = stand_in(vec![node(1, "OPEN", "a root", "", &[])]);
    glab_for(&home, &[("app.example.invalid", port)]);
    let here = clone_of(
        "serve-same-name-here",
        "https://app.example.invalid/team/app.git",
    );
    let other = clone_of(
        "serve-same-name-other",
        "https://app.example.invalid/other/app.git",
    );
    let s = serve_the_list(&here, &home, None);
    let repos = format!("{}/api/repos", s.base);
    let both = serde_json::json!({"path": other.to_path_buf(), "clone_too": true});
    let (status, v) = asked("POST", &repos, both);
    assert_eq!(
        (status, &v["error"]),
        (
            409,
            &serde_json::json!("this clone would be registered as `app` too; give another name")
        )
    );
    assert!(repo_names(&json_of("GET", &repos).1).is_empty());
    let named =
        serde_json::json!({"path": other.to_path_buf(), "name": "other", "clone_too": true});
    let (status, v) = asked("POST", &repos, named);
    assert_eq!((status, repo_names(&v)), (200, vec!["app", "other"]));
}

#[test]
fn the_settings_survive_a_restart_on_another_port() {
    let home = outside_a_clone("serve-settings-home");
    let mut ports = vec![];
    for sent in [
        Some(serde_json::json!({"theme": "dark", "refresh_minutes": 180})),
        Some(serde_json::json!({"auto_refresh": false})),
        None,
    ] {
        let s = serve_in_home(&home, &["--snapshot", &fixture_path()]);
        let url = format!("{}/api/settings", s.base);
        if let Some(sent) = sent {
            assert_eq!(asked("POST", &url, sent).0, 200);
        } else {
            let v = json_of("GET", &url).1;
            assert_eq!(
                (&v["auto_refresh"], &v["refresh_minutes"], &v["theme"]),
                (
                    &serde_json::json!(false),
                    &serde_json::json!(180),
                    &serde_json::json!("dark")
                )
            );
        }
        let page = http("GET", &format!("{}/", s.base)).1;
        assert!(page.contains("data-theme=\"dark\""));
        ports.push(s.base.clone());
    }
    ports.dedup();
    assert!(ports.len() > 1, "{ports:?}");
}

fn serve_in_home(home: &Path, args: &[&str]) -> Served {
    serve_from(
        at_home(&mut gltree_cmd(home, &["serve", "--port", "0"]), home)
            .args(args)
            .stderr(std::process::Stdio::null()),
    )
}

#[test]
fn serve_subcommands_explain_themselves() {
    for (cmd, needles) in [
        (
            "add",
            &[
                "--name",
                "repos.toml",
                "origin",
                "Examples:",
                "Output:",
                "Requirements:",
                "Exit status:",
            ][..],
        ),
        (
            "list",
            &[
                "repos.toml",
                "Examples:",
                "Output:",
                "Requirements:",
                "Exit status:",
            ][..],
        ),
        (
            "remove",
            &[
                "repos.toml",
                "Examples:",
                "Output:",
                "Requirements:",
                "Exit status:",
            ][..],
        ),
    ] {
        let long = help_text(&["serve", cmd, "--help"]);
        for n in needles {
            assert!(long.contains(n), "serve {cmd} --help lacks {n}\n{long}");
        }
        assert!(long.contains(&format!("gltree serve {cmd}")), "{long}");
        assert!(!help_text(&["serve", cmd, "-h"]).contains("Examples:"));
    }
    let serve = help_text(&["serve", "--help"]);
    assert!(!serve.contains("every command first reads"), "{serve}");
    assert!(
        serve.contains("reads each registered clone's instead"),
        "{serve}"
    );
    let top = help_text(&["--help"]);
    assert!(top.contains("registered by `gltree serve add`"), "{top}");
    for help in [
        help_text(&["serve", "--help"]),
        help_text(&["help", "serve"]),
    ] {
        for n in [
            "~/.gltree/repos.toml",
            "serve add",
            "serve list",
            "serve remove",
            "a tab",
            "shows the clone it runs in",
        ] {
            assert!(help.contains(n), "{n}\n{help}");
        }
    }
}
