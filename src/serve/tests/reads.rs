use super::*;

#[test]
fn families_carry_every_family_the_read_time_and_the_badges() {
    let a = app(Arc::new(Mutex::new(items())));
    refreshed(&a);
    let r = a.handle(&get("GET", "/api/families"));
    assert_eq!((r.status.code(), r.content_type), (200, "application/json"));
    let v = body(&r);
    assert_eq!(
        (&v["version"], &v["state"]),
        (&json!(JSON_VERSION), &json!("ready"))
    );
    assert_eq!(v["tree"]["version"], 5);
    assert_eq!(numbers(&v), [1, 3]);
    assert_eq!(
        v["tree"]["roots"][0]["labels"],
        json!(["SPEC", "reg::done"])
    );
    assert_eq!(
        v["badges"],
        json!([{"prefix": "reg::", "name": "Registration", "extra": null, "missing": "undecided"}])
    );
    let at = v["read_at"].as_str().unwrap();
    assert!(
        at.len() == 20 && at.ends_with('Z') && at.as_bytes()[10] == b'T',
        "{at}"
    );
}

#[test]
fn families_are_the_last_read_until_a_refresh_reads_again() {
    let held = Arc::new(Mutex::new(items()));
    let a = app(Arc::clone(&held));
    refreshed(&a);
    held.lock()
        .unwrap()
        .push(Item::new(9, State::Open, "new", ""));
    assert_eq!(
        numbers(&body(&a.handle(&get("GET", "/api/families")))),
        [1, 3]
    );
    let r = a.handle(&get("POST", "/api/refresh"));
    assert_eq!(r.status.code(), 200);
    assert_eq!(numbers(&body(&r)), [1, 3, 9]);
    assert_eq!(
        numbers(&body(&a.handle(&get("GET", "/api/families")))),
        [1, 3, 9]
    );
}

fn rendered_items() -> Vec<Item> {
    let mut all = items();
    let child = &mut all[1];
    child.url = Some("https://gitlab.example.com/team/app/-/issues/2".into());
    child.labels = vec!["bug".into()];
    child.desc_html = Some("<p>child body</p>".into());
    child.comments = Some(vec![
        crate::core::item::Comment {
            author: Some("mina".into()),
            created_at: "2026-01-01T00:00:00Z".into(),
            body: "first".into(),
            internal: false,
            body_html: Some("<p>first</p>".into()),
        },
        crate::core::item::Comment {
            author: None,
            created_at: "2026-01-02T00:00:00Z".into(),
            body: "second".into(),
            internal: true,
            body_html: None,
        },
    ]);
    all
}

#[test]
fn an_item_is_read_fresh_with_its_html_and_comments_and_an_unknown_number_is_404() {
    let held = Arc::new(Mutex::new(rendered_items()));
    let a = app(Arc::clone(&held));
    let r = a.handle(&get("GET", "/api/item/2"));
    assert_eq!((r.status, r.content_type), (Status::Ok, "application/json"));
    assert_eq!(
        body(&r),
        json!({
            "version": JSON_VERSION, "number": 2, "title": "child", "state": "closed",
            "labels": ["bug"], "url": "https://gitlab.example.com/team/app/-/issues/2",
            "body": "+++\nparent = 1\n+++\n", "body_html": "<p>child body</p>",
            "comments": [
                {"author": "mina", "created_at": "2026-01-01T00:00:00Z", "internal": false,
                 "body": "first", "body_html": "<p>first</p>"},
                {"author": null, "created_at": "2026-01-02T00:00:00Z", "internal": true,
                 "body": "second", "body_html": null},
            ],
        })
    );
    held.lock().unwrap()[1].title = "renamed".into();
    assert_eq!(
        body(&a.handle(&get("GET", "/api/item/2")))["title"],
        "renamed"
    );
    for path in ["/api/item/42", "/api/item/x", "/api/item/"] {
        let r = a.handle(&get("GET", path));
        assert_eq!(r.status, Status::NotFound, "{path}");
        assert!(body(&r)["error"].is_string(), "{path}");
    }
}

#[test]
fn an_item_from_a_source_with_no_html_has_null_html_and_unrecorded_comments_are_null() {
    let a = app(Arc::new(Mutex::new(items())));
    let v = body(&a.handle(&get("GET", "/api/item/1")));
    assert_eq!(
        (
            &v["number"],
            &v["body"],
            &v["body_html"],
            &v["comments"],
            &v["url"]
        ),
        (
            &json!(1),
            &json!("+++\nchildren = [2]\n+++\n"),
            &Value::Null,
            &Value::Null,
            &Value::Null
        )
    );
    assert!(v.as_object().unwrap().contains_key("body_html"), "{v}");
}

