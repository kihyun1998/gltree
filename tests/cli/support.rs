use std::path::{Path, PathBuf};
use std::process::{Command, Output};

#[path = "../../src/adapters/scratch.rs"]
mod scratch;
pub(crate) use scratch::Scratch;

pub(crate) fn no_home() -> PathBuf {
    std::env::temp_dir().join(format!("gltree-{}-no-home", std::process::id()))
}

pub(crate) fn write_glab_config(path: &Path, bytes: impl AsRef<[u8]>) {
    std::fs::write(path, bytes).unwrap();
    #[cfg(unix)]
    std::fs::set_permissions(path, std::os::unix::fs::PermissionsExt::from_mode(0o600)).unwrap();
}

pub(crate) const GLTREE: &str = env!("CARGO_BIN_EXE_gltree");

pub(crate) fn command_of(binary: impl AsRef<std::ffi::OsStr>) -> Command {
    let mut cmd = Command::new(binary);
    for name in ["GITLAB_HOST", "GITLAB_URI", "GL_HOST"] {
        cmd.env_remove(name);
    }
    cmd
}

pub(crate) fn gltree(args: &[&str]) -> Output {
    let home = no_home();
    command_of(GLTREE)
        .args(args)
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .env("HOME", &home)
        .env("USERPROFILE", &home)
        .output()
        .unwrap()
}

pub(crate) fn gltree_cmd(dir: &Path, args: &[&str]) -> Command {
    let mut cmd = command_of(GLTREE);
    cmd.args(args)
        .current_dir(dir)
        .env("GIT_CEILING_DIRECTORIES", dir.parent().unwrap());
    at_home(&mut cmd, &dir.join(".home"));
    cmd
}

pub(crate) fn at_home<'a>(cmd: &'a mut Command, home: &Path) -> &'a mut Command {
    cmd.env("HOME", home).env("USERPROFILE", home)
}

pub(crate) fn with_token<'a>(cmd: &'a mut Command, token: Option<&str>) -> &'a mut Command {
    match token {
        Some(token) => cmd.env("GITLAB_TOKEN", token),
        None => cmd.env_remove("GITLAB_TOKEN"),
    }
}

pub(crate) fn live_tree(dir: &Path, token: Option<&str>) -> Command {
    let mut cmd = gltree_cmd(dir, &["tree", "1"]);
    with_token(&mut cmd, token).env("GLAB_CONFIG_DIR", dir.join("glab"));
    cmd
}

pub(crate) fn glab_config_in(dir: &Path, config: impl FnOnce(&Path)) -> PathBuf {
    let glab = dir.join("glab");
    std::fs::create_dir_all(&glab).unwrap();
    let path = glab.join("config.yml");
    config(&path);
    path
}

#[cfg(unix)]
pub(crate) fn glab_success(address: &str, token: &str) -> String {
    format!(
        r#"{{"type":"success","instance_url":"{address}","token":{{"type":"pat","token":"{token}"}}}}"#
    )
}

#[cfg(unix)]
pub(crate) fn stand_in_glab(dir: &Path, script: &str) -> PathBuf {
    let bin = dir.join("glab-bin");
    std::fs::create_dir_all(&bin).unwrap();
    let glab = bin.join("glab");
    let keep = r#"here=$(dirname "$0"); printf '%s\n' "$@" > "$here/args"; env > "$here/env""#;
    std::fs::write(&glab, format!("#!/bin/sh\n{keep}\n{script}\n")).unwrap();
    std::fs::set_permissions(&glab, std::os::unix::fs::PermissionsExt::from_mode(0o700)).unwrap();
    bin
}

#[cfg(unix)]
pub(crate) fn with_glab<'a>(cmd: &'a mut Command, bin: &Path) -> &'a mut Command {
    let path = std::env::var_os("PATH").unwrap();
    let dirs = std::iter::once(bin.to_path_buf()).chain(std::env::split_paths(&path));
    cmd.env("PATH", std::env::join_paths(dirs).unwrap())
}

pub(crate) fn gltree_in(dir: &Path, args: &[&str]) -> Output {
    gltree_cmd(dir, args).output().unwrap()
}

pub(crate) fn outside_a_clone(name: &str) -> Scratch {
    scratch::scratch("cli", name)
}

pub(crate) fn stderr_of(out: &Output) -> String {
    String::from_utf8_lossy(&out.stderr).into_owned()
}

pub(crate) fn stdout_of_success(out: Output) -> String {
    assert!(out.status.success(), "{}", stderr_of(&out));
    String::from_utf8(out.stdout).unwrap()
}

pub(crate) fn assert_refused_without_config(out: &Output) {
    let err = stderr_of(out);
    assert_eq!(out.status.code(), Some(2), "{err}");
    assert!(
        err.contains(".gltree.toml") && !err.contains("origin"),
        "{err}"
    );
}

