use super::app::App;
use super::http::{Request, Response, Status, error, method_not_allowed, ok};
use super::repo::Repo;
use crate::adapters::settings::Theme;
use crate::tracker::Error;
use serde_json::Value;
use std::sync::LazyLock;

const INDEX: &str = include_str!("page/index.html");
const STYLE_MARK: &str = "/* style.css */";
const SCRIPT_MARK: &str = "// script.js";
const THEME_MARK: &str = "<html lang=\"en\"";

const _: () = assert!(
    holds(INDEX, STYLE_MARK) && holds(INDEX, SCRIPT_MARK) && holds(INDEX, THEME_MARK),
    "page/index.html must keep its /* style.css */ and // script.js comments and its <html lang=\"en\""
);

const fn holds(text: &str, mark: &str) -> bool {
    let (text, mark) = (text.as_bytes(), mark.as_bytes());
    let mut at = 0;
    while at + mark.len() <= text.len() {
        let mut i = 0;
        while i < mark.len() && text[at + i] == mark[i] {
            i += 1;
        }
        if i == mark.len() {
            return true;
        }
        at += 1;
    }
    false
}

static PAGE: LazyLock<String> = LazyLock::new(|| {
    INDEX
        .replacen(STYLE_MARK, include_str!("page/style.css"), 1)
        .replacen(SCRIPT_MARK, SCRIPT, 1)
});

fn page(theme: Theme) -> Response {
    let html = match theme {
        Theme::System => PAGE.clone(),
        Theme::Light => PAGE.replacen(THEME_MARK, "<html lang=\"en\" data-theme=\"light\"", 1),
        Theme::Dark => PAGE.replacen(THEME_MARK, "<html lang=\"en\" data-theme=\"dark\"", 1),
    };
    Response {
        status: Status::Ok,
        content_type: "text/html; charset=utf-8",
        body: html.into_bytes(),
        allow: None,
    }
}

const SCRIPT: &str = concat!(
    include_str!("page/script/state.js"),
    include_str!("page/script/common.js"),
    include_str!("page/script/focus.js"),
    include_str!("page/script/list.js"),
    include_str!("page/script/tree.js"),
    include_str!("page/script/relations.js"),
    include_str!("page/script/detail.js"),
    include_str!("page/script/issue.js"),
    include_str!("page/script/search.js"),
    include_str!("page/script/tabs.js"),
    include_str!("page/script/reads.js"),
    include_str!("page/script/settings.js"),
    include_str!("page/script/watch.js"),
    include_str!("page/script/main.js"),
);

type ReadOne = fn(&Repo, u64) -> Result<Value, Error>;

impl App {
    pub(super) fn handle(&self, req: &Request) -> Response {
        if !req.host.is_some_and(|h| self.ours(h)) {
            return error(
                Status::Forbidden,
                "this server answers only to 127.0.0.1 and localhost",
            );
        }
        let from_us = req.origin.is_none_or(|o| {
            o.strip_prefix("http://")
                .is_some_and(|authority| self.ours(authority))
        });
        let ours_site = req.site.is_none_or(|s| s == "same-origin" || s == "none");
        if req.path.starts_with("/api/") && !ours_site {
            return error(
                Status::Forbidden,
                "the API answers only this server's own page",
            );
        }
        let get = req.method == "GET" || req.method == "HEAD";
        let post = req.method == "POST";
        if req.path.starts_with("/api/") && !get && !from_us {
            return error(
                Status::Forbidden,
                "a refresh or a change is taken only from this server's own page",
            );
        }
        const READ: &str = "GET, HEAD";
        let on = |answer: &dyn Fn(&Repo) -> Response| match self.repo(req.query) {
            Ok(repo) => answer(&repo),
            Err(refused) => refused,
        };
        match req.path {
            "/" if get => page(self.theme()),
            "/api/repos" if get => ok(&self.repos_json()),
            "/api/repos" if post => self.register(req.body),
            "/api/repos" if req.method == "DELETE" => self.unregister(req.query),
            "/api/settings" if get => ok(&self.settings_json()),
            "/api/settings" if post => self.change_settings(req.body),
            "/api/families" if get => on(&|r| ok(&r.families())),
            "/api/refresh" if post => on(&|r| match r.refresh() {
                Ok(v) => ok(&v),
                Err(e) => error(Status::BadGateway, &e.to_string()),
            }),
            "/" | "/api/families" => method_not_allowed(READ),
            "/api/repos" => method_not_allowed("GET, HEAD, POST, DELETE"),
            "/api/settings" => method_not_allowed("GET, HEAD, POST"),
            "/api/refresh" => method_not_allowed("POST"),
            path => {
                let (n, read): (&str, ReadOne) = if let Some(n) = path.strip_prefix("/api/tree/") {
                    (n, Repo::tree_of)
                } else if let Some(n) = path.strip_prefix("/api/item/") {
                    (n, Repo::item_of)
                } else {
                    return error(Status::NotFound, "no such page");
                };
                if !get {
                    return method_not_allowed(READ);
                }
                match n.parse() {
                    Err(_) => error(Status::NotFound, "not an item number"),
                    Ok(n) => on(&|r| match read(r, n) {
                        Ok(v) => ok(&v),
                        Err(e @ Error::NotFound(_)) => error(Status::NotFound, &e.to_string()),
                        Err(e) => error(Status::BadGateway, &e.to_string()),
                    }),
                }
            }
        }
    }
}