#[test]
fn a_tree_is_read_fresh_and_an_unknown_number_is_404() {
    let held = Arc::new(Mutex::new(items()));
    let a = app(Arc::clone(&held));
    held.lock().unwrap()[1].title = "renamed".into();
    let r = a.handle(&get("GET", "/api/tree/1"));
    assert_eq!(r.status.code(), 200);
    let v = body(&r);
    assert_eq!(v["version"], 5);
    assert_eq!(v["roots"][0]["children"][0]["title"], "renamed");
    for path in ["/api/tree/42", "/api/tree/x", "/api/tree/"] {
        let r = a.handle(&get("GET", path));
        assert_eq!(r.status.code(), 404, "{path}");
        assert!(body(&r)["error"].is_string(), "{path}");
    }
}

#[test]
fn with_no_repo_registered_the_list_says_when_the_tracker_shown_was_last_read() {
    let listed = |a: &App| body(&a.handle(&get("GET", "/api/repos")))["read_at"].clone();
    for a in [
        clone_app(holding(items)),
        app(Arc::new(Mutex::new(items()))),
    ] {
        assert_eq!(listed(&a), Value::Null);
        let read_at = refreshed(&a)["read_at"].clone();
        assert!(read_at.is_string());
        assert_eq!(listed(&a), read_at);
    }
    let (a, _, _) = two_repos();
    let r = a.handle(&asking("POST", "/api/refresh", "repo=app"));
    assert_eq!(r.status, Status::Ok);
    let v = body(&a.handle(&get("GET", "/api/repos")));
    assert!(v["repos"][0]["read_at"].is_string(), "{v}");
    assert_eq!(v.get("read_at"), Some(&Value::Null), "{v}");
}

#[test]
fn a_failed_read_is_a_502_with_the_reason() {
    let open: Open = Box::new(|| Err(Error::unreadable("the glab login", "no login for host")));
    let a = clone_app(open);
    for (method, path) in [
        ("POST", "/api/refresh"),
        ("GET", "/api/tree/1"),
        ("GET", "/api/item/1"),
    ] {
        let r = a.handle(&get(method, path));
        assert_eq!(r.status.code(), 502);
        assert!(
            body(&r)["error"]
                .as_str()
                .unwrap()
                .contains("no login for host")
        );
    }
}

#[test]
fn against_the_server_a_tree_walks_from_its_root_instead_of_reading_every_item() {
    let at = |walk: bool| {
        let open: Open = Box::new(|| {
            let fake = FakeTracker::new(items());
            fake.fail_all_items.set(true);
            Ok(Box::new(fake) as Box<dyn Tracker + Send>)
        });
        let made = if walk {
            App::of_clone
        } else {
            App::of_snapshot
        };
        let keeper = Arc::new(FakeKeeper::default());
        made(open, RepoConfig::defaults(), keeper, 7420).handle(&get("GET", "/api/tree/1"))
    };
    let walked = at(true);
    assert_eq!(walked.status, Status::Ok);
    assert_eq!(body(&walked)["roots"][0]["children"][0]["number"], 2);
    assert_eq!(at(false).status, Status::BadGateway);
}

struct Held {
    inner: FakeTracker,
    gate: Arc<Gate>,
    reads: Arc<std::sync::atomic::AtomicU32>,
    fail: Arc<std::sync::atomic::AtomicBool>,
}

impl Tracker for Held {
    fn all_items(&self) -> Result<Vec<Item>, Error> {
        use std::sync::atomic::Ordering::SeqCst;
        self.reads.fetch_add(1, SeqCst);
        self.gate.pass();
        if self.fail.load(SeqCst) {
            return Err(Error::unreadable("the tracker", "the network is down"));
        }
        self.inner.all_items()
    }
    fn item_with_comments(&self, iid: u64) -> Result<Item, Error> {
        self.inner.item_with_comments(iid)
    }
    fn level(
        &self,
        iids: &[u64],
    ) -> Result<std::collections::HashMap<u64, crate::tracker::Linked>, Error> {
        self.inner.level(iids)
    }
    fn create_item(
        &self,
        t: &str,
        d: &str,
        l: &[String],
    ) -> Result<crate::tracker::Created, Error> {
        self.inner.create_item(t, d, l)
    }
    fn add_link(&self, a: u64, b: u64) -> Result<(), Error> {
        self.inner.add_link(a, b)
    }
    fn set_desc(&self, iid: u64, desc: &str) -> Result<(), Error> {
        self.inner.set_desc(iid, desc)
    }
    fn remove_link(&self, a: u64, b: u64) -> Result<(), Error> {
        self.inner.remove_link(a, b)
    }
}

