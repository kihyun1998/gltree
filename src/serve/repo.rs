use super::JSON_VERSION;
use crate::adapters::config::RepoConfig;
use crate::core::{tree, versions};
use crate::tracker::{Error, Tracker};
use serde_json::{Value, json};
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

/// Opens the tracker for one read; called once per read after the first, which reads the tracker
/// handed to `App::start`.
pub type Open = Box<dyn Fn() -> Result<Box<dyn Tracker + Send>, Error> + Send + Sync>;

/// Reads a registered repo's config for one full read; a read that succeeds keeps the config it
/// read for the badges and the walks until the next one succeeds.
pub type Configure = Box<dyn Fn() -> Result<RepoConfig, Error> + Send + Sync>;

/// One tracker the server shows: how to open it, how to read its repo config, and its last full
/// read with the config that read used.
pub struct Repo {
    pub(super) name: Option<String>,
    open: Open,
    configure: Option<Configure>,
    walk: bool,
    kept: Mutex<Kept>,
}

struct Kept {
    reading: bool,
    read: Option<Done>,
    failed: Option<String>,
    config: RepoConfig,
}

impl Kept {
    fn new(config: RepoConfig) -> Kept {
        Kept {
            reading: false,
            read: None,
            failed: None,
            config,
        }
    }
}

struct Done {
    at: String,
    tree: Value,
    versions: Value,
    families: usize,
    open: usize,
}

impl Repo {
    /// A registered repo, shown under `name`, with nothing read yet; each full read reads its
    /// config through `configure` with its tracker.
    pub fn named(name: String, open: Open, configure: Configure, walk: bool) -> Repo {
        Repo {
            name: Some(name),
            open,
            configure: Some(configure),
            walk,
            kept: Mutex::new(Kept::new(RepoConfig::defaults())),
        }
    }

    pub(super) fn of_clone(open: Open, walk: bool, config: RepoConfig) -> Repo {
        Repo {
            name: None,
            open,
            configure: None,
            walk,
            kept: Mutex::new(Kept::new(config)),
        }
    }

    pub(super) fn refresh(&self) -> Result<Value, Error> {
        if self.begin() {
            self.finish(None)?;
        }
        Ok(self.families())
    }

    pub(super) fn begin(&self) -> bool {
        let mut kept = self.kept();
        !std::mem::replace(&mut kept.reading, true)
    }

