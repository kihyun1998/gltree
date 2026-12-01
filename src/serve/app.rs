use super::JSON_VERSION;
use super::http::{Response, Status, error};
use super::repo::{Open, Repo};
use crate::adapters::config::RepoConfig;
use crate::tracker::{Error, Tracker};
use serde_json::{Value, json};
use std::sync::Arc;

/// The server: the tracker of the clone it runs in, or every registered repo.
pub struct App {
    pub(super) repos: Vec<Repo>,
    pub(super) registered: bool,
    pub(super) port: u16,
}

impl App {
    /// An app over the tracker of the clone it runs in, with nothing read yet; `start` makes the
    /// first read.
    pub fn new(open: Open, walk: bool, config: RepoConfig, port: u16) -> App {
        App {
            repos: vec![Repo::of_clone(open, walk, config)],
            registered: false,
            port,
        }
    }

    /// An app over registered repos, each named, shown in the order given.
    pub fn registered(repos: Vec<Repo>, port: u16) -> App {
        App {
            repos,
            registered: true,
            port,
        }
    }

    /// Starts the first full read of the `repo`th repo on its own thread, from `first`, and
    /// returns at once; its `/api/families` answers `reading` until it ends. `first` is an error
    /// when the tracker could not be opened, and the read fails with it. `report` gets the number
    /// of families read, or the error.
    pub fn start(
        self: &Arc<Self>,
        repo: usize,
        first: Result<Box<dyn Tracker + Send>, Error>,
        report: impl FnOnce(Result<usize, Error>) + Send + 'static,
    ) -> std::thread::JoinHandle<()> {
        let begun = self.repos[repo].begin();
        let app = Arc::clone(self);
        std::thread::spawn(move || {
            if begun {
                report(app.repos[repo].finish(Some(first)));
            }
        })
    }

    pub(super) fn repos_json(&self) -> Value {
        let repos: Vec<Value> = if self.registered {
            self.repos.iter().map(Repo::summary).collect()
        } else {
            vec![]
        };
        json!({ "version": JSON_VERSION, "repos": repos })
    }

    pub(super) fn repo(&self, query: Option<&str>) -> Result<&Repo, Response> {
        let mut named = query
            .into_iter()
            .flat_map(|q| q.split('&'))
            .filter_map(|pair| pair.strip_prefix("repo="));
        let (name, again) = (named.next(), named.next());
        if again.is_some() {
            return Err(error(Status::BadRequest, "name one repo with ?repo="));
        }
        match (self.registered, name) {
            (false, None) => Ok(&self.repos[0]),
            (false, Some(_)) => Err(error(
                Status::NotFound,
                "no repo is registered; this server shows the clone it runs in",
            )),
            (true, None) => Err(error(
                Status::BadRequest,
                "name a repo with ?repo=NAME; /api/repos lists them",
            )),
            (true, Some(name)) => self
                .repos
                .iter()
                .find(|r| r.name.as_deref() == Some(name))
                .ok_or_else(|| {
                    error(
                        Status::NotFound,
                        &format!("no repo is registered as `{name}`"),
                    )
                }),
        }
    }

    pub(super) fn ours(&self, authority: &str) -> bool {
        let (name, port) = match authority.rsplit_once(':') {
            Some((name, port)) => (name, port.parse().ok()),
            None => (authority, Some(80)),
        };
        port == Some(self.port)
            && ["127.0.0.1", "localhost"]
                .iter()
                .any(|n| n.eq_ignore_ascii_case(name))
    }
}
