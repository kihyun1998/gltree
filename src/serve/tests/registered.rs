use super::*;

#[test]
fn an_item_answers_for_the_repo_it_names() {
    let (a, app_opens, web_opens) = two_repos();
    let r = a.handle(&asking("GET", "/api/item/6", "repo=web"));
    assert_eq!(
        (r.status, &body(&r)["title"]),
        (Status::Ok, &json!("web child"))
    );
    assert_eq!(
        a.handle(&asking("GET", "/api/item/6", "repo=app")).status,
        Status::NotFound
    );
    assert_eq!((opened(&app_opens), opened(&web_opens)), (1, 1));
    for (query, status) in [
        (None, Status::BadRequest),
        (Some("repo=nope"), Status::NotFound),
        (Some("repo=app&repo=web"), Status::BadRequest),
    ] {
        let r = a.handle(&Request {
            query,
            ..get("GET", "/api/item/1")
        });
        assert_eq!(r.status, status, "{query:?}");
    }
    let one = app(Arc::new(Mutex::new(items())));
    assert_eq!(
        one.handle(&asking("GET", "/api/item/1", "repo=app")).status,
        Status::NotFound
    );
}

#[test]
fn registered_repos_are_listed_in_order_and_a_refresh_reads_the_named_one_only() {
    let (a, app_opens, web_opens) = two_repos();
    let v = body(&a.handle(&get("GET", "/api/repos")));
    assert_eq!(
        v,
        json!({"version": JSON_VERSION, "showing": "registered", "clone": null, "read_at": null, "error": null, "repos": [
            {"name": "app", "path": clone_path("app"), "state": "reading", "error": null, "read_at": null, "families": null, "open": null},
            {"name": "web", "path": clone_path("web"), "state": "reading", "error": null, "read_at": null, "families": null, "open": null},
        ]})
    );
    let r = a.handle(&asking("POST", "/api/refresh", "repo=web"));
    assert_eq!(r.status, Status::Ok);
    let v = body(&r);
    assert_eq!(
        (&v["version"], &v["repo"], &v["state"]),
        (&json!(JSON_VERSION), &json!("web"), &json!("ready"))
    );
    assert_eq!(numbers(&v), [5, 7]);
    assert_eq!((opened(&app_opens), opened(&web_opens)), (0, 1));
    let v = body(&a.handle(&get("GET", "/api/repos")));
    let repos = v["repos"].as_array().unwrap();
    assert_eq!(
        (&repos[0]["name"], &repos[0]["state"], &repos[0]["open"]),
        (&json!("app"), &json!("reading"), &Value::Null)
    );
    assert_eq!(
        (
            &repos[1]["name"],
            &repos[1]["state"],
            &repos[1]["families"],
            &repos[1]["open"],
            &repos[1]["error"]
        ),
        (
            &json!("web"),
            &json!("ready"),
            &json!(2),
            &json!(2),
            &Value::Null
        )
    );
    assert!(repos[1]["read_at"].is_string(), "{v}");
    a.handle(&asking("POST", "/api/refresh", "repo=app"));
    let v = body(&a.handle(&get("GET", "/api/repos")));
    assert_eq!(
        (&v["repos"][0]["families"], &v["repos"][0]["open"]),
        (&json!(2), &json!(1))
    );
    assert_eq!((opened(&app_opens), opened(&web_opens)), (1, 1));
}

#[test]
fn each_endpoint_answers_for_the_repo_it_names() {
    let (a, _, _) = two_repos();
    a.handle(&asking("POST", "/api/refresh", "repo=app"));
    a.handle(&asking("POST", "/api/refresh", "repo=web"));
    let v = body(&a.handle(&asking("GET", "/api/families", "repo=web")));
    assert_eq!((&v["repo"], numbers(&v)), (&json!("web"), vec![5, 7]));
    let v = body(&a.handle(&asking("GET", "/api/families", "x=1&repo=app")));
    assert_eq!((&v["repo"], numbers(&v)), (&json!("app"), vec![1, 3]));
    let t = a.handle(&asking("GET", "/api/tree/5", "repo=web"));
    assert_eq!(t.status, Status::Ok);
    assert_eq!(body(&t)["roots"][0]["children"][0]["number"], 6);
    assert_eq!(
        a.handle(&asking("GET", "/api/tree/1", "repo=web")).status,
        Status::NotFound
    );
    assert_eq!(
        a.handle(&asking("GET", "/api/tree/1", "repo=app")).status,
        Status::Ok
    );
}

