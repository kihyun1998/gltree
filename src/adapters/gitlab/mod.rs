//! The tracker on a GitLab server, over its GraphQL API.

use crate::core::item::Item;
use crate::tracker::{Created, Error, Linked, Tracker};
use answer::{answer, created, link_id, linked};
use login::Login;
use query::Html;
use read::{read_item, read_items, read_items_with_comments, read_level};
use serde_json::{Value, json};
use std::collections::HashMap;
use ureq::Agent;

mod answer;
#[cfg(test)]
mod fixtures;
pub mod login;

#[cfg(target_os = "macos")]
pub mod macos_tls;

mod query;
mod read;
pub mod remote;

// Every platform but macOS hands the configured CA to native-tls. macOS goes through the pinned
// verifier in `macos_tls`, because Security.framework refuses a long-lived self-signed sheet.
#[cfg(not(target_os = "macos"))]
use ureq::tls::{PemItem, RootCerts, TlsConfig, TlsProvider, parse_pem};

/// Item numbers per level request; with 100 linked items each it stays under GitLab's complexity cap.
pub const LEVEL_BATCH: usize = 100;

pub(crate) const TRACKER: &str = "the tracker";

pub(crate) fn ca_name(path: &std::path::Path) -> String {
    format!("the CA certificate {}", path.display())
}

pub struct GitLab {
    agent: Agent,
    login: Login,
    project: String,
}

impl GitLab {
    pub fn new(login: Login, project: &str) -> Result<GitLab, Error> {
        let config = Agent::config_builder().http_status_as_error(false);
        let agent: Agent = match &login.ca_cert {
            None => config.build().into(),
            Some(path) => {
                let pem = std::fs::read(path)
                    .map_err(|e| Error::unreadable(ca_name(path), e.to_string()))?;

                #[cfg(target_os = "macos")]
                let agent = macos_tls::agent(config.build(), &pem, path)?;

                #[cfg(not(target_os = "macos"))]
                let agent = {
                    let certs: Vec<_> = parse_pem(&pem)
                        .filter_map(|item| match item {
                            Ok(PemItem::Certificate(c)) => Some(c),
                            _ => None,
                        })
                        .collect();
                    if certs.is_empty() {
                        return Err(Error::malformed(
                            ca_name(path),
                            "it holds no PEM certificate",
                        ));
                    }
                    config
                        .tls_config(
                            TlsConfig::builder()
                                .provider(TlsProvider::NativeTls)
                                .root_certs(RootCerts::new_with_certs(&certs))
                                .build(),
                        )
                        .build()
                        .into()
                };

                agent
            }
        };
        Ok(GitLab {
            agent,
            login,
            project: project.into(),
        })
    }

    fn graphql(&self, query: &str) -> Result<Value, Error> {
        let url = format!("{}/api/graphql", self.login.api_base);
        let (status, bytes) = self.call(Method::Post, &url, Some(&json!({ "query": query })))?;
        answer(status, &bytes)
    }

    /// Every item with its comments, for a snapshot; a read `all_items` does not pay for.
    pub fn items_with_comments(&self) -> Result<Vec<Item>, Error> {
        read_items_with_comments(&self.project, &mut |q| self.graphql(q))
    }

    /// A REST call under this project, e.g. `issues`; the status and the body.
    fn rest(
        &self,
        method: Method,
        path: &str,
        body: Option<&Value>,
    ) -> Result<(u16, Vec<u8>), Error> {
        let url = format!(
            "{}/api/v4/projects/{}/{path}",
            self.login.api_base,
            encode_path(&self.project)
        );
        self.call(method, &url, body)
    }

    fn call(
        &self,
        method: Method,
        url: &str,
        body: Option<&Value>,
    ) -> Result<(u16, Vec<u8>), Error> {
        let auth = format!("Bearer {}", self.login.token);
        let json = body
            .map(|b| serde_json::to_vec(b).expect("a JSON value serialises"))
            .unwrap_or_default();
        let sent = match method {
            Method::Get => self.agent.get(url).header("Authorization", &auth).call(),
            Method::Delete => self.agent.delete(url).header("Authorization", &auth).call(),
            Method::Post => self
                .agent
                .post(url)
                .header("Authorization", &auth)
                .header("Content-Type", "application/json")
                .send(&json[..]),
            Method::Put => self
                .agent
                .put(url)
                .header("Authorization", &auth)
                .header("Content-Type", "application/json")
                .send(&json[..]),
        };
        let mut resp = sent.map_err(|e| Error::unreadable(TRACKER, format!("{url}: {e}")))?;
        let status = resp.status().as_u16();
        let bytes = resp
            .body_mut()
            .with_config()
            .limit(u64::MAX)
            .read_to_vec()
            .map_err(|e| Error::unreadable(TRACKER, format!("{url}: {e}")))?;
        Ok((status, bytes))
    }
}

