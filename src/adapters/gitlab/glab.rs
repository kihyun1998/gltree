//! Asking glab for the token it keeps outside its config file.

use super::login::TOKEN_ENV;
use serde::Deserialize;
use std::io::Read;
use std::path::Path;
use std::process::{Child, Command, ExitStatus, Stdio};
use std::sync::mpsc::{Receiver, channel};
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

const LIMIT: Duration = Duration::from_secs(30);
const POLL: Duration = Duration::from_millis(10);

const CONFIG_DIR: &str = "GLAB_CONFIG_DIR";
const REMOVED: [&str; 6] = [
    TOKEN_ENV,
    "GITLAB_ACCESS_TOKEN",
    "OAUTH_TOKEN",
    "JOB_TOKEN",
    "OAUTH2_REFRESH_TOKEN",
    "GLAB_IS_OAUTH2",
];
const TURNED_OFF: [&str; 3] = [
    "GLAB_CHECK_UPDATE",
    "GLAB_SHOW_WHATS_NEW",
    "GLAB_SEND_TELEMETRY",
];

/// What `glab auth credential-helper` answers for the project at `repo`, run in `clone`, the
/// project's clone, or why it gave no answer.
/// One glab runs at a time in this process, and one that has not answered in 30 seconds is stopped.
pub fn credential(clone: &Path, repo: &str) -> Result<Vec<u8>, String> {
    static RUNNING: Mutex<()> = Mutex::new(());
    let _one = RUNNING.lock().unwrap_or_else(PoisonError::into_inner);
    let mut glab = Command::new("glab");
    glab.args(["auth", "credential-helper", "--repo", repo])
        .current_dir(clone);
    for name in REMOVED {
        glab.env_remove(name);
    }
    for name in TURNED_OFF {
        glab.env(name, "false");
    }
    if let Some(dir) = std::env::var_os(CONFIG_DIR)
        && let Ok(dir) = std::path::absolute(dir)
    {
        glab.env(CONFIG_DIR, dir);
    }
    answer_within(LIMIT, glab)
}

fn answer_within(limit: Duration, mut glab: Command) -> Result<Vec<u8>, String> {
    let mut child = glab
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("glab did not start: {e}"))?;
    let ended = answer_of(&mut child, Instant::now() + limit);
    if ended.is_none() {
        let _ = child.kill();
        let _ = child.wait();
    }
    let (status, said, wrote) =
        ended.ok_or_else(|| format!("glab gave no answer within {} seconds", limit.as_secs()))?;
    if said.is_empty() {
        let wrote = String::from_utf8_lossy(&wrote);
        let wrote: Vec<_> = wrote.split_whitespace().collect();
        let why = if wrote.is_empty() {
            String::new()
        } else {
            format!(": {}", wrote.join(" "))
        };
        return Err(format!("glab gave no answer ({status}){why}"));
    }
    Ok(said)
}

fn answer_of(child: &mut Child, deadline: Instant) -> Option<(ExitStatus, Vec<u8>, Vec<u8>)> {
    let said = read_aside(child.stdout.take()?);
    let wrote = read_aside(child.stderr.take()?);
    let left = || deadline.saturating_duration_since(Instant::now());
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) if !left().is_zero() => std::thread::sleep(POLL),
            _ => return None,
        }
    };
    let said = said.recv_timeout(left()).ok()?;
    let wrote = wrote.recv_timeout(left()).ok()?;
    Some((status, said, wrote))
}

fn read_aside(mut pipe: impl Read + Send + 'static) -> Receiver<Vec<u8>> {
    let (tx, rx) = channel();
    std::thread::spawn(move || {
        let mut bytes = Vec::new();
        let _ = pipe.read_to_end(&mut bytes);
        let _ = tx.send(bytes);
    });
    rx
}

#[derive(Deserialize)]
#[serde(tag = "type", rename_all = "lowercase")]
enum GlabAnswer {
    Success {
        instance_url: String,
        token: GlabToken,
    },
    Error {
        message: String,
    },
}

#[derive(Deserialize)]
struct GlabToken {
    #[serde(rename = "type")]
    kind: String,
    token: String,
}