#[test]
fn a_registered_server_refuses_a_call_naming_no_repo_an_unknown_one_or_two() {
    let (a, app_opens, web_opens) = two_repos();
    for (method, path, query, status) in [
        ("GET", "/api/families", None, Status::BadRequest),
        ("POST", "/api/refresh", None, Status::BadRequest),
        ("GET", "/api/tree/1", None, Status::BadRequest),
        ("GET", "/api/families", Some("repo=nope"), Status::NotFound),
        ("GET", "/api/families", Some("repo="), Status::NotFound),
        (
            "GET",
            "/api/families",
            Some("repos=app"),
            Status::BadRequest,
        ),
        ("POST", "/api/refresh", Some("repo=nope"), Status::NotFound),
        ("GET", "/api/tree/1", Some("repo=nope"), Status::NotFound),
        (
            "GET",
            "/api/families",
            Some("repo=app&repo=web"),
            Status::BadRequest,
        ),
        (
            "POST",
            "/api/refresh",
            Some("repo=app&repo=app"),
            Status::BadRequest,
        ),
    ] {
        let r = a.handle(&Request {
            query,
            ..get(method, path)
        });
        assert_eq!(r.status, status, "{method} {path} {query:?}");
        assert!(body(&r)["error"].is_string(), "{method} {path} {query:?}");
    }
    assert_eq!((opened(&app_opens), opened(&web_opens)), (0, 0));
}

#[test]
fn the_clone_it_runs_in_lists_no_repos_and_refuses_a_repo_it_is_asked_for() {
    let a = clone_app(holding(items));
    assert_eq!(
        body(&a.handle(&get("GET", "/api/repos"))),
        json!({"version": JSON_VERSION, "showing": "clone", "clone": null, "read_at": null, "error": null, "repos": []})
    );
    for (method, path) in [
        ("GET", "/api/families"),
        ("POST", "/api/refresh"),
        ("GET", "/api/tree/1"),
    ] {
        assert_eq!(
            a.handle(&asking(method, path, "repo=app")).status,
            Status::NotFound,
            "{method} {path}"
        );
    }
    let v = body(&a.handle(&get("POST", "/api/refresh")));
    assert_eq!((&v["repo"], &v["state"]), (&Value::Null, &json!("ready")));
}

#[test]
fn a_repo_whose_tracker_did_not_open_fails_alone() {
    let keeper = keeping(&[("web", web_items)]);
    keeper
        .listed
        .lock()
        .unwrap()
        .insert(0, listed_as("app", Path::new("/gone")));
    let a = App::of_registered(keeper, 7420);
    let v = read_repos(&a);
    assert_eq!(
        (&v["repos"][0]["state"], &v["repos"][1]["state"]),
        (&json!("failed"), &json!("ready"))
    );
    assert!(
        v["repos"][0]["error"]
            .as_str()
            .unwrap()
            .contains("it is not there"),
        "{v}"
    );
    let f = body(&a.handle(&asking("GET", "/api/families", "repo=app")));
    assert_eq!((&f["state"], &f["tree"]), (&json!("failed"), &Value::Null));
}

fn badged(name: &str) -> RepoConfig {
    let mut config = RepoConfig::defaults();
    config.badges = vec![Badge {
        prefix: "reg::".into(),
        name: name.into(),
        ..Badge::default()
    }];
    config
}

fn configured(held: &Arc<Mutex<Result<RepoConfig, String>>>) -> App {
    let read = Arc::clone(held);
    let configure: Configure =
        Box::new(move || read.lock().unwrap().clone().map_err(Error::Refused));
    let (web, _) = counted("web", web_items);
    let app = Repo::at(
        Some("app".into()),
        clone_path("app"),
        holding(items),
        configure,
    );
    registered_app(vec![app, web])
}

fn version_axis(released: &[&str]) -> RepoConfig {
    let mut config = badged("Registration");
    config.badges[0].version = true;
    config.badges[0].released = released.iter().map(|r| r.to_string()).collect();
    config
}

#[test]
fn each_repo_groups_its_roots_by_its_own_config_and_a_refresh_by_the_config_it_reads() {
    let held = Arc::new(Mutex::new(Ok(version_axis(&[]))));
    let a = configured(&held);
    let r = body(&a.handle(&asking("POST", "/api/refresh", "repo=app")));
    assert_eq!(
        r["versions"],
        json!([
            {"value": "done", "roots": [1], "done": 0, "open": 1, "released": false, "dropped": false},
            {"value": null, "roots": [3], "done": 1, "open": 0, "released": false, "dropped": false},
        ])
    );
    let w = body(&a.handle(&asking("POST", "/api/refresh", "repo=web")));
    assert_eq!(
        (&w["state"], &w["versions"]),
        (&json!("ready"), &Value::Null)
    );
    *held.lock().unwrap() = Ok(version_axis(&["done"]));
    let r = body(&a.handle(&asking("POST", "/api/refresh", "repo=app")));
    assert_eq!(
        r["versions"],
        json!([
            {"value": null, "roots": [3], "done": 1, "open": 0, "released": false, "dropped": false},
            {"value": "done", "roots": [1], "done": 0, "open": 1, "released": true, "dropped": false},
        ])
    );
    *held.lock().unwrap() = Ok(badged("Registration"));
    let r = body(&a.handle(&asking("POST", "/api/refresh", "repo=app")));
    assert_eq!(r["versions"], Value::Null);
}

