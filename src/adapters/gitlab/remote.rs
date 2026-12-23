//! The GitLab host and project path a clone's `origin` remote points at.

use crate::tracker::Error;
use std::path::Path;
use std::process::Command;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Remote {
    /// `host`, or `host:port` where an https or http URL names a port. An ssh port is dropped: it is
    /// not the one the API answers on.
    pub host: String,
    /// The project's full path, `group/sub/project`.
    pub path: String,
}

impl Remote {
    /// Reads `https://[user@]host[:port]/…`, the same with `http://` or `ssh://`, and `user@host:…`,
    /// with or without `.git`.
    pub fn parse(url: &str) -> Option<Remote> {
        let s = url.trim();
        let schemes = ["https://", "http://", "ssh://"];
        let (host, path) = if let Some(rest) = schemes.iter().find_map(|p| s.strip_prefix(p)) {
            let (authority, path) = rest.split_once('/')?;
            let mut host = authority.rsplit('@').next()?;
            if s.starts_with("ssh://") {
                host = host.split(':').next()?;
            }
            (host, path)
        } else {
            let (user_host, path) = s.split_once(':')?;
            if user_host.contains('/') {
                return None;
            }
            (user_host.rsplit('@').next()?, path)
        };
        let path = path.trim_end_matches('/');
        let path = path.strip_suffix(".git").unwrap_or(path).trim_matches('/');
        if host.is_empty() || host.starts_with(':') || !path.contains('/') {
            return None;
        }
        Some(Remote {
            host: host.into(),
            path: path.into(),
        })
    }

    pub fn of_clone(dir: &Path) -> Result<Remote, Error> {
        const ORIGIN: &str = "git's `origin` remote";
        let out = Command::new("git")
            .args(["remote", "get-url", "origin"])
            .current_dir(dir)
            .output()
            .map_err(|e| Error::unreadable(ORIGIN, format!("git did not start: {e}")))?;
        if !out.status.success() {
            return Err(Error::unreadable(
                ORIGIN,
                "there is none here; run gltree inside a clone of the tracker's project",
            ));
        }
        let url = String::from_utf8_lossy(&out.stdout).trim().to_string();
        Remote::parse(&url).ok_or_else(|| {
            Error::malformed(ORIGIN, format!("`{url}` names no host and project path"))
        })
    }
}

#[cfg(test)]
mod tests {
    use super::Remote;
    use crate::adapters::scratch;

    #[test]
    fn an_origin_that_names_no_project_is_malformed() {
        let dir = scratch("remote", "bad-origin");
        let git = |args: &[&str]| {
            let ok = std::process::Command::new("git")
                .args(args)
                .current_dir(&dir)
                .status()
                .unwrap()
                .success();
            assert!(ok, "git {args:?}");
        };
        git(&["init", "-q"]);
        git(&["remote", "add", "origin", "notaurl"]);
        let m = Remote::of_clone(&dir).unwrap_err().to_string();
        assert_eq!(
            m,
            "git's `origin` remote is malformed: `notaurl` names no host and project path"
        );
    }

    fn r(host: &str, path: &str) -> Option<Remote> {
        Some(Remote {
            host: host.into(),
            path: path.into(),
        })
    }

    #[test]
    fn https_with_and_without_dot_git() {
        assert_eq!(
            Remote::parse("https://gitlab.example.com/team/app.git"),
            r("gitlab.example.com", "team/app")
        );
        assert_eq!(
            Remote::parse("https://gitlab.example.com/team/app"),
            r("gitlab.example.com", "team/app")
        );
        assert_eq!(
            Remote::parse("https://gitlab.example.com/team/app/"),
            r("gitlab.example.com", "team/app")
        );
    }

    #[test]
    fn https_and_http_keep_the_port_and_drop_the_user() {
        assert_eq!(
            Remote::parse("https://me@gitlab.example.com:8443/team/sub/app.git"),
            r("gitlab.example.com:8443", "team/sub/app")
        );
        assert_eq!(
            Remote::parse("http://me:secret@gitlab.example.com:8080/team/app"),
            r("gitlab.example.com:8080", "team/app")
        );
    }

    #[test]
    fn scp_like_ssh() {
        assert_eq!(
            Remote::parse("git@gitlab.example.com:team/app.git"),
            r("gitlab.example.com", "team/app")
        );
    }

    #[test]
    fn an_ssh_url_drops_its_port() {
        assert_eq!(
            Remote::parse("ssh://git@gitlab.example.com:2222/team/app.git"),
            r("gitlab.example.com", "team/app")
        );
    }

    #[test]
    fn not_a_remote() {
        assert_eq!(Remote::parse("team/app"), None);
        assert_eq!(Remote::parse("https://gitlab.example.com/"), None);
        assert_eq!(Remote::parse("https://:8443/team/app.git"), None);
        assert_eq!(Remote::parse(""), None);
    }
}