struct Staged {
    app: Arc<App>,
    keeper: Arc<FakeKeeper>,
    gate: Arc<Gate>,
    reads: Arc<std::sync::atomic::AtomicU32>,
    fail: Arc<std::sync::atomic::AtomicBool>,
}

impl Staged {
    fn new(open: bool, fail: bool) -> Staged {
        let gate = Arc::new(Gate::default());
        gate.set(open);
        let reads = Arc::new(std::sync::atomic::AtomicU32::new(0));
        let fail = Arc::new(std::sync::atomic::AtomicBool::new(fail));
        let (g, r, f) = (Arc::clone(&gate), Arc::clone(&reads), Arc::clone(&fail));
        let open: Open = Box::new(move || {
            Ok(Box::new(Held {
                inner: FakeTracker::new(items()),
                gate: Arc::clone(&g),
                reads: Arc::clone(&r),
                fail: Arc::clone(&f),
            }) as Box<dyn Tracker + Send>)
        });
        let keeper = Arc::new(FakeKeeper::default());
        let config = RepoConfig::defaults();
        Staged {
            app: Arc::new(App::of_clone(open, config, Arc::clone(&keeper) as _, 7420)),
            keeper,
            gate,
            reads,
            fail,
        }
    }

    fn held(&self) -> Box<dyn Tracker + Send> {
        Box::new(Held {
            inner: FakeTracker::new(items()),
            gate: Arc::clone(&self.gate),
            reads: Arc::clone(&self.reads),
            fail: Arc::clone(&self.fail),
        })
    }

    fn said(&self) -> Vec<String> {
        self.keeper.said.lock().unwrap().clone()
    }

    fn reads(&self) -> u32 {
        self.reads.load(std::sync::atomic::Ordering::SeqCst)
    }

    fn wait_for_reads(&self, n: u32) {
        until("a read at the tracker", || {
            (self.reads() >= n).then_some(())
        });
    }

    fn families(&self) -> Value {
        body(&self.app.handle(&get("GET", "/api/families")))
    }

    fn refresh_while_held(&self) -> (Status, Value) {
        let (tx, rx) = std::sync::mpsc::channel();
        let app = Arc::clone(&self.app);
        std::thread::spawn(move || {
            let r = app.handle(&get("POST", "/api/refresh"));
            let _ = tx.send((r.status, body(&r)));
        });
        rx.recv_timeout(Duration::from_secs(5))
            .expect("a refresh during a read waited on a read of its own")
    }

    fn fail(&self, on: bool) {
        self.fail.store(on, std::sync::atomic::Ordering::SeqCst);
    }
}

#[test]
fn the_first_read_runs_behind_the_server_and_families_answer_reading_until_it_ends() {
    let s = Staged::new(false, false);
    let (started, ran) = std::sync::mpsc::channel();
    {
        let app = Arc::clone(&s.app);
        let first = s.held();
        std::thread::spawn(move || {
            let _ = started.send(app.start(first).unwrap());
        });
    }
    let first = ran
        .recv_timeout(Duration::from_secs(5))
        .expect("start waited for the first read to end");
    let v = s.families();
    assert_eq!(
        (
            &v["version"],
            &v["state"],
            &v["tree"],
            &v["read_at"],
            &v["error"]
        ),
        (
            &json!(JSON_VERSION),
            &json!("reading"),
            &Value::Null,
            &Value::Null,
            &Value::Null
        )
    );
    s.wait_for_reads(1);
    let t = s.app.handle(&get("GET", "/api/tree/1"));
    assert_eq!(t.status, Status::Ok);
    assert_eq!(body(&t)["roots"][0]["number"], 1);
    let (status, r) = s.refresh_while_held();
    assert_eq!((status, &r["state"]), (Status::Ok, &json!("reading")));
    assert_eq!(
        s.reads(),
        1,
        "a refresh during the first read started another"
    );
    assert_eq!(s.said(), ["reading the whole tracker"]);
    s.gate.set(true);
    first.join().unwrap();
    assert!(
        s.said()[1].starts_with("read 2 families in "),
        "{:?}",
        s.said()
    );
    let v = s.families();
    assert_eq!((&v["state"], &v["error"]), (&json!("ready"), &Value::Null));
    assert_eq!(numbers(&v), [1, 3]);
    assert!(v["read_at"].is_string());
    assert_eq!(s.reads(), 1);
}

