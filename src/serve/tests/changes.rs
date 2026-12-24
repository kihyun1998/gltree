use super::*;

fn asked(app: &App, method: &str, path: &str, query: Option<&str>, sent: Value) -> (Status, Value) {
    let r = app.handle(&Request {
        query,
        body: sent.to_string().as_bytes(),
        ..get(method, path)
    });
    (r.status, body(&r))
}

fn add(app: &App, sent: Value) -> (Status, Value) {
    asked(app, "POST", "/api/repos", None, sent)
}

fn remove(app: &App, name: &str) -> (Status, Value) {
    asked(
        app,
        "DELETE",
        "/api/repos",
        Some(&format!("repo={name}")),
        Value::Null,
    )
}

fn names(v: &Value) -> Vec<&str> {
    v["repos"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| r["name"].as_str().unwrap())
        .collect()
}

fn held(keeper: &FakeKeeper, name: &str, open: Open) {
    let mut trackers = keeper.trackers.lock().unwrap();
    trackers.insert(clone_path(name), open);
}

#[test]
fn a_repo_added_to_the_list_while_serving_is_shown_and_read_and_the_others_are_not_read_again() {
    let keeper = keeping(&[("app", items)]);
    let (app_open, app_opens) = counting(items);
    let (web_open, web_opens) = counting(web_items);
    held(&keeper, "app", app_open);
    held(&keeper, "web", web_open);
    let a = App::of_registered(Arc::clone(&keeper) as _, 7420);
    assert_eq!(names(&read_repos(&a)), ["app"]);
    let web = listed_as("web", &clone_path("web"));
    keeper.listed.lock().unwrap().push(web);
    let v = read_repos(&a);
    assert_eq!(names(&v), ["app", "web"]);
    assert_eq!(v["repos"][1]["open"], 2);
    assert_eq!((opened(&app_opens), opened(&web_opens)), (1, 1));
    let said = keeper.said.lock().unwrap().join("\n");
    assert!(
        said.contains("reading 1 registered repo: web") && said.contains("web: read 2 families"),
        "{said}"
    );
}

#[test]
fn a_call_naming_a_repo_just_added_or_removed_answers_by_the_list_as_it_is_now() {
    let keeper = keeping(&[("app", items)]);
    let a = App::of_registered(Arc::clone(&keeper) as _, 7420);
    a.sync();
    let web = listed_as("web", &clone_path("web"));
    *keeper.listed.lock().unwrap() = vec![web];
    let status = |query| a.handle(&asking("GET", "/api/families", query)).status;
    assert_eq!(status("repo=web"), Status::Ok);
    assert_eq!(status("repo=app"), Status::NotFound);
}

#[test]
fn a_name_given_to_another_clone_is_another_repo_with_nothing_kept_of_the_one_before() {
    let keeper = keeping(&[("app", items), ("web", web_items)]);
    let a = App::of_registered(Arc::clone(&keeper) as _, 7420);
    read_repos(&a);
    *keeper.listed.lock().unwrap() = vec![listed_as("app", &clone_path("web"))];
    read_repos(&a);
    let v = body(&a.handle(&asking("GET", "/api/families", "repo=app")));
    assert_eq!(numbers(&v), [5, 7]);
}

#[test]
fn a_repo_removed_while_it_is_read_goes_and_the_read_ends_unseen() {
    let keeper = keeping(&[("app", items), ("web", web_items)]);
    let gate = Arc::new(Gate::default());
    let (shut, open) = (Arc::clone(&gate), holding(items));
    let open: Open = Box::new(move || {
        shut.pass();
        open()
    });
    held(&keeper, "app", open);
    let a = App::of_registered(Arc::clone(&keeper) as _, 7420);
    a.sync();
    let (status, v) = remove(&a, "app");
    assert_eq!((status, names(&v)), (Status::Ok, vec!["web"]));
    gate.set(true);
    until("the read's end", || {
        let said = keeper.said.lock().unwrap();
        said.iter()
            .any(|l| l.starts_with("app: read"))
            .then_some(())
    });
    assert_eq!(names(&read_repos(&a)), ["web"]);
}