pub(super) fn token_in(answer: &[u8], api_base: &str) -> Result<String, String> {
    let first = serde_json::Deserializer::from_slice(answer)
        .into_iter::<GlabAnswer>()
        .next();
    let Some(Ok(answer)) = first else {
        return Err("`glab auth credential-helper` gave no answer gltree can read; it needs glab 1.85.0 or later".into());
    };
    let address = |spelled: &str| spelled.trim_end_matches('/').to_ascii_lowercase();
    match answer {
        GlabAnswer::Error { message } => Err(format!("glab says: {message}")),
        GlabAnswer::Success { instance_url, .. } if address(&instance_url) != address(api_base) => {
            Err(format!(
                "glab's token is for {instance_url}, and gltree would send it to {api_base}"
            ))
        }
        GlabAnswer::Success { token, .. } if token.kind == "job-token" => {
            Err("glab holds only a CI job token, which gltree does not use".into())
        }
        GlabAnswer::Success { token, .. } if token.token.is_empty() => {
            Err("glab answered with an empty token".into())
        }
        GlabAnswer::Success { token, .. } => Ok(token.token),
    }
}

#[cfg(test)]
mod tests {
    use super::super::fixtures::glab_success;
    use super::*;

    #[test]
    fn an_answer_is_read_for_the_address_gltree_calls_whatever_its_case_or_last_slash() {
        for (api_base, address) in [
            (
                "https://GitLab.example.com:8443",
                "https://gitlab.example.com:8443",
            ),
            (
                "http://API.example.com/gitlab/",
                "http://api.example.com/gitlab",
            ),
        ] {
            for kind in ["pat", "oauth2"] {
                let answer = glab_success(address, kind, "keyring-token");
                for answer in [
                    answer.clone(),
                    format!("{answer}\n\u{2022} a notice after it\n"),
                ] {
                    assert_eq!(
                        token_in(answer.as_bytes(), api_base).as_deref(),
                        Ok("keyring-token"),
                        "{answer}"
                    );
                }
            }
        }
    }

    #[test]
    fn an_answer_without_a_token_gltree_may_send_is_an_error_with_the_reason_and_never_the_token() {
        let here = "https://gitlab.example.com";
        for (answer, why) in [
            (
                r#"{"type":"error","message":"glab is not authenticated. Use glab auth login to authenticate"}"#.to_string(),
                "glab says: glab is not authenticated. Use glab auth login to authenticate",
            ),
            (
                r#"{"type":"error","code":"keyring_unavailable","host":"gitlab.example.com","message":"the keyring is locked"}"#.into(),
                "glab says: the keyring is locked",
            ),
            (
                glab_success("https://other.example.com", "pat", "secret"),
                "glab's token is for https://other.example.com, and gltree would send it to https://gitlab.example.com",
            ),
            (
                glab_success("http://gitlab.example.com", "pat", "secret"),
                "glab's token is for http://gitlab.example.com, and gltree would send it to https://gitlab.example.com",
            ),
            (
                glab_success(here, "job-token", "secret"),
                "glab holds only a CI job token, which gltree does not use",
            ),
            (glab_success(here, "pat", ""), "glab answered with an empty token"),
            (String::new(), NOT_AN_ANSWER),
            ("\n  Manages authentication for glab\n".into(), NOT_AN_ANSWER),
            (r#"{"type":"success","token":"secret"}"#.into(), NOT_AN_ANSWER),
            (r#"{"type":"secret"}"#.into(), NOT_AN_ANSWER),
        ] {
            let e = token_in(answer.as_bytes(), here).unwrap_err();
            assert_eq!(e, why);
            assert!(!e.contains("secret"), "{e}");
        }
    }

    const NOT_AN_ANSWER: &str = "`glab auth credential-helper` gave no answer gltree can read; it needs glab 1.85.0 or later";

    #[cfg(unix)]
    #[test]
    fn a_glab_that_hangs_or_leaves_its_output_open_is_given_up_at_the_limit() {
        let dir = crate::adapters::scratch("glab", "given-up");
        let limit = Duration::from_secs(1);
        for (script, outlives_it) in [
            ("echo $$ > pid; exec sleep 50", false),
            ("sleep 50 & echo $! > pid", true),
        ] {
            let mut glab = Command::new("sh");
            glab.args(["-c", script]).current_dir(&dir);
            let start = Instant::now();
            let given = answer_within(limit, glab);
            let took = start.elapsed();
            let pid = std::fs::read_to_string(dir.join("pid")).unwrap();
            let kill = Command::new("kill").arg(pid.trim()).output().unwrap();
            assert_eq!(given, Err("glab gave no answer within 1 seconds".into()));
            assert!((limit..limit * 10).contains(&took), "{script}: {took:?}");
            assert_eq!(kill.status.success(), outlives_it, "{script}");
        }
    }
}
