use super::app::Shown;
use super::http::{Request, Response, Status};
use super::repo::{Configure, Repo};
use super::*;
use crate::adapters::config::Badge;
use crate::adapters::config::RepoConfig;
use crate::adapters::repos;
use crate::adapters::settings::{Change, Settings};
use crate::core::item::{Item, State};
use crate::tracker::fake::FakeTracker;
use crate::tracker::{Error, Tracker};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

mod changes;
mod page;
mod page_state;
mod reads;
mod registered;
mod requests;

#[derive(Default)]
pub(super) struct FakeKeeper {
    pub(super) listed: Mutex<Vec<repos::Repo>>,
    pub(super) broken: Mutex<Option<String>>,
    pub(super) here: Option<repos::Repo>,
    pub(super) trackers: Mutex<HashMap<PathBuf, Open>>,
    pub(super) settings: Mutex<Settings>,
    pub(super) said: Mutex<Vec<String>>,
}

impl FakeKeeper {
    fn whole(&self) -> Result<(), Error> {
        match &*self.broken.lock().unwrap() {
            Some(why) => Err(Error::Refused(why.clone())),
            None => Ok(()),
        }
    }
}

impl Keeper for FakeKeeper {
    fn registered(&self) -> Result<Vec<repos::Repo>, Error> {
        self.whole()?;
        Ok(self.listed.lock().unwrap().clone())
    }

    fn register(&self, path: &Path, name: Option<&str>, clone_too: bool) -> Result<(), Error> {
        self.whole()?;
        let mut listed = self.listed.lock().unwrap();
        let name = name.unwrap_or("unnamed");
        if listed.iter().any(|r| r.name == name) {
            return Err(Error::Refused(format!("`{name}` is taken")));
        }
        if clone_too {
            listed.extend(self.here.clone());
        }
        listed.push(listed_as(name, path));
        Ok(())
    }

    fn unregister(&self, name: &str) -> Result<(), Error> {
        self.whole()?;
        let mut listed = self.listed.lock().unwrap();
        let before = listed.len();
        listed.retain(|r| r.name != name);
        if listed.len() == before {
            return Err(Error::Refused(format!("`{name}` is not registered")));
        }
        Ok(())
    }

    fn clone_here(&self) -> Option<repos::Repo> {
        self.here.clone()
    }

    fn open(&self, path: &Path) -> Result<Box<dyn Tracker + Send>, Error> {
        match self.trackers.lock().unwrap().get(path) {
            Some(open) => open(),
            None => Err(Error::unreadable(
                format!("the clone {}", path.display()),
                "it is not there",
            )),
        }
    }

    fn config(&self, _: &Path) -> Result<RepoConfig, Error> {
        Ok(RepoConfig::defaults())
    }

    fn settings(&self) -> Result<Settings, Error> {
        self.whole()?;
        Ok(self.settings.lock().unwrap().clone())
    }

    fn change_settings(&self, change: &Change) -> Result<Settings, Error> {
        self.whole()?;
        let mut settings = self.settings.lock().unwrap();
        *settings = settings.with(change)?;
        Ok(settings.clone())
    }

    fn say(&self, line: &str) {
        self.said.lock().unwrap().push(line.into());
    }
}

pub(super) fn listed_as(name: &str, path: &Path) -> repos::Repo {
    repos::Repo {
        name: name.into(),
        path: path.into(),
    }
}

pub(super) fn holding(made: Made) -> Open {
    Box::new(move || Ok(Box::new(FakeTracker::new(made())) as Box<dyn Tracker + Send>))
}

pub(super) fn clone_app(open: Open) -> App {
    App::of_clone(
        open,
        RepoConfig::defaults(),
        Arc::new(FakeKeeper::default()),
        7420,
    )
}

pub(super) fn registered_app(shown: Vec<Repo>) -> App {
    let listed = shown
        .iter()
        .map(|r| listed_as(r.name.as_deref().unwrap(), r.path.as_deref().unwrap()))
        .collect();
    let keeper = FakeKeeper {
        listed: Mutex::new(listed),
        ..FakeKeeper::default()
    };
    App {
        shown: Mutex::new(Shown::Registered(shown.into_iter().map(Arc::new).collect())),
        ..App::of_registered(Arc::new(keeper), 7420)
    }
}

pub(super) type Made = fn() -> Vec<Item>;

pub(super) fn keeping(repos: &[(&str, Made)]) -> Arc<FakeKeeper> {
    let keeper = Arc::new(FakeKeeper::default());
    for (name, made) in repos {
        let path = clone_path(name);
        keeper.listed.lock().unwrap().push(listed_as(name, &path));
        keeper.trackers.lock().unwrap().insert(path, holding(*made));
    }
    keeper
}

pub(super) fn clone_path(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join(name)
}