fn serve_that_stops(dir: &Path, snapshot: &str) -> Output {
    let mut child = gltree_cmd(dir, &["serve", "--snapshot", snapshot, "--port", "0"])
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

pub(crate) fn stderr_of_refused_serve(dir: &Path, snapshot: &str) -> String {
    let out = serve_that_stops(dir, snapshot);
    let err = stderr_of(&out);
    assert_eq!(out.status.code(), Some(2), "{}: {err}", dir.display());
    assert!(out.stdout.is_empty(), "{}: {err}", dir.display());
    err
}

pub(crate) fn text_of(out: &Output) -> (Option<i32>, String, String) {
    (
        out.status.code(),
        String::from_utf8_lossy(&out.stdout).into_owned(),
        String::from_utf8_lossy(&out.stderr).into_owned(),
    )
}

pub(crate) fn help_text(args: &[&str]) -> String {
    let out = gltree(args);
    assert_eq!(out.status.code(), Some(0), "{args:?}");
    String::from_utf8(out.stdout).unwrap()
}

pub(crate) fn tree_text(args: &[&str]) -> String {
    stdout_of_success(gltree(args))
}

pub(crate) const FIXTURE: &str = "tests/fixtures/tracker.json";

pub(crate) fn fixture_path() -> String {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join(FIXTURE)
        .to_string_lossy()
        .into_owned()
}

pub(crate) const COMMENTED: &str = r#"[
  {"iid": 7, "title": "A drawer", "state": "open", "desc": "body line", "labels": ["SPEC", "bug"],
   "comments": [
     {"author": "mina", "created_at": "2026-01-02T03:04:05Z", "body": "first", "internal": false},
     {"author": null, "created_at": "2026-01-03T03:04:05Z", "body": "second\nline", "internal": true}
   ]},
  {"iid": 8, "title": "Quiet", "state": "closed", "desc": "", "comments": []},
  {"iid": 9, "title": "Old", "state": "open", "desc": "kept"}
]"#;

pub(crate) fn clone_without_config(name: &str) -> Scratch {
    let dir = outside_a_clone(name);
    assert!(
        Command::new("git")
            .args(["init", "-q"])
            .current_dir(&dir)
            .status()
            .unwrap()
            .success()
    );
    dir
}

pub(crate) fn clone_declaring_extra_marker(name: &str) -> Scratch {
    let dir = clone_without_config(name);
    std::fs::write(dir.join(".gltree.toml"), "extra_keys = [\"marker\"]\n").unwrap();
    dir
}

pub(crate) fn clone_with_config(name: &str, config: &str) -> Scratch {
    let dir = clone_declaring_extra_marker(name);
    std::fs::write(dir.join(".gltree.toml"), config).unwrap();
    dir
}

pub(crate) const AXIS: &str =
    "[[badges]]\nprefix = \"target::\"\nname = \"Target\"\nversion = true\n";

pub(crate) fn clone_with_origin(name: &str) -> Scratch {
    clone_of(name, "https://gitlab.example.invalid/team/app.git")
}

pub(crate) fn clone_of(name: &str, origin: &str) -> Scratch {
    let dir = clone_without_config(name);
    assert!(
        Command::new("git")
            .args(["remote", "add", "origin", origin])
            .current_dir(&dir)
            .status()
            .unwrap()
            .success()
    );
    dir
}

pub(crate) fn golden(name: &str) -> String {
    std::fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/golden")
            .join(name),
    )
    .unwrap()
}

pub(crate) fn http(method: &str, url: &str) -> (u16, String) {
    http_sending(method, url, "")
}

pub(crate) fn http_sending(method: &str, url: &str, body: &str) -> (u16, String) {
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .http_status_as_error(false)
        .build()
        .into();
    let mut res = match method {
        "POST" => agent.post(url).send(body),
        "DELETE" => agent.delete(url).call(),
        _ => agent.get(url).call(),
    }
    .unwrap();
    let status = res.status().as_u16();
    (status, res.body_mut().read_to_string().unwrap())
}

pub(crate) struct Request {
    pub(crate) path: String,
    #[cfg_attr(not(unix), allow(dead_code))]
    pub(crate) authorization: String,
    pub(crate) body: String,
}

pub(crate) fn local_server<F>(answering: impl FnOnce(u16) -> F) -> u16
where
    F: Fn(Request) -> Answer + Send + 'static,
{
    use std::io::{BufRead, Read, Write};
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let answer = answering(port);
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { continue };
            let mut reader = std::io::BufReader::new(stream.try_clone().unwrap());
            let mut first = String::new();
            let _ = reader.read_line(&mut first);
            let mut length = 0usize;
            let mut authorization = String::new();
            loop {
                let mut line = String::new();
                if reader.read_line(&mut line).unwrap_or(0) == 0 || line == "\r\n" {
                    break;
                }
                let Some((k, v)) = line.split_once(':') else {
                    continue;
                };
                if k.eq_ignore_ascii_case("content-length") {
                    length = v.trim().parse().unwrap_or(0);
                } else if k.eq_ignore_ascii_case("authorization") {
                    authorization = v.trim().into();
                }
            }
            let mut sink = vec![0; length];
            let _ = reader.read_exact(&mut sink);
            let reply = answer(Request {
                path: first.split(' ').nth(1).unwrap_or("").to_string(),
                authorization,
                body: String::from_utf8_lossy(&sink).into_owned(),
            });
            let mut head = format!(
                "HTTP/1.1 {} X\r\nContent-Length: {}\r\nConnection: close\r\n",
                reply.status,
                reply.body.len()
            );
            for (k, v) in &reply.headers {
                head.push_str(&format!("{k}: {v}\r\n"));
            }
            head.push_str("\r\n");
            let _ = stream.write_all(head.as_bytes());
            let _ = stream.write_all(&reply.body);
        }
    });
    port
}

#[derive(Clone)]
pub(crate) struct Answer {
    pub(crate) status: u16,
    pub(crate) headers: Vec<(String, String)>,
    pub(crate) body: Vec<u8>,
}

pub(crate) fn ok(body: impl Into<Vec<u8>>) -> Answer {
    Answer {
        status: 200,
        headers: vec![],
        body: body.into(),
    }
}
