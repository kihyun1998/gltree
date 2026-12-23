use super::support::*;
use std::path::Path;
use std::process::Output;

#[test]
fn a_refused_config_is_reported_as_the_config_file_and_exits_2() {
    let dir = clone_without_config("config-refused");
    std::fs::write(dir.join(".gltree.toml"), "root_lable = \"X\"\n").unwrap();
    let out = gltree_in(&dir, &["check", "--snapshot", &fixture_path()]);
    let err = stderr_of(&out);
    assert_eq!(out.status.code(), Some(2), "{err}");
    assert!(err.starts_with("gltree: .gltree.toml: "), "{err}");
    assert!(err.contains("root_lable"), "{err}");
    assert!(
        !err.contains("snapshot") && !err.contains("tracker"),
        "{err}"
    );
    assert!(out.stdout.is_empty());
}

#[test]
fn an_unreadable_config_is_reported_as_the_config_file_and_exits_2() {
    let dir = clone_without_config("config-unreadable");
    std::fs::create_dir(dir.join(".gltree.toml")).unwrap();
    let out = gltree_in(&dir, &["check", "--snapshot", &fixture_path()]);
    let err = stderr_of(&out);
    assert_eq!(out.status.code(), Some(2), "{err}");
    assert!(err.starts_with("gltree: .gltree.toml: "), "{err}");
    assert!(
        !err.contains("snapshot") && !err.contains("tracker"),
        "{err}"
    );
    assert!(out.stdout.is_empty());
}

fn live_tree_with_glab_config(
    dir: &Path,
    token: Option<&str>,
    config: impl FnOnce(&Path),
) -> (Output, std::path::PathBuf) {
    let glab = dir.join("glab");
    std::fs::create_dir_all(&glab).unwrap();
    let path = glab.join("config.yml");
    config(&path);
    let mut cmd = gltree_cmd(dir, &["tree", "1"]);
    let out = with_token(&mut cmd, token)
        .env("GLAB_CONFIG_DIR", &glab)
        .output()
        .unwrap();
    (out, path)
}

#[test]
fn a_glab_config_that_is_a_directory_is_reported_as_unreadable_not_as_holding_no_token() {
    let dir = clone_with_origin("glab-config-dir");
    let (out, path) = live_tree_with_glab_config(&dir, None, |p| std::fs::create_dir(p).unwrap());
    let err = stderr_of(&out);
    assert_eq!(out.status.code(), Some(2), "{err}");
    assert!(
        err.starts_with(&format!(
            "gltree: cannot read the glab config {}: ",
            path.display()
        )),
        "{err}"
    );
    assert!(!err.contains("no token"), "{err}");
    assert!(out.stdout.is_empty());
}

#[test]
fn a_glab_config_that_is_not_utf8_is_reported_as_malformed_not_as_holding_no_token() {
    let dir = clone_with_origin("glab-config-not-utf8");
    let (out, _) =
        live_tree_with_glab_config(&dir, None, |p| write_glab_config(p, b"\xffhosts: {}\n"));
    let err = stderr_of(&out);
    assert_eq!(out.status.code(), Some(2), "{err}");
    assert!(
        err.starts_with("gltree: the glab config is malformed: "),
        "{err}"
    );
    assert!(!err.contains("no token"), "{err}");
    assert!(out.stdout.is_empty());
}

#[test]
fn an_unreadable_glab_config_fails_even_with_gitlab_token_set() {
    let dir = clone_with_origin("glab-config-dir-with-token");
    let (out, path) = live_tree_with_glab_config(&dir, Some("a-token"), |p| {
        std::fs::create_dir(p).unwrap();
    });
    let err = stderr_of(&out);
    assert_eq!(out.status.code(), Some(2), "{err}");
    assert!(
        err.starts_with(&format!(
            "gltree: cannot read the glab config {}: ",
            path.display()
        )),
        "{err}"
    );
    assert!(!err.contains("tracker"), "{err}");
    assert!(out.stdout.is_empty());
}

#[test]
fn gitlab_token_is_withheld_from_a_host_the_user_did_not_name_to_glab() {
    let dir = clone_with_origin("token-withheld");
    let (out, _) = live_tree_with_glab_config(&dir, Some("a-token"), |p| {
        write_glab_config(p, "hosts:\n    gitlab.com:\n");
    });
    let err = stderr_of(&out);
    assert_eq!(out.status.code(), Some(2), "{err}");
    assert!(
        err.starts_with(
            "gltree: cannot read the glab login: GITLAB_TOKEN was withheld for gitlab.example.invalid: "
        ),
        "{err}"
    );
    assert!(
        err.contains("GITLAB_HOST=gitlab.example.invalid")
            && err.contains("glab auth login --hostname gitlab.example.invalid"),
        "{err}"
    );
    assert!(!err.contains("a-token"), "{err}");
    assert!(out.stdout.is_empty());
}

#[test]
fn an_origin_on_another_port_is_read_at_that_port_with_that_ports_login() {
    let port = local_server(|_| |_| ok(r#"{"errors":[{"message":"the stand-in answered"}]}"#));
    let host = format!("127.0.0.1:{port}");
    let dir = clone_of("origin-port", &format!("http://{host}/team/app.git"));
    let (out, _) = live_tree_with_glab_config(&dir, None, |p| {
        let entry = format!("    {host}:\n        api_protocol: http\n        token: a-token\n");
        write_glab_config(p, format!("hosts:\n{entry}"));
    });
    let err = stderr_of(&out);
    assert!(err.contains("the stand-in answered"), "{err}");
}

#[test]
fn an_unknown_state_policy_in_the_repo_config_stops_every_command() {
    let dir = clone_without_config("bad-config");
    std::fs::write(dir.join(".gltree.toml"), "state_policy = \"leaf-only\"\n").unwrap();
    let fixture = Path::new(env!("CARGO_MANIFEST_DIR")).join(FIXTURE);
    let out = gltree_in(&dir, &["check", "--snapshot", fixture.to_str().unwrap()]);
    assert_eq!(out.status.code(), Some(2));
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(
        err.contains("leaf-only") && err.contains("roots-only"),
        "{err}"
    );
}