#[test]
fn a_list_broken_while_serving_keeps_the_repos_shown_and_says_why() {
    let keeper = keeping(&[("app", items)]);
    let a = App::of_registered(Arc::clone(&keeper) as _, 7420);
    read_repos(&a);
    *keeper.broken.lock().unwrap() = Some("the repo list is malformed".into());
    let v = body(&a.handle(&get("GET", "/api/repos")));
    assert_eq!(
        (names(&v), &v["error"]),
        (vec!["app"], &json!("the repo list is malformed"))
    );
    let f = body(&a.handle(&asking("GET", "/api/families", "repo=app")));
    assert_eq!(numbers(&f), [1, 3]);
    let (status, v) = add(&a, json!({"path": clone_path("web")}));
    assert_eq!(
        (status, &v["error"]),
        (Status::Conflict, &json!("the repo list is malformed"))
    );
    *keeper.broken.lock().unwrap() = None;
    let v = body(&a.handle(&get("GET", "/api/repos")));
    assert_eq!((names(&v), &v["error"]), (vec!["app"], &Value::Null));
}

#[test]
fn a_repo_is_added_by_its_path_with_or_without_a_name_and_a_refusal_says_why() {
    let keeper = keeping(&[("app", items)]);
    let a = App::of_registered(Arc::clone(&keeper) as _, 7420);
    let web = clone_path("web");
    let (status, v) = add(&a, json!({"path": web, "name": " site "}));
    assert_eq!((status, names(&v)), (Status::Ok, vec!["app", "site"]));
    assert_eq!(v["repos"][1]["path"], json!(web));
    let quoted = format!(" \"{}\" ", clone_path("docs").display());
    let (status, v) = add(&a, json!({"path": quoted, "name": ""}));
    assert_eq!(
        (status, names(&v)),
        (Status::Ok, vec!["app", "site", "unnamed"])
    );
    assert_eq!(v["repos"][2]["path"], json!(clone_path("docs")));
    for (sent, status, says) in [
        (
            json!({"path": web, "name": "app"}),
            Status::Conflict,
            "`app` is taken",
        ),
        (
            json!({"path": "../web"}),
            Status::Conflict,
            "`../web` is not an absolute path",
        ),
        (
            json!({"path": " \"\" "}),
            Status::BadRequest,
            "give the path of a clone",
        ),
        (json!({"name": "x"}), Status::BadRequest, "path"),
        (json!({"path": web, "nam": "x"}), Status::BadRequest, "nam"),
    ] {
        let (got, v) = add(&a, sent.clone());
        assert_eq!(got, status, "{sent}");
        assert!(v["error"].as_str().unwrap().contains(says), "{sent}: {v}");
    }
    assert_eq!(keeper.listed.lock().unwrap().len(), 3);
}

#[test]
fn a_repo_is_removed_by_its_name_and_one_unknown_or_unnamed_is_refused() {
    let keeper = keeping(&[("app", items), ("web", web_items)]);
    let a = App::of_registered(Arc::clone(&keeper) as _, 7420);
    let (status, v) = remove(&a, "app");
    assert_eq!((status, names(&v)), (Status::Ok, vec!["web"]));
    assert_eq!(remove(&a, "app").0, Status::Conflict);
    let r = a.handle(&get("DELETE", "/api/repos"));
    assert_eq!(r.status, Status::BadRequest);
    let r = a.handle(&asking("DELETE", "/api/repos", "repo=web&repo=web"));
    assert_eq!(r.status, Status::BadRequest);
    assert_eq!(names(&body(&a.handle(&get("GET", "/api/repos")))), ["web"]);
}

fn started_in_a_clone() -> Arc<FakeKeeper> {
    let path = clone_path("here");
    let keeper = FakeKeeper {
        here: Some(listed_as("here", &path)),
        ..FakeKeeper::default()
    };
    held(&keeper, "here", holding(items));
    held(&keeper, "web", holding(web_items));
    Arc::new(keeper)
}

