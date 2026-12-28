use super::support::*;
use std::process::{Command, Output};

struct KeyringHost {
    dir: Scratch,
    host: String,
}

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

const OTHER_TOKENS: [&str; 5] = [
    "GITLAB_ACCESS_TOKEN",
    "OAUTH_TOKEN",
    "JOB_TOKEN",
    "OAUTH2_REFRESH_TOKEN",
    "GLAB_IS_OAUTH2",
];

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
