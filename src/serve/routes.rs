use super::app::App;
use super::http::{Request, Response, Status, error, method_not_allowed, ok};
use super::repo::Repo;
use crate::tracker::Error;
use serde_json::Value;

const PAGE: &str = include_str!("page.html");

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
        const READ: &str = "GET, HEAD";
        let on = |answer: &dyn Fn(&Repo) -> Response| match self.repo(req.query) {
            Ok(repo) => answer(repo),
            Err(refused) => refused,
        };
        match req.path {
            "/" if get => Response {
                status: Status::Ok,
                content_type: "text/html; charset=utf-8",
                body: PAGE.as_bytes().to_vec(),
                allow: None,
            },
            "/api/repos" if get => ok(&self.repos_json()),
            "/api/families" if get => on(&|r| ok(&r.families())),
            "/api/refresh" if post && !from_us => error(
                Status::Forbidden,
                "a refresh is taken only from this server's own page",
            ),
            "/api/refresh" if post => on(&|r| match r.refresh() {
                Ok(v) => ok(&v),
                Err(e) => error(Status::BadGateway, &e.to_string()),
            }),
            "/" | "/api/repos" | "/api/families" => method_not_allowed(READ),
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
