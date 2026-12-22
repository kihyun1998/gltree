use super::JSON_VERSION;
use super::http::{Response, Status, error, ok};
use super::keeper::Keeper;
use super::repo::{Open, Repo};
use crate::adapters::config::RepoConfig;
use crate::adapters::repos;
use crate::adapters::settings::{Change, REFRESH_MINUTES, Settings, Theme};
use crate::tracker::{Error, Tracker};
use serde::Deserialize;
use serde_json::{Value, json};
use std::path::Path;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Instant;

/// The server: the tracker of the clone it runs in, a snapshot's, or every registered repo.
pub struct App {
    pub(super) shown: Mutex<Shown>,
    pub(super) keeper: Arc<dyn Keeper>,
    pub(super) snapshot: bool,
    pub(super) port: u16,
}

pub(super) enum Shown {
    Alone(Arc<Repo>),
    Registered(Vec<Arc<Repo>>),
    Nothing,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Registration {
    path: String,
    name: Option<String>,
    #[serde(default)]
    clone_too: bool,
}

impl App {
    /// An app over the clone it runs in, no repo being registered, with nothing read yet; `start`
    /// makes the first read.
    pub fn of_clone(open: Open, config: RepoConfig, keeper: Arc<dyn Keeper>, port: u16) -> App {
        App::over(Repo::started(open, true, config), false, keeper, port)
    }

    /// An app over a snapshot, which leaves the repo list out; `start` makes the first read.
    pub fn of_snapshot(open: Open, config: RepoConfig, keeper: Arc<dyn Keeper>, port: u16) -> App {
        App::over(Repo::started(open, false, config), true, keeper, port)
    }

    /// An app over the registered repos, none shown until `sync` reads the list.
    pub fn of_registered(keeper: Arc<dyn Keeper>, port: u16) -> App {
        App {
            shown: Mutex::new(Shown::Registered(vec![])),
            keeper,
            snapshot: false,
            port,
        }
    }

    fn over(repo: Repo, snapshot: bool, keeper: Arc<dyn Keeper>, port: u16) -> App {
        App {
            shown: Mutex::new(Shown::Alone(Arc::new(repo))),
            keeper,
            snapshot,
            port,
        }
    }

    /// Starts the first full read of the tracker the app was made over on its own thread, from
    /// `first`, and returns at once; `/api/families` answers `reading` until it ends. With the
    /// registered repos shown it starts nothing: `sync` reads those.
    pub fn start(&self, first: Box<dyn Tracker + Send>) -> Option<std::thread::JoinHandle<()>> {
        let Shown::Alone(repo) = &*self.shown() else {
            return None;
        };
        self.keeper.say("reading the whole tracker");
        Some(self.read_first(repo, Some(first)))
    }

    /// Brings the repos shown in line with the list as its file holds it now, and starts the first
    /// read of each one that is new. When the list cannot be read the repos shown stay, and the
    /// reason comes back. When the last registered repo is gone, the clone the server was started
    /// in is shown, or nothing where there is none.
    pub fn sync(&self) -> Option<String> {
        if self.snapshot {
            return None;
        }
        let mut shown = self.shown();
        let listed = match self.keeper.registered() {
            Ok(listed) => listed,
            Err(e) => return Some(e.to_string()),
        };
        let before = match &mut *shown {
            Shown::Registered(repos) => std::mem::take(repos),
            _ if listed.is_empty() => return None,
            _ => vec![],
        };
        if listed.is_empty() {
            *shown = match self.keeper.clone_here() {
                Some(here) => {
                    let repo = Arc::new(self.repo_at(None, &here.path));
                    self.keeper.say("reading the whole tracker");
                    self.read_first(&repo, None);
                    Shown::Alone(repo)
                }
                None => Shown::Nothing,
            };
            return None;
        }
        let mut added = vec![];
        let now = listed
            .iter()
            .map(|listed| {
                let kept = before.iter().find(|repo| {
                    repo.name.as_ref() == Some(&listed.name)
                        && repo.path.as_ref() == Some(&listed.path)
                });
                kept.cloned().unwrap_or_else(|| {
                    let repo = Arc::new(self.repo_at(Some(listed.name.clone()), &listed.path));
                    added.push(Arc::clone(&repo));
                    repo
                })
            })
            .collect();
        *shown = Shown::Registered(now);
        if !added.is_empty() {
            let names: Vec<&str> = added.iter().filter_map(|r| r.name.as_deref()).collect();
            self.keeper.say(&format!(
                "reading {} registered {}: {}",
                names.len(),
                if names.len() == 1 { "repo" } else { "repos" },
                names.join(", ")
            ));
        }
        for repo in &added {
            self.read_first(repo, None);
        }
        None
    }

    fn repo_at(&self, name: Option<String>, path: &Path) -> Repo {
        let (opens, reads) = (Arc::clone(&self.keeper), Arc::clone(&self.keeper));
        let (opened, read) = (path.to_path_buf(), path.to_path_buf());
        Repo::at(
            name,
            path.to_path_buf(),
            Box::new(move || opens.open(&opened)),
            Box::new(move || reads.config(&read)),
        )
    }

    fn read_first(
        &self,
        repo: &Arc<Repo>,
        first: Option<Box<dyn Tracker + Send>>,
    ) -> std::thread::JoinHandle<()> {
        let begun = repo.begin();
        let (repo, keeper) = (Arc::clone(repo), Arc::clone(&self.keeper));
        std::thread::spawn(move || {
            if !begun {
                return;
            }
            let began = Instant::now();
            let read = repo.finish(first);
            let named = repo
                .name
                .as_ref()
                .map_or(String::new(), |n| format!("{n}: "));
            keeper.say(&match read {
                Ok(n) => format!(
                    "{named}read {n} families in {:.1} s",
                    began.elapsed().as_secs_f64()
                ),
                Err(e) => format!("{named}the first read failed: {e}"),
            });
        })
    }