pub(super) fn until<T>(what: &str, mut seen: impl FnMut() -> Option<T>) -> T {
    let start = std::time::Instant::now();
    loop {
        if let Some(seen) = seen() {
            return seen;
        }
        assert!(start.elapsed() < Duration::from_secs(10), "never: {what}");
        std::thread::sleep(Duration::from_millis(5));
    }
}

#[derive(Default)]
pub(super) struct Gate {
    open: Mutex<bool>,
    moved: std::sync::Condvar,
}

impl Gate {
    pub(super) fn set(&self, open: bool) {
        *self.open.lock().unwrap() = open;
        self.moved.notify_all();
    }

    pub(super) fn pass(&self) {
        let mut open = self.open.lock().unwrap();
        while !*open {
            open = self.moved.wait(open).unwrap();
        }
    }
}

pub(super) fn read_repos(app: &App) -> Value {
    until("every repo read", || {
        let v = body(&app.handle(&get("GET", "/api/repos")));
        let read = |r: &Value| r["state"] != "reading";
        v["repos"].as_array().unwrap().iter().all(read).then_some(v)
    })
}

pub(super) fn refreshed(app: &App) -> Value {
    let r = app.handle(&get("POST", "/api/refresh"));
    assert_eq!(r.status, Status::Ok);
    body(&r)
}

pub(super) fn items() -> Vec<Item> {
    let mut root = Item::new(1, State::Open, "root", "+++\nchildren = [2]\n+++\n");
    root.labels = vec!["SPEC".into(), "reg::done".into()];
    root.links = Some(vec![2]);
    let mut child = Item::new(2, State::Closed, "child", "+++\nparent = 1\n+++\n");
    child.links = Some(vec![1]);
    let finished = Item::new(3, State::Closed, "finished", "");
    vec![root, child, finished]
}

pub(super) fn app(held: Arc<Mutex<Vec<Item>>>) -> App {
    let mut config = RepoConfig::defaults();
    config.badges = vec![Badge {
        prefix: "reg::".into(),
        name: "Registration".into(),
        extra: None,
        missing: Some("undecided".into()),
        version: false,
        released: vec![],
        dropped: vec![],
    }];
    let reads = Arc::clone(&held);
    let open: Open = Box::new(move || {
        Ok(Box::new(FakeTracker::new(reads.lock().unwrap().clone())) as Box<dyn Tracker + Send>)
    });
    App::of_snapshot(open, config, Arc::new(FakeKeeper::default()), 7420)
}

pub(super) fn get<'a>(method: &'a str, path: &'a str) -> Request<'a> {
    Request {
        method,
        path,
        query: None,
        host: Some("127.0.0.1:7420"),
        origin: None,
        site: None,
        body: b"",
    }
}

pub(super) fn body(r: &Response) -> Value {
    serde_json::from_slice(&r.body).unwrap()
}

pub(super) fn numbers(v: &Value) -> Vec<u64> {
    v["tree"]["roots"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| r["number"].as_u64().unwrap())
        .collect()
}

pub(super) fn web_items() -> Vec<Item> {
    let mut root = Item::new(5, State::Open, "web root", "+++\nchildren = [6]\n+++\n");
    root.links = Some(vec![6]);
    let mut child = Item::new(6, State::Open, "web child", "+++\nparent = 5\n+++\n");
    child.links = Some(vec![5]);
    vec![root, child, Item::new(7, State::Closed, "web done", "")]
}

pub(super) fn counting(made: Made) -> (Open, Arc<std::sync::atomic::AtomicU32>) {
    let opens = Arc::new(std::sync::atomic::AtomicU32::new(0));
    let (counted, open) = (Arc::clone(&opens), holding(made));
    let open: Open = Box::new(move || {
        counted.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        open()
    });
    (open, opens)
}

pub(super) fn counted(name: &str, made: Made) -> (Repo, Arc<std::sync::atomic::AtomicU32>) {
    let (open, opens) = counting(made);
    let configure: Configure = Box::new(|| Ok(RepoConfig::defaults()));
    let path = clone_path(name);
    (Repo::at(Some(name.into()), path, open, configure), opens)
}

pub(super) fn two_repos() -> (
    App,
    Arc<std::sync::atomic::AtomicU32>,
    Arc<std::sync::atomic::AtomicU32>,
) {
    let (app, app_opens) = counted("app", items);
    let (web, web_opens) = counted("web", web_items);
    (registered_app(vec![app, web]), app_opens, web_opens)
}

pub(super) fn asking<'a>(method: &'a str, path: &'a str, query: &'a str) -> Request<'a> {
    Request {
        query: Some(query),
        ..get(method, path)
    }
}

pub(super) fn opened(n: &Arc<std::sync::atomic::AtomicU32>) -> u32 {
    n.load(std::sync::atomic::Ordering::SeqCst)
}