    pub(super) fn finish(
        &self,
        first: Option<Result<Box<dyn Tracker + Send>, Error>>,
    ) -> Result<usize, Error> {
        let read = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| self.read_all(first)))
            .unwrap_or_else(|panic| {
                let why = panic
                    .downcast_ref::<&str>()
                    .map(|s| s.to_string())
                    .or_else(|| panic.downcast_ref::<String>().cloned())
                    .unwrap_or_default();
                Err(Error::unreadable(
                    "the tracker",
                    format!("the read stopped on a bug in gltree: {why}"),
                ))
            });
        let mut kept = self.kept();
        kept.reading = false;
        match read {
            Ok((tree, versions, config)) => {
                let roots = tree["roots"].as_array().map_or(&[][..], Vec::as_slice);
                let families = roots.len();
                let open = roots.iter().map(open_items).sum();
                let at = utc(SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .unwrap_or_default()
                    .as_secs());
                kept.read = Some(Done {
                    at,
                    tree,
                    versions,
                    families,
                    open,
                });
                kept.failed = None;
                kept.config = config;
                Ok(families)
            }
            Err(e) => {
                kept.failed = Some(e.to_string());
                Err(e)
            }
        }
    }

    fn read_all(
        &self,
        first: Option<Result<Box<dyn Tracker + Send>, Error>>,
    ) -> Result<(Value, Value, RepoConfig), Error> {
        let tracker = match first {
            Some(t) => t?,
            None => (self.open)()?,
        };
        let config = match &self.configure {
            Some(configure) => configure()?,
            None => self.kept().config.clone(),
        };
        let nodes = tree::tree(tracker.as_ref(), config.scheme().as_ref(), None)?;
        let groups = config
            .badges
            .iter()
            .find(|b| b.version)
            .map_or(Value::Null, |b| {
                versions::to_json(&versions::groups(&nodes, &b.prefix, &b.released))
            });
        Ok((tree::to_json(&nodes), groups, config))
    }

    fn kept(&self) -> std::sync::MutexGuard<'_, Kept> {
        self.kept.lock().unwrap_or_else(|p| p.into_inner())
    }

    fn state(kept: &Kept) -> &'static str {
        match (kept.reading, &kept.failed, &kept.read) {
            (false, Some(_), _) => "failed",
            (false, None, Some(_)) => "ready",
            _ => "reading",
        }
    }

    pub(super) fn families(&self) -> Value {
        let kept = self.kept();
        let state = Repo::state(&kept);
        json!({
            "version": JSON_VERSION,
            "repo": self.name,
            "state": state,
            "error": if state == "failed" { json!(kept.failed) } else { Value::Null },
            "read_at": kept.read.as_ref().map(|r| &r.at),
            "badges": kept.config.badges,
            "versions": kept.read.as_ref().map(|r| &r.versions),
            "tree": kept.read.as_ref().map(|r| &r.tree),
        })
    }

    pub(super) fn summary(&self) -> Value {
        let kept = self.kept();
        let state = Repo::state(&kept);
        json!({
            "name": self.name,
            "state": state,
            "error": if state == "failed" { json!(kept.failed) } else { Value::Null },
            "read_at": kept.read.as_ref().map(|r| &r.at),
            "families": kept.read.as_ref().map(|r| r.families),
            "open": kept.read.as_ref().map(|r| r.open),
        })
    }

    pub(super) fn tree_of(&self, n: u64) -> Result<Value, Error> {
        let scheme = self.kept().config.scheme();
        let tracker = (self.open)()?;
        let nodes = if self.walk {
            tree::live_tree(tracker.as_ref(), scheme.as_ref(), n)?
        } else {
            tree::tree(tracker.as_ref(), scheme.as_ref(), Some(n))?
        };
        Ok(tree::to_json(&nodes))
    }

    pub(super) fn item_of(&self, n: u64) -> Result<Value, Error> {
        let item = (self.open)()?.item_rendered(n)?;
        let comments = item.comments.as_ref().map(|cs| {
            cs.iter()
                .map(|c| {
                    json!({
                        "author": c.author,
                        "created_at": c.created_at,
                        "internal": c.internal,
                        "body": c.body,
                        "body_html": c.body_html,
                    })
                })
                .collect::<Vec<_>>()
        });
        Ok(json!({
            "version": JSON_VERSION,
            "number": item.iid,
            "title": item.title,
            "state": item.state.as_str(),
            "labels": item.labels,
            "url": item.url,
            "body": item.desc,
            "body_html": item.desc_html,
            "comments": comments,
        }))
    }
}

fn open_items(node: &Value) -> usize {
    usize::from(node["state"] == "open")
        + node["children"]
            .as_array()
            .map_or(0, |c| c.iter().map(open_items).sum())
}

fn utc(secs: u64) -> String {
    let (days, rest) = (secs / 86_400, secs % 86_400);
    let z = days as i64 + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!(
        "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}Z",
        rest / 3600,
        rest % 3600 / 60,
        rest % 60
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn utc_writes_the_calendar_date() {
        assert_eq!(utc(0), "1970-01-01T00:00:00Z");
        assert_eq!(utc(951_782_400), "2000-02-29T00:00:00Z");
        assert_eq!(utc(1_700_000_000), "2023-11-14T22:13:20Z");
        assert_eq!(utc(1_798_761_599), "2026-12-31T23:59:59Z");
    }
}
