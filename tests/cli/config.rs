use super::support::*;
use std::path::Path;
use std::process::{Command, Output};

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

fn live_tree(dir: &Path, token: Option<&str>) -> Command {
    let mut cmd = gltree_cmd(dir, &["tree", "1"]);
    with_token(&mut cmd, token).env("GLAB_CONFIG_DIR", dir.join("glab"));
    cmd
}

fn glab_config_in(dir: &Path, config: impl FnOnce(&Path)) -> std::path::PathBuf {
    let glab = dir.join("glab");
    std::fs::create_dir_all(&glab).unwrap();
    let path = glab.join("config.yml");
    config(&path);
    path
}

fn live_tree_with_glab_config(
    dir: &Path,
    token: Option<&str>,
    config: impl FnOnce(&Path),
) -> (Output, std::path::PathBuf) {
    let path = glab_config_in(dir, config);
    (live_tree(dir, token).output().unwrap(), path)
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

#[cfg(unix)]
struct KeyringHost {
    dir: Scratch,
    host: String,
}

#[cfg(unix)]
impl KeyringHost {
    fn new(name: &str) -> KeyringHost {
        let port = local_server(|_| {
            |request| {
                let said = format!("the stand-in was sent {}", request.authorization);
                ok(serde_json::json!({"errors": [{"message": said}]}).to_string())
            }
        });
        let host = format!("127.0.0.1:{port}");
        let dir = clone_of(name, &format!("http://{host}/team/app.git"));
        glab_config_in(&dir, |p| {
            let entry =
                format!("    {host}:\n        api_protocol: http\n        use_keyring: \"true\"\n");
            write_glab_config(p, format!("hosts:\n{entry}"));
        });
        KeyringHost { dir, host }
    }

    fn tree(&self) -> Command {
        live_tree(&self.dir, None)
    }

    fn says(&self, answer: &str) -> std::path::PathBuf {
        stand_in_glab(&self.dir, &format!("cat <<'END'\n{answer}\nEND"))
    }
}

#[cfg(unix)]
const OTHER_TOKENS: [&str; 5] = [
    "GITLAB_ACCESS_TOKEN",
    "OAUTH_TOKEN",
    "JOB_TOKEN",
    "OAUTH2_REFRESH_TOKEN",
    "GLAB_IS_OAUTH2",
];

#[cfg(unix)]
#[test]
fn a_token_glab_keeps_in_the_keyring_is_asked_of_glab_and_sent() {
    let on = KeyringHost::new("glab-asked");
    let bin = on.says(&glab_success(
        &format!("http://{}", on.host),
        "keyring-token",
    ));
    let mut cmd = on.tree();
    cmd.env("GITLAB_TOKEN", "");
    for name in OTHER_TOKENS {
        cmd.env(name, "from-the-environment");
    }
    let err = stderr_of(&with_glab(&mut cmd, &bin).output().unwrap());
    assert!(
        err.contains("the stand-in was sent Bearer keyring-token"),
        "{err}"
    );
    let args = std::fs::read_to_string(bin.join("args")).unwrap();
    assert_eq!(
        args.lines().collect::<Vec<_>>(),
        [
            "auth",
            "credential-helper",
            "--repo",
            &format!("https://{}/team/app", on.host)
        ]
    );
    let env = std::fs::read_to_string(bin.join("env")).unwrap();
    let set = |name: &str| {
        let line = env
            .lines()
            .find_map(|l| l.strip_prefix(name)?.strip_prefix('='));
        line.map(str::to_string)
    };
    for name in OTHER_TOKENS.into_iter().chain(["GITLAB_TOKEN"]) {
        assert_eq!(set(name), None, "{name}");
    }
    for name in [
        "GLAB_CHECK_UPDATE",
        "GLAB_SHOW_WHATS_NEW",
        "GLAB_SEND_TELEMETRY",
    ] {
        assert_eq!(set(name).as_deref(), Some("false"), "{name}");
    }
}

#[cfg(unix)]
fn assert_no_token(out: &Output, on: &KeyringHost, why: &str) {
    let err = stderr_of(out);
    assert_eq!(out.status.code(), Some(2), "{err}");
    assert_eq!(
        err,
        format!(
            "gltree: cannot read the glab login: no token for {}: glab's config file holds none, and {why}; set GITLAB_TOKEN\n",
            on.host
        )
    );
    assert!(out.stdout.is_empty());
}

#[cfg(unix)]
#[test]
fn a_machine_without_glab_is_told_so() {
    let on = KeyringHost::new("glab-missing");
    let bin = on.dir.join("only-git");
    std::fs::create_dir_all(&bin).unwrap();
    let git = std::env::split_paths(&std::env::var_os("PATH").unwrap())
        .map(|d| d.join("git"))
        .find(|p| p.is_file())
        .unwrap();
    std::os::unix::fs::symlink(git, bin.join("git")).unwrap();
    let out = on.tree().env("PATH", &bin).output().unwrap();
    assert_no_token(
        &out,
        &on,
        "glab did not start: No such file or directory (os error 2)",
    );
}

#[cfg(unix)]
#[test]
fn a_glab_that_fails_with_no_answer_is_reported_with_what_it_wrote() {
    let on = KeyringHost::new("glab-fails");
    for (script, why) in [
        (
            "printf '\\n  its config is broken  \\n\\n  see the file\\n' >&2; exit 3",
            "glab gave no answer (exit status: 3): its config is broken see the file",
        ),
        ("exit 3", "glab gave no answer (exit status: 3)"),
    ] {
        let bin = stand_in_glab(&on.dir, script);
        let out = with_glab(&mut on.tree(), &bin).output().unwrap();
        assert_no_token(&out, &on, why);
    }
}

#[cfg(unix)]
#[test]
fn a_glab_that_hangs_is_given_up_after_30_seconds() {
    let start = std::time::Instant::now();
    let hanging = [
        ("glab-hangs", "sleep 50"),
        ("glab-leaves-its-output-open", "sleep 50 &"),
    ]
    .map(|(name, script)| {
        let on = KeyringHost::new(name);
        let bin = stand_in_glab(&on.dir, script);
        let child = with_glab(&mut on.tree(), &bin)
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            .spawn()
            .unwrap();
        (on, child)
    });
    for (on, child) in hanging {
        let out = child.wait_with_output().unwrap();
        let took = start.elapsed().as_secs();
        assert_no_token(&out, &on, "glab gave no answer within 30 seconds");
        assert!((30..45).contains(&took), "{took} s");
    }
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
