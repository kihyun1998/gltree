//! The API address, token and CA certificate for a host, from the user's glab login.

use super::remote::Remote;
use crate::tracker::Error;
use serde::Deserialize;
use std::borrow::Cow;
use std::collections::BTreeMap;
use std::fs::Metadata;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Login {
    /// `https://host[:port]`, without a trailing slash.
    pub api_base: String,
    pub token: String,
    pub ca_cert: Option<PathBuf>,
}

/// Overrides glab's token for a host the user named to glab: the default host, or a host the glab
/// config lists, the port included. From any other host it is withheld, and the login fails.
pub const TOKEN_ENV: &str = "GITLAB_TOKEN";
const HOST_ENV: &str = "GITLAB_HOST";
const DEFAULT_HOST: &str = "gitlab.com";
/// Overrides glab's `ca_cert` for every host.
pub const CA_ENV: &str = "GLTREE_CA_CERT";

#[derive(Deserialize, Default)]
struct GlabConfig {
    host: Option<String>,
    #[serde(default)]
    hosts: BTreeMap<String, GlabHost>,
}

#[derive(Deserialize, Default)]
struct GlabHost {
    token: Option<String>,
    ca_cert: Option<String>,
    api_host: Option<String>,
    api_protocol: Option<String>,
}

/// Where glab keeps its config, and which of those places are system-wide.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct GlabConfigPaths {
    /// The files glab looks for first, in its order: the user's own.
    pub own_files: Vec<PathBuf>,
    /// The files glab looks for next, in its order: the system-wide ones not among `own_files`.
    pub shared_files: Vec<PathBuf>,
    /// `~/.config/glab-cli`: the user's own directory, also where `shared_dirs` lists it.
    pub legacy_dir: Option<PathBuf>,
    /// The `glab-cli` directory of each system-wide config directory.
    pub shared_dirs: Vec<PathBuf>,
}

/// Where glab keeps its config, in the order glab searches: `GLAB_CONFIG_DIR` alone when set,
/// else `~/.config/glab-cli`, then `XDG_CONFIG_HOME` or the platform's config directory, then
/// each of `XDG_CONFIG_DIRS` or the platform's system-wide directories.
pub fn glab_config_paths(
    env: &dyn Fn(&str) -> Option<String>,
    home: Option<PathBuf>,
) -> GlabConfigPaths {
    let set = |k: &str| non_empty(env(k));
    let home = home.as_deref();
    let place = |p: PathBuf| Some(from_home(p, home)).filter(|p| p.is_absolute());
    let glab = |base: PathBuf| base.join("glab-cli");
    let legacy_dir = home.map(|h| glab(h.join(".config")));
    let platform = PlatformDirs::of(&set, home);
    let user = set("XDG_CONFIG_HOME")
        .and_then(|p| place(p.into()))
        .or(platform.user);
    let mut shared: Vec<PathBuf> =
        std::env::split_paths(&set("XDG_CONFIG_DIRS").unwrap_or_default())
            .filter_map(place)
            .collect();
    if shared.is_empty() {
        shared = platform.shared;
    }
    let shared_dirs: Vec<PathBuf> = shared.into_iter().map(glab).collect();
    let (own, system_wide) = match set("GLAB_CONFIG_DIR") {
        Some(dir) => (vec![PathBuf::from(dir)], vec![]),
        None => (
            legacy_dir.iter().cloned().chain(user.map(glab)).collect(),
            shared_dirs.clone(),
        ),
    };
    let new_files = |dirs: Vec<PathBuf>, known: &[PathBuf]| {
        let mut files: Vec<PathBuf> = Vec::new();
        for file in dirs.into_iter().map(|d| d.join("config.yml")) {
            if !known.contains(&file) && !files.contains(&file) {
                files.push(file);
            }
        }
        files
    };
    let own_files = new_files(own, &[]);
    let shared_files = new_files(system_wide, &own_files);
    GlabConfigPaths {
        own_files,
        shared_files,
        legacy_dir,
        shared_dirs,
    }
}

struct PlatformDirs {
    user: Option<PathBuf>,
    shared: Vec<PathBuf>,
}

impl PlatformDirs {
    fn of(set: &dyn Fn(&str) -> Option<String>, home: Option<&Path>) -> Self {
        let in_home = |p: &str| home.map(|h| h.join(p));
        if cfg!(windows) {
            let folder = |k: &str| set(k).map(PathBuf::from);
            Self {
                user: folder("LOCALAPPDATA"),
                shared: ["ProgramData", "APPDATA"]
                    .into_iter()
                    .filter_map(folder)
                    .collect(),
            }
        } else if cfg!(target_os = "macos") {
            Self {
                user: in_home("Library/Application Support"),
                shared: [
                    in_home("Library/Preferences"),
                    Some("/Library/Application Support".into()),
                    Some("/Library/Preferences".into()),
                    in_home(".config"),
                ]
                .into_iter()
                .flatten()
                .collect(),
            }
        } else {
            Self {
                user: in_home(".config"),
                shared: vec!["/etc/xdg".into()],
            }
        }
    }
}

fn from_home(path: PathBuf, home: Option<&Path>) -> PathBuf {
    let marks: &[&str] = if cfg!(windows) {
        &["%USERPROFILE%"]
    } else {
        &["~", "$HOME"]
    };
    let rest = path
        .to_str()
        .and_then(|p| marks.iter().find_map(|m| p.strip_prefix(m)));
    match (home, rest) {
        (Some(home), Some(rest)) => home.join(rest.trim_start_matches(std::path::is_separator)),
        _ => path,
    }
}