#[test]
fn the_first_repo_registered_takes_the_place_of_the_clone_which_joins_it_when_asked() {
    for (too, shown) in [(false, vec!["web"]), (true, vec!["here", "web"])] {
        let keeper = started_in_a_clone();
        let a = App::of_clone(holding(items), RepoConfig::defaults(), keeper, 7420);
        let v = body(&a.handle(&get("GET", "/api/repos")));
        assert_eq!(
            (&v["showing"], &v["clone"]),
            (
                &json!("clone"),
                &json!({"name": "here", "path": clone_path("here")})
            )
        );
        refreshed(&a);
        let sent = json!({"path": clone_path("web"), "name": "web", "clone_too": too});
        let (status, v) = add(&a, sent);
        assert_eq!((status, names(&v)), (Status::Ok, shown));
        assert_eq!(v["showing"], "registered");
        assert_eq!(
            a.handle(&get("GET", "/api/families")).status,
            Status::BadRequest
        );
    }
}

#[test]
fn when_the_last_repo_goes_the_clone_it_was_started_in_is_shown_and_read() {
    let keeper = started_in_a_clone();
    let web = listed_as("web", &clone_path("web"));
    keeper.listed.lock().unwrap().push(web);
    let a = App::of_registered(keeper, 7420);
    read_repos(&a);
    let (status, v) = remove(&a, "web");
    assert_eq!((status, &v["showing"]), (Status::Ok, &json!("clone")));
    let v = until("the clone read", || {
        let v = body(&a.handle(&get("GET", "/api/families")));
        (v["state"] == "ready").then_some(v)
    });
    assert_eq!((&v["repo"], numbers(&v)), (&Value::Null, vec![1, 3]));
}

#[test]
fn when_the_last_repo_goes_outside_a_clone_nothing_is_shown_until_one_is_added() {
    let keeper = keeping(&[("app", items)]);
    let a = App::of_registered(Arc::clone(&keeper) as _, 7420);
    let (status, v) = remove(&a, "app");
    assert_eq!(
        (status, &v["showing"], names(&v)),
        (Status::Ok, &json!("nothing"), vec![])
    );
    let r = a.handle(&get("GET", "/api/families"));
    assert_eq!(r.status, Status::NotFound);
    assert!(
        body(&r)["error"]
            .as_str()
            .unwrap()
            .contains("no repo is registered")
    );
    let (_, v) = add(&a, json!({"path": clone_path("app"), "name": "app"}));
    assert_eq!(
        (&v["showing"], names(&v)),
        (&json!("registered"), vec!["app"])
    );
}

#[test]
fn a_snapshot_leaves_the_list_out_whatever_it_holds() {
    let keeper = Arc::new(FakeKeeper {
        here: Some(listed_as("here", &clone_path("here"))),
        listed: Mutex::new(vec![listed_as("app", &clone_path("app"))]),
        broken: Mutex::new(Some("the repo list is malformed".into())),
        ..FakeKeeper::default()
    });
    let held = Arc::clone(&keeper);
    let a = App::of_snapshot(holding(items), RepoConfig::defaults(), keeper, 7420);
    let v = body(&a.handle(&get("GET", "/api/repos")));
    assert_eq!(
        v,
        json!({"version": JSON_VERSION, "showing": "snapshot", "clone": null, "read_at": null, "error": null,
            "repos": []})
    );
    *held.broken.lock().unwrap() = None;
    for (status, v) in [
        add(&a, json!({"path": clone_path("web")})),
        remove(&a, "app"),
    ] {
        assert_eq!(status, Status::Conflict);
        assert!(v["error"].as_str().unwrap().contains("--snapshot"), "{v}");
    }
    assert_eq!(held.listed.lock().unwrap().len(), 1);
}