impl Tracker for GitLab {
    fn all_items(&self) -> Result<Vec<Item>, Error> {
        read_items(&self.project, &mut |q| self.graphql(q))
    }

    fn item_with_comments(&self, iid: u64) -> Result<Item, Error> {
        read_item(&self.project, iid, Html::Without, &mut |q| self.graphql(q))
    }

    fn item_rendered(&self, iid: u64) -> Result<Item, Error> {
        read_item(&self.project, iid, Html::With, &mut |q| self.graphql(q))
    }

    fn level(&self, iids: &[u64]) -> Result<HashMap<u64, Linked>, Error> {
        read_level(&self.project, iids, &mut |q| self.graphql(q))
    }

    fn create_item(&self, title: &str, desc: &str, labels: &[String]) -> Result<Created, Error> {
        let body = json!({ "title": title, "description": desc, "labels": labels.join(",") });
        let (status, bytes) = self.rest(Method::Post, "issues", Some(&body))?;
        created(status, &bytes)
    }

    fn add_link(&self, a: u64, b: u64) -> Result<(), Error> {
        let body = json!({ "target_project_id": self.project, "target_issue_iid": b, "link_type": "relates_to" });
        let (status, bytes) = self.rest(Method::Post, &format!("issues/{a}/links"), Some(&body))?;
        linked(status, &bytes)
    }

    fn set_desc(&self, iid: u64, desc: &str) -> Result<(), Error> {
        let (status, bytes) = self.rest(
            Method::Put,
            &format!("issues/{iid}"),
            Some(&json!({ "description": desc })),
        )?;
        created(status, &bytes).map(|_| ())
    }

    fn remove_link(&self, a: u64, b: u64) -> Result<(), Error> {
        let (status, bytes) = self.rest(Method::Get, &format!("issues/{a}/links"), None)?;
        let Some(id) = link_id(status, &bytes, b)? else {
            return Ok(());
        };
        let (status, bytes) = self.rest(Method::Delete, &format!("issues/{a}/links/{id}"), None)?;
        linked(status, &bytes)
    }
}

#[derive(Clone, Copy)]
enum Method {
    Get,
    Post,
    Put,
    Delete,
}

/// A project path as one URL segment: `group/app` → `group%2Fapp`.
pub fn encode_path(path: &str) -> String {
    path.bytes()
        .map(|c| match c {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' => {
                (c as char).to_string()
            }
            _ => format!("%{c:02X}"),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_project_path_is_one_url_segment() {
        assert_eq!(encode_path("team/sub/app.v2"), "team%2Fsub%2Fapp.v2");
    }

    fn ca_error(name: &str, pem: Option<&[u8]>) -> (std::path::PathBuf, String) {
        let path = std::env::temp_dir().join(format!("gltree-{}-{name}", std::process::id()));
        let _ = std::fs::remove_file(&path);
        if let Some(pem) = pem {
            std::fs::write(&path, pem).unwrap();
        }
        let login = Login {
            api_base: "https://gitlab.example.com".into(),
            token: "t".into(),
            ca_cert: Some(path.clone()),
        };
        let m = GitLab::new(login, "team/app").err().unwrap().to_string();
        let _ = std::fs::remove_file(&path);
        (path, m)
    }

    #[test]
    fn a_ca_certificate_that_cannot_be_read_is_reported_as_that_certificate() {
        let (path, m) = ca_error("no-such-ca.pem", None);
        assert!(
            m.starts_with(&format!(
                "cannot read the CA certificate {}: ",
                path.display()
            )),
            "{m}"
        );
        assert!(!m.contains("cannot read the tracker"), "{m}");
    }

    #[test]
    fn a_ca_certificate_without_a_pem_certificate_is_malformed() {
        let (path, m) = ca_error("not-a-ca.pem", Some(b"not a certificate"));
        assert_eq!(
            m,
            format!(
                "the CA certificate {} is malformed: it holds no PEM certificate",
                path.display()
            )
        );
    }
}