/// The bytes of the first glab config that exists among `paths` (`None` when none does). A path
/// that is not there moves on to the next, and so does a system-wide one that cannot be reached;
/// any other that cannot be read, or whose permissions glab refuses, fails, naming it.
pub fn read_glab_config(paths: &GlabConfigPaths) -> Result<Option<Vec<u8>>, Error> {
    let own = paths.own_files.iter().map(|p| (p, false));
    let shared = paths.shared_files.iter().map(|p| (p, true));
    for (p, system_wide) in own.chain(shared) {
        let read = match std::fs::metadata(p) {
            Err(_) if system_wide => continue,
            meta => meta
                .and_then(|m| paths.check(p, &m))
                .and_then(|()| std::fs::read(p)),
        };
        match read {
            Ok(bytes) => return Ok(Some(bytes)),
            Err(e) if e.kind() == ErrorKind::NotFound => continue,
            Err(e) => {
                return Err(Error::unreadable(
                    format!("the glab config {}", p.display()),
                    e.to_string(),
                ));
            }
        }
    }
    Ok(None)
}

impl GlabConfigPaths {
    fn check(&self, file: &Path, meta: &Metadata) -> std::io::Result<()> {
        let Some(mode) = permission_bits(meta).filter(|_| !meta.is_dir()) else {
            return Ok(());
        };
        let (allowed, rule) = if file.parent().is_some_and(|d| self.is_shared(d)) {
            (
                mode & 0o022 == 0,
                "a system-wide config not to be writable by group or others (chmod go-w)",
            )
        } else {
            (mode == 0o600, "600 (chmod 600)")
        };
        if allowed {
            return Ok(());
        }
        Err(std::io::Error::other(format!(
            "its permissions are {mode:03o}, and glab requires {rule}"
        )))
    }

    fn is_shared(&self, dir: &Path) -> bool {
        let real = |d: &Path| d.canonicalize().unwrap_or_else(|_| d.to_path_buf());
        let dir = real(dir);
        let is_dir = |d: &PathBuf| real(d) == dir;
        !self.legacy_dir.as_ref().is_some_and(is_dir) && self.shared_dirs.iter().any(is_dir)
    }
}

#[cfg(unix)]
fn permission_bits(meta: &Metadata) -> Option<u32> {
    use std::os::unix::fs::PermissionsExt;
    Some(meta.permissions().mode() & 0o777)
}

#[cfg(not(unix))]
fn permission_bits(_: &Metadata) -> Option<u32> {
    None
}

fn utf8(yaml: &[u8]) -> Result<Cow<'_, [u8]>, String> {
    let (units, unit): (_, fn([u8; 2]) -> u16) = match yaml {
        [0xff, 0xfe, rest @ ..] => (rest, u16::from_le_bytes),
        [0xfe, 0xff, rest @ ..] => (rest, u16::from_be_bytes),
        [0xef, 0xbb, 0xbf, rest @ ..] => return Ok(rest.into()),
        _ => return Ok(yaml.into()),
    };
    let (units, []) = units.as_chunks::<2>() else {
        return Err("it ends inside a UTF-16 character".into());
    };
    char::decode_utf16(units.iter().map(|&u| unit(u)))
        .collect::<Result<String, _>>()
        .map(|text| text.into_bytes().into())
        .map_err(|e| e.to_string())
}

impl GlabConfig {
    fn default_host(&self, env: &dyn Fn(&str) -> Option<String>) -> String {
        [HOST_ENV, "GITLAB_URI", "GL_HOST"]
            .into_iter()
            .map(env)
            .chain([self.host.clone()])
            .find_map(non_empty)
            .unwrap_or_else(|| DEFAULT_HOST.into())
    }

    fn trusts(&self, host: &str, default_host: &str) -> bool {
        let host = trusted_host_key(host);
        let listed = self.hosts.keys().map(String::as_str);
        listed
            .chain([default_host])
            .any(|h| trusted_host_key(h) == host)
    }

    fn entry(&self, host: &str) -> Option<&GlabHost> {
        self.hosts.get(host).or_else(|| {
            let mut entries = self.hosts.iter();
            entries
                .find(|(key, _)| key.eq_ignore_ascii_case(host))
                .map(|(_, entry)| entry)
        })
    }

    fn token(
        &self,
        remote: &Remote,
        api_base: &str,
        env: &dyn Fn(&str) -> Option<String>,
        glab: &AskGlab,
    ) -> Result<String, Error> {
        let host = &remote.host;
        let default_host = self.default_host(env);
        let trusted = self.trusts(host, &default_host);
        let unreadable = |why: String| Error::unreadable("the glab login", why);
        match non_empty(env(TOKEN_ENV)) {
            Some(token) if trusted => return Ok(token),
            Some(_) => {
                return Err(unreadable(format!(
                    "{TOKEN_ENV} was withheld for {host}: it is neither the default host ({default_host}) nor listed in glab's config; if you trust it, set {HOST_ENV}={host} or run `glab auth login --hostname {host}`"
                )));
            }
            None => {}
        }
        let stored = self.stored_token(remote, api_base, glab);
        stored.map_err(|why| {
            let and_host = if trusted {
                String::new()
            } else {
                format!(" and {HOST_ENV}={host}")
            };
            unreadable(format!(
                "no token for {host}: {why}; set {TOKEN_ENV}{and_host}"
            ))
        })
    }