#[test]
fn the_settings_start_as_decided_and_a_change_keeps_what_it_does_not_name() {
    let a = clone_app(holding(items));
    let v = body(&a.handle(&get("GET", "/api/settings")));
    assert_eq!(
        v,
        json!({"version": JSON_VERSION, "auto_refresh": true, "refresh_minutes": 60,
            "refresh_choices": [15, 30, 60, 180, 720], "theme": "system", "error": null})
    );
    let set = |sent| asked(&a, "POST", "/api/settings", None, sent);
    assert_eq!(set(json!({"refresh_minutes": 15})).0, Status::Ok);
    let (_, v) = set(json!({"auto_refresh": false, "theme": "dark"}));
    assert_eq!(
        (&v["auto_refresh"], &v["refresh_minutes"], &v["theme"]),
        (&json!(false), &json!(15), &json!("dark"))
    );
    for (sent, status, says) in [
        (json!({"refresh_minutes": 7}), Status::Conflict, "not 7"),
        (json!({"theme": "blue"}), Status::BadRequest, "blue"),
        (json!({"colour": "dark"}), Status::BadRequest, "colour"),
        (json!("dark"), Status::BadRequest, "cannot read"),
    ] {
        let (got, v) = set(sent.clone());
        assert_eq!(got, status, "{sent}");
        assert!(v["error"].as_str().unwrap().contains(says), "{sent}: {v}");
    }
    let after = body(&a.handle(&get("GET", "/api/settings")));
    assert_eq!(
        (&after["refresh_minutes"], &after["theme"]),
        (&json!(15), &json!("dark"))
    );
}

#[test]
fn settings_that_cannot_be_read_answer_the_defaults_and_say_why() {
    let keeper = Arc::new(FakeKeeper::default());
    *keeper.broken.lock().unwrap() = Some("the settings are malformed".into());
    let a = App::of_clone(holding(items), RepoConfig::defaults(), keeper, 7420);
    let v = body(&a.handle(&get("GET", "/api/settings")));
    assert_eq!(
        (&v["auto_refresh"], &v["error"]),
        (&json!(true), &json!("the settings are malformed"))
    );
    assert_eq!(a.handle(&get("GET", "/")).status, Status::Ok);
}

#[test]
fn the_page_carries_the_theme_chosen_and_none_for_the_systems() {
    let a = clone_app(holding(items));
    let html = || String::from_utf8(a.handle(&get("GET", "/")).body).unwrap();
    let opening = |html: &str| html.split('>').nth(1).unwrap().trim().to_string();
    assert_eq!(opening(&html()), "<html lang=\"en\"");
    for theme in ["dark", "light"] {
        asked(&a, "POST", "/api/settings", None, json!({ "theme": theme }));
        assert_eq!(
            opening(&html()),
            format!("<html lang=\"en\" data-theme=\"{theme}\"")
        );
    }
}

#[test]
fn a_change_from_another_origin_is_refused_and_changes_nothing() {
    let keeper = keeping(&[("app", items)]);
    let a = App::of_registered(Arc::clone(&keeper) as _, 7420);
    let new_repo = json!({"path": clone_path("web")}).to_string();
    let from = |origin: Option<&str>, method, path, query, sent: &str| {
        a.handle(&Request {
            origin,
            query,
            body: sent.as_bytes(),
            ..get(method, path)
        })
        .status
    };
    for origin in ["https://evil.example", "http://127.0.0.1:7421", "null"] {
        for (method, path, query, sent) in [
            ("POST", "/api/repos", None, new_repo.as_str()),
            ("DELETE", "/api/repos", Some("repo=app"), ""),
            ("POST", "/api/settings", None, "{\"theme\": \"dark\"}"),
        ] {
            assert_eq!(
                from(Some(origin), method, path, query, sent),
                Status::Forbidden,
                "{origin} {method} {path}"
            );
        }
    }
    assert_eq!(keeper.listed.lock().unwrap().len(), 1);
    assert_eq!(*keeper.settings.lock().unwrap(), Settings::default());
    let ours = Some("http://localhost:7420");
    let dark = "{\"theme\": \"dark\"}";
    assert_eq!(from(ours, "POST", "/api/settings", None, dark), Status::Ok);
}
