use super::*;

#[test]
fn another_host_is_refused_before_anything_is_read() {
    let a = app(Arc::new(Mutex::new(items())));
    refreshed(&a);
    for host in [
        None,
        Some("evil.example:7420"),
        Some("127.0.0.1:7421"),
        Some("127.0.0.1"),
    ] {
        let r = a.handle(&Request {
            host,
            ..get("GET", "/api/families")
        });
        assert_eq!(r.status.code(), 403, "{host:?}");
    }
    let r = a.handle(&Request {
        host: Some("localhost:7420"),
        ..get("GET", "/api/families")
    });
    assert_eq!(r.status.code(), 200);
}

#[test]
fn a_refresh_from_another_origin_is_refused_and_reads_nothing() {
    let held = Arc::new(Mutex::new(items()));
    let a = app(Arc::clone(&held));
    refreshed(&a);
    held.lock()
        .unwrap()
        .push(Item::new(9, State::Open, "new", ""));
    let r = a.handle(&Request {
        origin: Some("https://evil.example"),
        ..get("POST", "/api/refresh")
    });
    assert_eq!(r.status.code(), 403);
    assert_eq!(
        numbers(&body(&a.handle(&get("GET", "/api/families")))),
        [1, 3]
    );
    let r = a.handle(&Request {
        origin: Some("http://127.0.0.1:7420"),
        ..get("POST", "/api/refresh")
    });
    assert_eq!(r.status.code(), 200);
}

#[test]
fn the_page_is_html_and_fetches_nothing_from_outside() {
    let r = app(Arc::new(Mutex::new(items()))).handle(&get("GET", "/"));
    assert_eq!(
        (r.status.code(), r.content_type),
        (200, "text/html; charset=utf-8")
    );
    let page = String::from_utf8(r.body).unwrap();
    assert!(page.starts_with("<!doctype html>"));
    assert!(!page.contains("://"), "the page names an outside address");
}

#[test]
fn a_wrong_method_is_405_and_an_unknown_path_404() {
    let a = app(Arc::new(Mutex::new(items())));
    for (method, path, status) in [
        ("POST", "/", 405),
        ("GET", "/api/refresh", 405),
        ("DELETE", "/api/families", 405),
        ("PUT", "/api/repos", 405),
        ("DELETE", "/api/settings", 405),
        ("POST", "/api/tree/1", 405),
        ("GET", "/api/other", 404),
        ("GET", "/index.html", 404),
    ] {
        assert_eq!(
            a.handle(&get(method, path)).status.code(),
            status,
            "{method} {path}"
        );
    }
}

#[test]
fn on_port_80_a_host_without_a_port_is_ours_and_case_does_not_matter() {
    let open: Open = Box::new(|| Err(Error::unreadable("the tracker", "unused")));
    let a = App {
        port: 80,
        ..clone_app(open)
    };
    for host in ["127.0.0.1", "localhost", "127.0.0.1:80", "LOCALHOST"] {
        let r = a.handle(&Request {
            host: Some(host),
            ..get("GET", "/")
        });
        assert_eq!(r.status, Status::Ok, "{host}");
    }
    let b = app(Arc::new(Mutex::new(items())));
    let r = b.handle(&Request {
        host: Some("LocalHost:7420"),
        ..get("GET", "/")
    });
    assert_eq!(r.status, Status::Ok);
}

#[test]
fn a_cross_site_call_to_the_api_is_refused_before_anything_is_read_but_the_page_opens() {
    let open: Open = Box::new(|| panic!("read on a cross-site call"));
    let a = clone_app(open);
    for site in ["cross-site", "same-site"] {
        for (method, path) in [
            ("GET", "/api/tree/1"),
            ("GET", "/api/item/1"),
            ("GET", "/api/families"),
            ("GET", "/api/repos"),
            ("POST", "/api/refresh"),
            ("GET", "/api/settings"),
            ("POST", "/api/settings"),
            ("POST", "/api/repos"),
            ("DELETE", "/api/repos"),
        ] {
            let r = a.handle(&Request {
                site: Some(site),
                ..get(method, path)
            });
            assert_eq!(r.status, Status::Forbidden, "{site} {method} {path}");
        }
    }
    let r = a.handle(&Request {
        site: Some("cross-site"),
        ..get("GET", "/")
    });
    assert_eq!(r.status, Status::Ok);
    let r = a.handle(&Request {
        site: Some("same-origin"),
        ..get("GET", "/api/families")
    });
    assert_eq!(r.status, Status::Ok);
}

#[test]
fn a_405_names_the_allowed_methods_and_head_answers_like_get() {
    let a = app(Arc::new(Mutex::new(items())));
    refreshed(&a);
    for (method, path, allow) in [
        ("POST", "/", "GET, HEAD"),
        ("GET", "/api/refresh", "POST"),
        ("POST", "/api/tree/1", "GET, HEAD"),
        ("POST", "/api/item/1", "GET, HEAD"),
        ("PUT", "/api/repos", "GET, HEAD, POST, DELETE"),
        ("PUT", "/api/settings", "GET, HEAD, POST"),
    ] {
        let r = a.handle(&get(method, path));
        assert_eq!(
            (r.status, r.allow),
            (Status::MethodNotAllowed, Some(allow)),
            "{method} {path}"
        );
    }
    for path in ["/", "/api/families", "/api/tree/1", "/api/item/1"] {
        assert_eq!(a.handle(&get("HEAD", path)).status, Status::Ok, "{path}");
    }
    assert_eq!(a.handle(&get("GET", "/")).allow, None);
}