fn priority_axis(order: &[&str]) -> RepoConfig {
    let mut config = badged("Registration");
    config.badges[0].order = Some(order.iter().map(|v| v.to_string()).collect());
    config
}

#[test]
fn each_repo_orders_its_roots_by_its_own_priorities() {
    let a = configured(&Arc::new(Mutex::new(Ok(priority_axis(&["done"])))));
    let r = body(&a.handle(&asking("POST", "/api/refresh", "repo=app")));
    assert_eq!(
        r["priorities"],
        json!([{"value": "done", "roots": [1]}, {"value": null, "roots": [3]}])
    );
    let w = body(&a.handle(&asking("POST", "/api/refresh", "repo=web")));
    assert_eq!(
        (&w["state"], &w["priorities"]),
        (&json!("ready"), &Value::Null)
    );
}

fn badge_name(v: &Value) -> Value {
    v["badges"][0]["name"].clone()
}

#[test]
fn a_refresh_reads_the_config_with_the_tracker_and_the_badges_follow_it() {
    let held = Arc::new(Mutex::new(Ok(badged("Before"))));
    let a = configured(&held);
    let r = a.handle(&asking("POST", "/api/refresh", "repo=app"));
    assert_eq!(badge_name(&body(&r)), "Before");
    *held.lock().unwrap() = Ok(badged("After"));
    let f = body(&a.handle(&asking("GET", "/api/families", "repo=app")));
    assert_eq!(badge_name(&f), "Before");
    let r = a.handle(&asking("POST", "/api/refresh", "repo=app"));
    assert_eq!(
        (r.status, badge_name(&body(&r))),
        (Status::Ok, json!("After"))
    );
    let f = body(&a.handle(&asking("GET", "/api/families", "repo=app")));
    assert_eq!(badge_name(&f), "After");
}

#[test]
fn a_config_broken_while_serving_fails_that_repo_alone_and_keeps_its_last_read() {
    let held = Arc::new(Mutex::new(Ok(badged("Before"))));
    let a = configured(&held);
    a.handle(&asking("POST", "/api/refresh", "repo=app"));
    a.handle(&asking("POST", "/api/refresh", "repo=web"));
    let at = body(&a.handle(&asking("GET", "/api/families", "repo=app")))["read_at"].clone();
    *held.lock().unwrap() = Err("/clones/app/.gltree.toml: unknown field `root_lable`".into());
    let r = a.handle(&asking("POST", "/api/refresh", "repo=app"));
    assert_eq!(r.status, Status::BadGateway);
    assert!(
        body(&r)["error"]
            .as_str()
            .unwrap()
            .contains("/clones/app/.gltree.toml"),
        "{}",
        body(&r)
    );
    let f = body(&a.handle(&asking("GET", "/api/families", "repo=app")));
    assert_eq!(f["state"], "failed");
    assert!(f["error"].as_str().unwrap().contains("root_lable"), "{f}");
    assert_eq!(
        (numbers(&f), &f["read_at"], badge_name(&f)),
        (vec![1, 3], &at, json!("Before"))
    );
    let w = body(&a.handle(&asking("GET", "/api/families", "repo=web")));
    assert_eq!((&w["state"], numbers(&w)), (&json!("ready"), vec![5, 7]));
    *held.lock().unwrap() = Ok(badged("After"));
    let r = a.handle(&asking("POST", "/api/refresh", "repo=app"));
    assert_eq!(
        (r.status, &body(&r)["state"], badge_name(&body(&r))),
        (Status::Ok, &json!("ready"), json!("After"))
    );
}

#[test]
fn a_config_refused_at_the_first_read_takes_effect_on_the_refresh_after_the_fix() {
    let held = Arc::new(Mutex::new(Err("/clones/app/.gltree.toml: refused".into())));
    let a = configured(&held);
    let r = a.handle(&asking("POST", "/api/refresh", "repo=app"));
    assert_eq!(r.status, Status::BadGateway);
    let f = body(&a.handle(&asking("GET", "/api/families", "repo=app")));
    assert_eq!(
        (&f["state"], &f["tree"], &f["badges"]),
        (&json!("failed"), &Value::Null, &json!([]))
    );
    assert!(
        f["error"]
            .as_str()
            .unwrap()
            .contains("/clones/app/.gltree.toml"),
        "{f}"
    );
    *held.lock().unwrap() = Ok(badged("After"));
    let r = a.handle(&asking("POST", "/api/refresh", "repo=app"));
    assert_eq!(
        (r.status, numbers(&body(&r)), badge_name(&body(&r))),
        (Status::Ok, vec![1, 3], json!("After"))
    );
}
