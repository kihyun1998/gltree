//! Asking glab for the token it keeps outside its config file.

use super::login::TOKEN_ENV;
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
        .current_dir(clone)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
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
    let mut child = glab
        .spawn()
        .map_err(|e| format!("glab did not start: {e}"))?;
    let ended = answer_of(&mut child, Instant::now() + LIMIT);
    if ended.is_none() {
        let _ = child.kill();
        let _ = child.wait();
    }
    let (status, said, wrote) =
        ended.ok_or_else(|| format!("glab gave no answer within {} seconds", LIMIT.as_secs()))?;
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