    fn stored_token(
        &self,
        remote: &Remote,
        api_base: &str,
        glab: &AskGlab,
    ) -> Result<String, String> {
        let Some(entry) = self.entry(&remote.host) else {
            return Err("glab's config holds no login for it".into());
        };
        if let Some(token) = non_empty(entry.token.clone()) {
            return Ok(token);
        }
        glab(&format!("https://{}/{}", remote.host, remote.path))
            .and_then(|answer| token_in(&answer, api_base))
            .map_err(|why| format!("glab's config file holds none, and {why}"))
    }
}

/// Asks glab for the login of a project's address and gives back what it answered, or why there is
/// no answer.
pub type AskGlab<'a> = dyn Fn(&str) -> Result<Vec<u8>, String> + 'a;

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

fn token_in(answer: &[u8], api_base: &str) -> Result<String, String> {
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

fn trusted_host_key(spelled: &str) -> String {
    let host = spelled.split_once("://").map_or(spelled, |(_, rest)| rest);
    host.split_once('/')
        .map_or(host, |(host, _)| host)
        .to_ascii_lowercase()
}

fn non_empty(value: Option<String>) -> Option<String> {
    value.filter(|v| !v.is_empty())
}

/// The login for `remote`'s host from glab's config (`None` when there is no config), with the
/// environment overrides applied. A listed host whose entry holds no token has it asked of `glab`.
/// The host is `host[:port]`, as glab writes a `hosts` key; the API address keeps the port unless
/// `api_host` replaces it.
pub fn login(
    glab_yaml: Option<&[u8]>,
    remote: &Remote,
    env: &dyn Fn(&str) -> Option<String>,
    glab: &AskGlab,
) -> Result<Login, Error> {
    let config: GlabConfig = match glab_yaml {
        Some(y) => utf8(y)
            .and_then(|y| serde_yaml_ng::from_slice(&y).map_err(|e| e.to_string()))
            .map_err(|why| Error::malformed("the glab config", why))?,
        None => GlabConfig::default(),
    };
    let host = &remote.host;
    let entry = config.entry(host);
    let protocol =
        non_empty(entry.and_then(|h| h.api_protocol.clone())).unwrap_or_else(|| "https".into());
    let api_host = non_empty(entry.and_then(|h| h.api_host.clone())).unwrap_or_else(|| host.into());
    let ca_cert = non_empty(env(CA_ENV))
        .or_else(|| non_empty(entry.and_then(|h| h.ca_cert.clone())))
        .map(PathBuf::from);
    let api_base = format!("{protocol}://{api_host}");
    let token = config.token(remote, &api_base, env, glab)?;
    Ok(Login {
        api_base,
        token,
        ca_cert,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::adapters::scratch;
    use std::collections::HashMap;

    const YAML: &str = "\
git_protocol: ssh
host: gitlab.com
hosts:
    gitlab.com:
        api_protocol: https
        api_host: gitlab.com
        token: public-token
    gitlab.example.com:
        ca_cert: C:\\certs\\example.crt
        token: example-token
        api_host: gitlab.example.com
        api_protocol: https
        user: someone
";

    fn none(_: &str) -> Option<String> {
        None
    }

    fn of_host(host: &str) -> Remote {
        Remote {
            host: host.into(),
            path: "team/app".into(),
        }
    }

    fn login(
        yaml: Option<&[u8]>,
        host: &str,
        env: &dyn Fn(&str) -> Option<String>,
    ) -> Result<Login, Error> {
        super::login(yaml, &of_host(host), env, &|repo| {
            panic!("glab was asked for {repo}")
        })
    }

    const IN_THE_KEYRING: &str = "\
hosts:
    gitlab.example.com:
        use_keyring: \"true\"
        ca_cert: example.pem
";

    fn glab_answering(yaml: &str, host: &str, answer: &str) -> Result<Login, Error> {
        super::login(Some(yaml.as_bytes()), &of_host(host), &none, &|_| {
            Ok(answer.into())
        })
    }

    #[test]
    fn a_token_glab_keeps_outside_its_config_is_asked_of_glab_for_the_clones_project() {
        let asked = std::cell::RefCell::new(Vec::new());
        let l = super::login(
            Some(IN_THE_KEYRING.as_bytes()),
            &of_host("gitlab.example.com"),
            &none,
            &|repo| {
                asked.borrow_mut().push(repo.to_string());
                Ok(glab_success("https://gitlab.example.com", "pat", "keyring-token").into())
            },
        )
        .unwrap();
        assert_eq!(
            l,
            Login {
                api_base: "https://gitlab.example.com".into(),
                token: "keyring-token".into(),
                ca_cert: Some("example.pem".into()),
            }
        );
        assert_eq!(asked.into_inner(), ["https://gitlab.example.com/team/app"]);
    }

    fn glab_success(address: &str, kind: &str, token: &str) -> String {
        format!(
            r#"{{"type":"success","instance_url":"{address}","token":{{"type":"{kind}","token":"{token}"}}}}"#
        )
    }

    #[test]
    fn glabs_answer_is_read_for_the_address_gltree_calls_whatever_its_case_or_last_slash() {
        let entry = |more: &str| format!("hosts:\n    GitLab.example.com:8443:\n{more}");
        for (more, address) in [
            ("        user: someone\n", "https://gitlab.example.com:8443"),
            (
                "        api_protocol: http\n        api_host: API.example.com/gitlab/\n",
                "http://api.example.com/gitlab",
            ),
        ] {
            for kind in ["pat", "oauth2"] {
                let answer = glab_success(address, kind, "keyring-token");
                for answer in [
                    answer.clone(),
                    format!("{answer}\n\u{2022} a notice after it\n"),
                ] {
                    let l = glab_answering(&entry(more), "gitlab.example.com:8443", &answer)
                        .unwrap_or_else(|e| panic!("{address}: {e}"));
                    assert_eq!(l.token, "keyring-token");
                }
            }
        }
    }

    #[test]
    fn a_token_glab_does_not_give_is_an_error_with_its_reason_and_never_the_token() {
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
            let e = glab_answering(IN_THE_KEYRING, "gitlab.example.com", &answer)
                .unwrap_err()
                .to_string();
            assert_eq!(
                e,
                format!("cannot read the glab login: no token for gitlab.example.com: glab's config file holds none, and {why}; set GITLAB_TOKEN")
            );
            assert!(!e.contains("secret"), "{e}");
        }
    }

    const NOT_AN_ANSWER: &str = "`glab auth credential-helper` gave no answer gltree can read; it needs glab 1.85.0 or later";

    #[test]
    fn a_glab_that_could_not_be_asked_is_an_error_with_the_reason() {
        let e = super::login(
            Some(IN_THE_KEYRING.as_bytes()),
            &of_host("gitlab.example.com"),
            &none,
            &|_| Err("glab did not start: not found".into()),
        )
        .unwrap_err()
        .to_string();
        assert_eq!(
            e,
            "cannot read the glab login: no token for gitlab.example.com: glab's config file holds none, and glab did not start: not found; set GITLAB_TOKEN"
        );
    }

    #[test]
    fn a_missing_token_is_reported_as_the_glab_login() {
        let m = login(None, "gitlab.example.com", &none)
            .unwrap_err()
            .to_string();
        assert!(
            m.starts_with("cannot read the glab login: no token for gitlab.example.com"),
            "{m}"
        );
        assert!(!m.contains("cannot read the tracker"), "{m}");
    }

    #[test]
    fn reads_the_hosts_token_api_address_and_ca() {
        assert_eq!(
            login(Some(YAML.as_bytes()), "gitlab.example.com", &none).unwrap(),
            Login {
                api_base: "https://gitlab.example.com".into(),
                token: "example-token".into(),
                ca_cert: Some(PathBuf::from("C:\\certs\\example.crt")),
            }
        );
    }

    #[test]
    fn a_host_without_a_ca_uses_the_default_roots() {
        assert_eq!(
            login(Some(YAML.as_bytes()), "gitlab.com", &none)
                .unwrap()
                .ca_cert,
            None
        );
    }

    #[test]
    fn the_environment_overrides_token_and_ca() {
        let env = |k: &str| match k {
            TOKEN_ENV => Some("env-token".to_string()),
            CA_ENV => Some("/etc/ca.pem".to_string()),
            _ => None,
        };
        let l = login(Some(YAML.as_bytes()), "gitlab.example.com", &env).unwrap();
        assert_eq!(
            (l.token.as_str(), l.ca_cert),
            ("env-token", Some(PathBuf::from("/etc/ca.pem")))
        );
    }

    fn token_and(vars: &[(&str, &str)]) -> impl Fn(&str) -> Option<String> + use<> {
        let mut vars: Vec<_> = vars.iter().map(|(k, v)| (*k, v.to_string())).collect();
        vars.push((TOKEN_ENV, "env-token".into()));
        env_of(&vars)
    }

    fn withheld(yaml: Option<&str>, host: &str, vars: &[(&str, &str)]) -> String {
        let e = login(yaml.map(str::as_bytes), host, &token_and(vars))
            .unwrap_err()
            .to_string();
        assert!(
            e.starts_with(&format!(
                "cannot read the glab login: GITLAB_TOKEN was withheld for {host}: "
            )),
            "{e}"
        );
        e
    }

    #[test]
    fn the_environment_alone_is_enough_for_gitlab_com_and_withheld_from_any_other_host() {
        let l = login(None, "gitlab.com", &token_and(&[])).unwrap();
        assert_eq!(
            (l.api_base.as_str(), l.token.as_str()),
            ("https://gitlab.com", "env-token")
        );
        assert_eq!(
            withheld(None, "gitlab.example.com", &[]),
            "cannot read the glab login: GITLAB_TOKEN was withheld for gitlab.example.com: it is neither the default host (gitlab.com) nor listed in glab's config; if you trust it, set GITLAB_HOST=gitlab.example.com or run `glab auth login --hostname gitlab.example.com`"
        );
        withheld(Some(YAML), "other.example.com", &[]);
    }

    #[test]
    fn the_default_host_is_the_first_variable_set_else_the_configs_host_else_gitlab_com() {
        let config = "host: config.example.com\n";
        let (first, second, third) = (
            ("GITLAB_HOST", "first.example.com"),
            ("GITLAB_URI", "second.example.com"),
            ("GL_HOST", "third.example.com"),
        );
        for (yaml, vars, default) in [
            (
                Some(config),
                &[first, second, third][..],
                "first.example.com",
            ),
            (Some(config), &[second, third], "second.example.com"),
            (
                Some(config),
                &[("GITLAB_HOST", ""), third],
                "third.example.com",
            ),
            (Some(config), &[], "config.example.com"),
            (None, &[first], "first.example.com"),
            (Some("host: ''\n"), &[], "gitlab.com"),
            (Some("host:\n"), &[], "gitlab.com"),
        ] {
            let env = token_and(vars);
            for host in [
                "first.example.com",
                "second.example.com",
                "third.example.com",
                "config.example.com",
                "gitlab.com",
            ] {
                if host == default {
                    let l = login(yaml.map(str::as_bytes), host, &env)
                        .unwrap_or_else(|e| panic!("{yaml:?} {vars:?}: {e}"));
                    assert_eq!(l.token, "env-token");
                } else {
                    let e = withheld(yaml, host, vars);
                    assert!(e.contains(&format!("the default host ({default})")), "{e}");
                }
            }
        }
    }

    #[test]
    fn a_host_on_another_port_has_its_own_entry_and_is_read_at_that_port() {
        let yaml = "hosts:
    gitlab.example.com:
        token: default-port-token
    gitlab.example.com:8443:
        token: other-port-token
        ca_cert: other-port.pem
";
        let read = |host: &str| login(Some(yaml.as_bytes()), host, &none);
        for host in ["gitlab.example.com:8443", "GitLab.Example.com:8443"] {
            assert_eq!(
                read(host).unwrap(),
                Login {
                    api_base: format!("https://{host}"),
                    token: "other-port-token".into(),
                    ca_cert: Some("other-port.pem".into()),
                }
            );
        }
        let l = read("gitlab.example.com").unwrap();
        assert_eq!(
            (l.api_base.as_str(), l.token.as_str()),
            ("https://gitlab.example.com", "default-port-token")
        );
        let e = read("gitlab.example.com:9443").unwrap_err().to_string();
        assert!(e.contains("no token for gitlab.example.com:9443"), "{e}");
        assert!(
            e.ends_with("set GITLAB_TOKEN and GITLAB_HOST=gitlab.example.com:9443"),
            "{e}"
        );
    }

    #[test]
    fn hosts_compare_with_the_port_and_without_case_scheme_or_path() {
        for (spelled, port) in [
            ("GitLab.Example.com", ""),
            ("https://gitlab.example.com", ""),
            ("gitlab.example.com:8443", ":8443"),
            ("http://GitLab.Example.com:8443/gitlab/", ":8443"),
        ] {
            let listed = format!("hosts:\n    {spelled}:\n        user: someone\n");
            let default = format!("host: {spelled}\n");
            for (yaml, vars) in [
                (None, &[("GITLAB_HOST", spelled)][..]),
                (Some(&default), &[]),
                (Some(&listed), &[]),
            ] {
                for host in ["gitlab.example.com", "GITLAB.example.com"] {
                    let yaml = yaml.map(|y| y.as_bytes());
                    let l = login(yaml, &format!("{host}{port}"), &token_and(vars))
                        .unwrap_or_else(|e| panic!("{spelled}: {e}"));
                    assert_eq!(l.token, "env-token", "{spelled}");
                }
                for host in [
                    "example.com",
                    "gitlab.example.com.evil.example",
                    "evil-gitlab.example.com",
                    "http",
                ] {
                    withheld(yaml.map(String::as_str), &format!("{host}{port}"), vars);
                }
                for other in ["", ":8443", ":9443"].into_iter().filter(|p| *p != port) {
                    let host = format!("gitlab.example.com{other}");
                    withheld(yaml.map(String::as_str), &host, vars);
                }
            }
        }
    }

    #[test]
    fn a_listed_hosts_entry_is_found_by_its_exact_key_else_without_regard_to_case() {
        let entry = |key: &str, name: &str| {
            format!(
                "    {key}:\n        token: {name}-token\n        api_host: {name}.example.com\n        ca_cert: {name}.pem\n"
            )
        };
        let lower = format!("hosts:\n{}", entry("gitlab.example.com", "lower"));
        let mixed = format!("hosts:\n{}", entry("GitLab.Example.com", "mixed"));
        let both = format!("{lower}{}", entry("GitLab.Example.com", "mixed"));
        for (yaml, host, name) in [
            (&lower, "GitLab.Example.com", "lower"),
            (&mixed, "gitlab.example.com", "mixed"),
            (&both, "GitLab.Example.com", "mixed"),
            (&both, "gitlab.example.com", "lower"),
        ] {
            let of_the_entry = |token: String| Login {
                api_base: format!("https://{name}.example.com"),
                token,
                ca_cert: Some(format!("{name}.pem").into()),
            };
            assert_eq!(
                login(Some(yaml.as_bytes()), host, &none).unwrap(),
                of_the_entry(format!("{name}-token"))
            );
            assert_eq!(
                login(Some(yaml.as_bytes()), host, &token_and(&[])).unwrap(),
                of_the_entry("env-token".into())
            );
        }
    }

    #[test]
    fn an_ipv6_host_is_compared_with_its_port_and_its_whole_address() {
        let default = &[("GITLAB_HOST", "[::1]:8443")];
        assert!(login(None, "[::1]:8443", &token_and(default)).is_ok());
        withheld(None, "[::1]", default);
        withheld(None, "[::2]:8443", default);
    }

    #[test]
    fn no_token_anywhere_names_the_variables_that_would_be_used() {
        let missing = |yaml: Option<&str>, host: &str| {
            let e = login(yaml.map(str::as_bytes), host, &none)
                .unwrap_err()
                .to_string();
            let why = format!("no token for {host}: glab's config holds no login for it; set ");
            assert!(e.contains(&why), "{e}");
            e
        };
        let e = missing(None, "gitlab.com");
        assert!(e.ends_with("; set GITLAB_TOKEN"), "{e}");
        for (yaml, host) in [
            (Some(YAML), "other.example.com"),
            (None, "gitlab.example.com"),
        ] {
            let e = missing(yaml, host);
            assert!(
                e.ends_with(&format!("; set GITLAB_TOKEN and GITLAB_HOST={host}")),
                "{e}"
            );
        }
        let l = login(
            Some(IN_THE_KEYRING.as_bytes()),
            "gitlab.example.com",
            &token_and(&[]),
        )
        .unwrap();
        assert_eq!(l.token, "env-token");
    }

    #[test]
    fn a_broken_config_is_reported_as_the_glab_config_not_a_snapshot() {
        let e = login(
            Some("hosts: [unclosed".as_bytes()),
            "gitlab.example.com",
            &none,
        )
        .unwrap_err()
        .to_string();
        assert!(e.starts_with("the glab config is malformed: "), "{e}");
        assert!(!e.contains("snapshot"), "{e}");
    }

    #[test]
    fn a_broken_config_is_an_error_not_a_missing_host() {
        assert!(matches!(
            login(
                Some("hosts: [unclosed".as_bytes()),
                "gitlab.example.com",
                &none
            ),
            Err(Error::Malformed { .. })
        ));
    }

    fn utf16(text: &str, bom: [u8; 2], unit: fn(u16) -> [u8; 2]) -> Vec<u8> {
        bom.into_iter()
            .chain(text.encode_utf16().flat_map(unit))
            .collect()
    }

    #[test]
    fn a_config_with_a_byte_order_mark_reads_in_the_encoding_the_mark_names() {
        let yaml = YAML.replace("example-token", "token-\u{1f511}");
        for (encoding, bytes) in [
            ("UTF-16LE", utf16(&yaml, [0xff, 0xfe], u16::to_le_bytes)),
            ("UTF-16BE", utf16(&yaml, [0xfe, 0xff], u16::to_be_bytes)),
            ("UTF-8", [b"\xef\xbb\xbf", yaml.as_bytes()].concat()),
        ] {
            let l = login(Some(&bytes), "gitlab.example.com", &none)
                .unwrap_or_else(|e| panic!("{encoding}: {e}"));
            assert_eq!(l.token, "token-\u{1f511}", "{encoding}");
        }
    }

    #[test]
    fn a_utf16_config_that_is_cut_or_holds_half_a_pair_is_malformed() {
        for (bytes, why) in [
            (
                b"\xff\xfeh\0o".as_slice(),
                "it ends inside a UTF-16 character",
            ),
            (
                b"\xff\xfe\x00\xd8h\0".as_slice(),
                "unpaired surrogate found: d800",
            ),
        ] {
            let e = login(Some(bytes), "gitlab.example.com", &none).unwrap_err();
            assert_eq!(
                e.to_string(),
                format!("the glab config is malformed: {why}")
            );
        }
    }

    fn write_config(path: &Path, _mode: u32) {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, YAML).unwrap();
        #[cfg(unix)]
        std::fs::set_permissions(path, std::os::unix::fs::PermissionsExt::from_mode(_mode))
            .unwrap();
    }

    fn only(files: &[&Path]) -> GlabConfigPaths {
        GlabConfigPaths {
            own_files: files.iter().map(|p| p.to_path_buf()).collect(),
            ..Default::default()
        }
    }

    #[test]
    fn a_glab_config_that_is_not_there_moves_on_to_the_next_candidate() {
        let dir = scratch("glab-config", "next");
        let (absent, second) = (dir.join("absent.yml"), dir.join("second.yml"));
        write_config(&second, 0o600);
        assert_eq!(
            read_glab_config(&only(&[&absent, &second]))
                .unwrap()
                .as_deref(),
            Some(YAML.as_bytes())
        );
        assert_eq!(read_glab_config(&only(&[&absent])).unwrap(), None);
    }

    #[test]
    fn a_glab_config_that_is_there_and_cannot_be_read_fails_before_the_next_candidate() {
        let dir = scratch("glab-config", "first");
        let (first, second) = (dir.join("first.yml"), dir.join("second.yml"));
        std::fs::create_dir_all(&first).unwrap();
        write_config(&second, 0o600);
        let e = read_glab_config(&only(&[&first, &second])).unwrap_err();
        assert!(!e.to_string().contains("permissions"), "{e}");
        assert!(
            e.to_string().starts_with(&format!(
                "cannot read the glab config {}: ",
                first.display()
            )),
            "{e}"
        );
    }

    #[cfg(unix)]
    #[test]
    fn a_config_that_cannot_be_reached_is_passed_over_only_in_a_system_wide_place() {
        let dir = scratch("glab-config", "unreachable");
        let (locked, plain) = (dir.join("locked"), dir.join("plain"));
        write_config(&locked.join("config.yml"), 0o644);
        std::fs::write(&plain, "").unwrap();
        let mode = |m| std::os::unix::fs::PermissionsExt::from_mode(m);
        std::fs::set_permissions(&locked, mode(0o000)).unwrap();
        let good = dir.join("good").join("config.yml");
        write_config(&good, 0o644);
        let unreachable = [locked.join("config.yml"), plain.join("config.yml")];
        let read = unreachable.clone().map(|first| {
            let paths = |own_files: Vec<PathBuf>, shared_files: Vec<PathBuf>| GlabConfigPaths {
                own_files,
                shared_files,
                shared_dirs: vec![locked.clone(), plain.clone(), dir.join("good")],
                ..Default::default()
            };
            (
                read_glab_config(&paths(vec![], vec![first.clone(), good.clone()])),
                read_glab_config(&paths(vec![], vec![first.clone()])),
                read_glab_config(&paths(vec![first], vec![good.clone()])),
            )
        });
        std::fs::set_permissions(&locked, mode(0o700)).unwrap();
        for ((then_good, alone, own), first) in read.into_iter().zip(unreachable) {
            assert_eq!(then_good.unwrap().as_deref(), Some(YAML.as_bytes()));
            assert_eq!(alone.unwrap(), None);
            let e = own.unwrap_err().to_string();
            assert!(
                e.starts_with(&format!(
                    "cannot read the glab config {}: ",
                    first.display()
                )),
                "{e}"
            );
        }
    }

    #[cfg(unix)]
    #[test]
    fn a_system_wide_config_that_is_there_and_cannot_be_read_fails_before_the_next() {
        let dir = scratch("glab-config", "shared-unreadable");
        let (first, second) = (dir.join("first.yml"), dir.join("second.yml"));
        write_config(&first, 0o000);
        write_config(&second, 0o600);
        let paths = GlabConfigPaths {
            shared_files: vec![first.clone(), second],
            shared_dirs: vec![dir.to_path_buf()],
            ..Default::default()
        };
        let e = read_glab_config(&paths).unwrap_err().to_string();
        assert!(
            e.starts_with(&format!(
                "cannot read the glab config {}: ",
                first.display()
            )),
            "{e}"
        );
        assert!(!e.contains("glab requires"), "{e}");
    }

    #[cfg(unix)]
    #[test]
    fn a_user_config_is_read_only_at_600() {
        let dir = scratch("glab-config", "user-mode");
        let (first, second) = (dir.join("first.yml"), dir.join("second.yml"));
        write_config(&second, 0o600);
        for mode in [0o644, 0o640, 0o604, 0o400, 0o700, 0o000] {
            let _ = std::fs::remove_file(&first);
            write_config(&first, mode);
            let e = read_glab_config(&only(&[&first, &second])).unwrap_err();
            assert_eq!(
                e.to_string(),
                format!(
                    "cannot read the glab config {}: its permissions are {mode:03o}, and glab requires 600 (chmod 600)",
                    first.display()
                )
            );
        }
        std::fs::remove_file(&first).unwrap();
        write_config(&first, 0o600);
        assert!(read_glab_config(&only(&[&first])).unwrap().is_some());
    }

    #[cfg(unix)]
    #[test]
    fn a_system_wide_config_is_read_unless_group_or_others_can_write_it() {
        let dir = scratch("glab-config", "shared-mode");
        let shared = dir.join("etc").join("glab-cli");
        let link = dir.join("link");
        std::fs::create_dir_all(&shared).unwrap();
        std::os::unix::fs::symlink(&shared, &link).unwrap();
        let file = shared.join("config.yml");
        for named in [&shared, &link] {
            let named = named.join("config.yml");
            let paths = GlabConfigPaths {
                shared_dirs: vec![shared.clone()],
                ..only(&[&named])
            };
            for mode in [0o644, 0o444, 0o600, 0o755] {
                let _ = std::fs::remove_file(&file);
                write_config(&file, mode);
                assert!(read_glab_config(&paths).unwrap().is_some(), "{mode:o}");
            }
            for mode in [0o664, 0o646, 0o666] {
                let _ = std::fs::remove_file(&file);
                write_config(&file, mode);
                assert_eq!(
                    read_glab_config(&paths).unwrap_err().to_string(),
                    format!(
                        "cannot read the glab config {}: its permissions are {mode:o}, and glab requires a system-wide config not to be writable by group or others (chmod go-w)",
                        named.display()
                    )
                );
            }
        }
    }

    #[cfg(unix)]
    #[test]
    fn the_legacy_directory_is_the_users_own_even_when_listed_as_system_wide() {
        let dir = scratch("glab-config", "legacy-mode");
        let legacy = dir.join(".config").join("glab-cli");
        let file = legacy.join("config.yml");
        write_config(&file, 0o644);
        let paths = GlabConfigPaths {
            legacy_dir: Some(legacy.clone()),
            shared_dirs: vec![legacy],
            ..only(&[&file])
        };
        let e = read_glab_config(&paths).unwrap_err().to_string();
        assert!(e.contains("glab requires 600"), "{e}");
    }

    fn abs(path: &str) -> PathBuf {
        PathBuf::from(if cfg!(windows) {
            format!("C:{path}")
        } else {
            path.to_string()
        })
    }

    fn env_of(vars: &[(&str, String)]) -> impl Fn(&str) -> Option<String> + use<> {
        let vars: HashMap<String, String> = vars
            .iter()
            .map(|(k, v)| (k.to_string(), v.clone()))
            .collect();
        move |k| vars.get(k).cloned()
    }

    fn text(path: PathBuf) -> String {
        path.into_os_string().into_string().unwrap()
    }

    fn list(paths: &[PathBuf]) -> String {
        text(std::env::join_paths(paths).unwrap().into())
    }

    fn configs(bases: &[PathBuf]) -> Vec<PathBuf> {
        glab_dirs(bases)
            .iter()
            .map(|d| d.join("config.yml"))
            .collect()
    }

    fn searched(paths: &GlabConfigPaths) -> Vec<PathBuf> {
        [paths.own_files.clone(), paths.shared_files.clone()].concat()
    }

    fn glab_dirs(bases: &[PathBuf]) -> Vec<PathBuf> {
        bases.iter().map(|b| b.join("glab-cli")).collect()
    }

    fn platform_env() -> Vec<(&'static str, String)> {
        vec![
            ("LOCALAPPDATA", text(abs("/local"))),
            ("ProgramData", text(abs("/program-data"))),
            ("APPDATA", text(abs("/roaming"))),
        ]
    }

    fn platform_home() -> PathBuf {
        if cfg!(windows) {
            abs("/local")
        } else if cfg!(target_os = "macos") {
            abs("/home/u/Library/Application Support")
        } else {
            abs("/home/u/.config")
        }
    }

    fn platform_dirs() -> Vec<PathBuf> {
        if cfg!(windows) {
            vec![abs("/program-data"), abs("/roaming")]
        } else if cfg!(target_os = "macos") {
            vec![
                abs("/home/u/Library/Preferences"),
                abs("/Library/Application Support"),
                abs("/Library/Preferences"),
                abs("/home/u/.config"),
            ]
        } else {
            vec![abs("/etc/xdg")]
        }
    }

    #[test]
    fn glab_config_dir_alone_when_set() {
        let mut vars = platform_env();
        vars.push(("GLAB_CONFIG_DIR", "/cfg".into()));
        let paths = glab_config_paths(&env_of(&vars), Some(abs("/home/u")));
        assert_eq!(searched(&paths), [PathBuf::from("/cfg").join("config.yml")]);
        assert_eq!(paths.shared_dirs, glab_dirs(&platform_dirs()));
    }

    #[test]
    fn otherwise_the_legacy_place_then_xdg_config_home_then_each_xdg_config_dir() {
        let env = env_of(&[
            ("XDG_CONFIG_HOME", text(abs("/xdg"))),
            ("XDG_CONFIG_DIRS", list(&[abs("/one"), abs("/two")])),
        ]);
        let paths = glab_config_paths(&env, Some(abs("/home/u")));
        assert_eq!(
            searched(&paths),
            configs(&[
                abs("/home/u/.config"),
                abs("/xdg"),
                abs("/one"),
                abs("/two")
            ])
        );
        assert_eq!(
            paths.legacy_dir,
            Some(abs("/home/u/.config").join("glab-cli"))
        );
        assert_eq!(
            paths.shared_dirs,
            [abs("/one").join("glab-cli"), abs("/two").join("glab-cli")]
        );
    }

    #[test]
    fn a_place_named_twice_is_searched_once() {
        let env = env_of(&[
            ("XDG_CONFIG_HOME", text(abs("/xdg"))),
            (
                "XDG_CONFIG_DIRS",
                list(&[
                    abs("/xdg"),
                    abs("/one"),
                    abs("/home/u/.config"),
                    abs("/one"),
                ]),
            ),
        ]);
        assert_eq!(
            searched(&glab_config_paths(&env, Some(abs("/home/u")))),
            configs(&[abs("/home/u/.config"), abs("/xdg"), abs("/one")])
        );
    }

    #[test]
    fn a_system_wide_place_that_is_also_the_users_is_searched_as_the_users() {
        let env = env_of(&[
            ("XDG_CONFIG_HOME", text(abs("/xdg"))),
            ("XDG_CONFIG_DIRS", list(&[abs("/one"), abs("/xdg")])),
        ]);
        let paths = glab_config_paths(&env, Some(abs("/home/u")));
        assert_eq!(
            paths.own_files,
            configs(&[abs("/home/u/.config"), abs("/xdg")])
        );
        assert_eq!(paths.shared_files, configs(&[abs("/one")]));
    }

    #[test]
    fn without_the_xdg_variables_the_platforms_own_places_are_searched() {
        let mut expected = vec![abs("/home/u/.config")];
        for d in std::iter::once(platform_home()).chain(platform_dirs()) {
            if !expected.contains(&d) {
                expected.push(d);
            }
        }
        assert_eq!(
            searched(&glab_config_paths(
                &env_of(&platform_env()),
                Some(abs("/home/u"))
            )),
            configs(&expected)
        );
    }

    #[test]
    fn a_relative_xdg_path_is_not_searched() {
        let mut vars = platform_env();
        vars.push(("XDG_CONFIG_HOME", "xdg".into()));
        vars.push(("XDG_CONFIG_DIRS", list(&["one".into(), abs("/two")])));
        assert_eq!(
            searched(&glab_config_paths(&env_of(&vars), Some(abs("/home/u")))),
            {
                let mut expected = vec![abs("/home/u/.config")];
                if platform_home() != expected[0] {
                    expected.push(platform_home());
                }
                expected.push(abs("/two"));
                configs(&expected)
            }
        );
        vars.pop();
        vars.push(("XDG_CONFIG_DIRS", "one".into()));
        assert_eq!(
            glab_config_paths(&env_of(&vars), Some(abs("/home/u"))).shared_dirs,
            glab_dirs(&platform_dirs())
        );
    }

    #[test]
    fn an_xdg_path_may_start_with_the_home_folder_as_glab_writes_it() {
        let marks: &[&str] = if cfg!(windows) {
            &["%USERPROFILE%"]
        } else {
            &["~", "$HOME"]
        };
        for mark in marks {
            let env = env_of(&[
                ("XDG_CONFIG_HOME", format!("{mark}/mine")),
                ("XDG_CONFIG_DIRS", format!("{mark}/shared")),
            ]);
            assert_eq!(
                searched(&glab_config_paths(&env, Some(abs("/home/u")))),
                configs(&[
                    abs("/home/u/.config"),
                    abs("/home/u/mine"),
                    abs("/home/u/shared")
                ]),
                "{mark}"
            );
        }
    }
}
