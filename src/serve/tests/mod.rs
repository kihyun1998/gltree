use super::http::{Request, Response, Status};
use super::*;
use crate::adapters::config::Badge;
use crate::adapters::config::RepoConfig;
use crate::core::item::{Item, State};
use crate::tracker::fake::FakeTracker;
use crate::tracker::{Error, Tracker};
use serde_json::{Value, json};
use std::sync::{Arc, Mutex};
use std::time::Duration;

mod page;
mod page_state;
mod reads;
mod registered;
mod requests;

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
    }];
    let reads = Arc::clone(&held);
    let open: Open = Box::new(move || {
        Ok(Box::new(FakeTracker::new(reads.lock().unwrap().clone())) as Box<dyn Tracker + Send>)
    });
    App::new(open, false, config, 7420)
}

pub(super) fn get<'a>(method: &'a str, path: &'a str) -> Request<'a> {
    Request {
        method,
        path,
        query: None,
        host: Some("127.0.0.1:7420"),
        origin: None,
        site: None,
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

pub(super) fn counted(
    name: &str,
    made: fn() -> Vec<Item>,
) -> (Repo, Arc<std::sync::atomic::AtomicU32>) {
    let opens = Arc::new(std::sync::atomic::AtomicU32::new(0));
    let counted = Arc::clone(&opens);
    let open: Open = Box::new(move || {
        counted.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        Ok(Box::new(FakeTracker::new(made())) as Box<dyn Tracker + Send>)
    });
    let configure: Configure = Box::new(|| Ok(RepoConfig::defaults()));
    (Repo::named(name.into(), open, configure, false), opens)
}

pub(super) fn two_repos() -> (
    App,
    Arc<std::sync::atomic::AtomicU32>,
    Arc<std::sync::atomic::AtomicU32>,
) {
    let (app, app_opens) = counted("app", items);
    let (web, web_opens) = counted("web", web_items);
    (App::registered(vec![app, web], 7420), app_opens, web_opens)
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