#[test]
fn a_failed_first_read_answers_failed_with_the_reason_and_a_refresh_reads_again() {
    let s = Staged::new(true, true);
    s.app.start(s.held()).unwrap().join().unwrap();
    let reported = s.said()[1].clone();
    assert!(
        reported.starts_with("the first read failed: ") && reported.contains("the network is down"),
        "{reported}"
    );
    let v = s.families();
    assert_eq!(
        (&v["version"], &v["state"], &v["tree"]),
        (&json!(JSON_VERSION), &json!("failed"), &Value::Null)
    );
    assert!(
        v["error"].as_str().unwrap().contains("the network is down"),
        "{v}"
    );
    s.fail(false);
    s.gate.set(false);
    let retry = {
        let app = Arc::clone(&s.app);
        std::thread::spawn(move || {
            let r = app.handle(&get("POST", "/api/refresh"));
            (r.status, body(&r)["state"].clone())
        })
    };
    s.wait_for_reads(2);
    let v = s.families();
    assert_eq!(
        (&v["state"], &v["error"], &v["tree"]),
        (&json!("reading"), &Value::Null, &Value::Null)
    );
    s.gate.set(true);
    assert_eq!(retry.join().unwrap(), (Status::Ok, json!("ready")));
    assert_eq!(s.reads(), 2);
    let v = s.families();
    assert_eq!((&v["state"], &v["error"]), (&json!("ready"), &Value::Null));
    assert_eq!(numbers(&v), [1, 3]);
}

#[test]
fn the_first_read_reads_the_tracker_it_is_given_and_opens_none() {
    let open: Open = Box::new(|| panic!("the first read opened the tracker again"));
    let a = clone_app(open);
    a.start(Box::new(FakeTracker::new(items())))
        .unwrap()
        .join()
        .unwrap();
    let v = body(&a.handle(&get("GET", "/api/families")));
    assert_eq!((&v["state"], numbers(&v)), (&json!("ready"), vec![1, 3]));
}

#[test]
fn a_read_that_panics_answers_failed_and_a_refresh_reads_again() {
    let opens = Arc::new(std::sync::atomic::AtomicU32::new(0));
    let counted = Arc::clone(&opens);
    let open: Open = Box::new(move || {
        if counted.fetch_add(1, std::sync::atomic::Ordering::SeqCst) == 0 {
            panic!("a bug in the read");
        }
        Ok(Box::new(FakeTracker::new(items())) as Box<dyn Tracker + Send>)
    });
    let a = clone_app(open);
    let r = a.handle(&get("POST", "/api/refresh"));
    assert_eq!(r.status, Status::BadGateway);
    assert!(
        body(&r)["error"]
            .as_str()
            .unwrap()
            .contains("a bug in the read"),
        "{}",
        body(&r)
    );
    let v = body(&a.handle(&get("GET", "/api/families")));
    assert_eq!(v["state"], "failed");
    assert!(
        v["error"].as_str().unwrap().contains("a bug in the read"),
        "{v}"
    );
    let r = a.handle(&get("POST", "/api/refresh"));
    assert_eq!(
        (r.status, &body(&r)["state"]),
        (Status::Ok, &json!("ready"))
    );
    assert_eq!(opens.load(std::sync::atomic::Ordering::SeqCst), 2);
}

#[test]
fn a_refresh_that_fails_keeps_the_last_read_and_families_say_it_failed() {
    let s = Staged::new(true, false);
    refreshed(&s.app);
    let at = s.families()["read_at"].clone();
    s.fail(true);
    let r = s.app.handle(&get("POST", "/api/refresh"));
    assert_eq!(r.status, Status::BadGateway);
    assert_eq!(body(&r)["version"], JSON_VERSION);
    assert!(
        body(&r)["error"]
            .as_str()
            .unwrap()
            .contains("the network is down")
    );
    let v = s.families();
    assert_eq!(v["state"], "failed");
    assert!(
        v["error"].as_str().unwrap().contains("the network is down"),
        "{v}"
    );
    assert_eq!((numbers(&v), &v["read_at"]), (vec![1, 3], &at));
}

#[test]
fn during_a_later_refresh_families_keep_the_last_read_and_say_reading() {
    let s = Staged::new(true, false);
    refreshed(&s.app);
    s.gate.set(false);
    let later = {
        let app = Arc::clone(&s.app);
        std::thread::spawn(move || {
            let r = app.handle(&get("POST", "/api/refresh"));
            (r.status, body(&r)["state"].clone())
        })
    };
    s.wait_for_reads(2);
    let v = s.families();
    assert_eq!(
        (&v["state"], &v["error"]),
        (&json!("reading"), &Value::Null)
    );
    assert_eq!(numbers(&v), [1, 3]);
    let (status, r) = s.refresh_while_held();
    assert_eq!((status, &r["state"]), (Status::Ok, &json!("reading")));
    assert_eq!(numbers(&r), [1, 3]);
    assert_eq!(s.reads(), 2);
    s.gate.set(true);
    assert_eq!(later.join().unwrap(), (Status::Ok, json!("ready")));
    assert_eq!(s.families()["state"], "ready");
}