    fn shown(&self) -> MutexGuard<'_, Shown> {
        self.shown.lock().unwrap_or_else(|p| p.into_inner())
    }

    pub(super) fn repos_json(&self) -> Value {
        let trouble = self.sync();
        let here = (!self.snapshot).then(|| self.keeper.clone_here()).flatten();
        let (showing, read_at, repos) = match &*self.shown() {
            Shown::Registered(repos) => {
                let repos = repos.iter().map(|r| r.summary()).collect();
                ("registered", None, repos)
            }
            Shown::Alone(repo) if self.snapshot => ("snapshot", repo.read_at(), vec![]),
            Shown::Alone(repo) => ("clone", repo.read_at(), vec![]),
            Shown::Nothing => ("nothing", None, vec![]),
        };
        json!({
            "version": JSON_VERSION,
            "showing": showing,
            "clone": here.map(|repos::Repo { name, path }| json!({ "name": name, "path": path })),
            "read_at": read_at,
            "error": trouble,
            "repos": repos,
        })
    }

    pub(super) fn repo(&self, query: Option<&str>) -> Result<Arc<Repo>, Response> {
        let name = repo_named(query)?;
        self.sync();
        match (&*self.shown(), name) {
            (Shown::Alone(repo), None) => Ok(Arc::clone(repo)),
            (Shown::Alone(_), Some(_)) => Err(error(
                Status::NotFound,
                "no repo is registered; this server shows the clone it runs in",
            )),
            (Shown::Nothing, _) => Err(error(
                Status::NotFound,
                "no repo is registered, and this server was started outside a clone",
            )),
            (Shown::Registered(_), None) => Err(error(
                Status::BadRequest,
                "name a repo with ?repo=NAME; /api/repos lists them",
            )),
            (Shown::Registered(repos), Some(name)) => repos
                .iter()
                .find(|r| r.name.as_deref() == Some(name))
                .cloned()
                .ok_or_else(|| {
                    error(
                        Status::NotFound,
                        &format!("no repo is registered as `{name}`"),
                    )
                }),
        }
    }

    pub(super) fn register(&self, body: &[u8]) -> Response {
        if self.snapshot {
            return list_unused();
        }
        let wanted: Registration = match serde_json::from_slice(body) {
            Ok(wanted) => wanted,
            Err(e) => return unreadable_body(&e),
        };
        let path = unquoted(&wanted.path);
        if path.is_empty() {
            return error(Status::BadRequest, "give the path of a clone");
        }
        let name = wanted.name.as_deref().map(str::trim);
        self.changed_list(if Path::new(path).is_absolute() {
            self.keeper.register(
                Path::new(path),
                name.filter(|n| !n.is_empty()),
                wanted.clone_too,
            )
        } else {
            Err(Error::Refused(format!("`{path}` is not an absolute path")))
        })
    }

    pub(super) fn unregister(&self, query: Option<&str>) -> Response {
        if self.snapshot {
            return list_unused();
        }
        match repo_named(query) {
            Err(refused) => refused,
            Ok(None) => error(
                Status::BadRequest,
                "name the repo to remove with ?repo=NAME",
            ),
            Ok(Some(name)) => self.changed_list(self.keeper.unregister(name)),
        }
    }

    fn changed_list(&self, change: Result<(), Error>) -> Response {
        match change {
            Ok(()) => ok(&self.repos_json()),
            Err(e) => error(Status::Conflict, &e.to_string()),
        }
    }

    pub(super) fn settings_json(&self) -> Value {
        match self.keeper.settings() {
            Ok(settings) => settings_json(&settings, None),
            Err(e) => settings_json(&Settings::default(), Some(e.to_string())),
        }
    }

    pub(super) fn theme(&self) -> Theme {
        self.keeper.settings().unwrap_or_default().theme
    }

    pub(super) fn change_settings(&self, body: &[u8]) -> Response {
        let change: Change = match serde_json::from_slice(body) {
            Ok(change) => change,
            Err(e) => return unreadable_body(&e),
        };
        match self.keeper.change_settings(&change) {
            Ok(settings) => ok(&settings_json(&settings, None)),
            Err(e) => error(Status::Conflict, &e.to_string()),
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

fn repo_named(query: Option<&str>) -> Result<Option<&str>, Response> {
    let mut named = query
        .into_iter()
        .flat_map(|q| q.split('&'))
        .filter_map(|pair| pair.strip_prefix("repo="));
    let name = named.next();
    match named.next() {
        Some(_) => Err(error(Status::BadRequest, "name one repo with ?repo=")),
        None => Ok(name),
    }
}

fn settings_json(settings: &Settings, trouble: Option<String>) -> Value {
    json!({
        "version": JSON_VERSION,
        "auto_refresh": settings.auto_refresh,
        "refresh_minutes": settings.refresh_minutes,
        "refresh_choices": REFRESH_MINUTES,
        "theme": settings.theme,
        "error": trouble,
    })
}

fn unreadable_body(e: &serde_json::Error) -> Response {
    error(
        Status::BadRequest,
        &format!("a request body gltree cannot read: {e}"),
    )
}

fn list_unused() -> Response {
    error(
        Status::Conflict,
        "this server was started with --snapshot, which leaves the repo list out",
    )
}

fn unquoted(path: &str) -> &str {
    let path = path.trim();
    path.strip_prefix('"')
        .and_then(|p| p.strip_suffix('"'))
        .unwrap_or(path)
}
