//! The tracker port: everything the core asks of a tracker.

use crate::core::item::Item;
use std::collections::HashMap;
use std::fmt;

pub mod fake;

#[derive(Debug)]
pub enum Error {
    /// Something gltree reads could not be read: `what` names that thing (the tracker, the glab
    /// config, the glab login, a CA certificate, git's `origin` remote, the snapshot file, the
    /// current directory), `why` says why.
    Source {
        what: String,
        why: String,
    },
    /// Something gltree read is not in the shape it reads: `what` names that thing (the snapshot
    /// file, the glab config, the server's answer, an item's description), `why` says how.
    Malformed {
        what: String,
        why: String,
    },
    /// The server answered with an error of its own: a refusal, a rate or complexity limit.
    Server(String),
    NotFound(u64),
    /// gltree will not do it, before touching the tracker: the reason says why.
    Refused(String),
    /// A write stopped part way: an item was created, or some items were written, and a step after
    /// it failed; the message says what was done and what is left to do.
    Unfinished(String),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Source { what, why } => write!(f, "cannot read {what}: {why}"),
            Error::Malformed { what, why } => write!(f, "{what} is malformed: {why}"),
            Error::Server(m) => write!(f, "the server refused: {m}"),
            Error::NotFound(n) => write!(f, "#{n} is not in the tracker"),
            Error::Refused(m) => write!(f, "{m}"),
            Error::Unfinished(m) => write!(f, "{m}"),
        }
    }
}

impl Error {
    pub fn unreadable(what: impl Into<String>, why: impl Into<String>) -> Self {
        Error::Source {
            what: what.into(),
            why: why.into(),
        }
    }

    pub fn malformed(what: impl Into<String>, why: impl Into<String>) -> Self {
        Error::Malformed {
            what: what.into(),
            why: why.into(),
        }
    }
}

impl std::error::Error for Error {}

/// One item of a level and the items linked to it, bodies included.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Linked {
    pub item: Item,
    pub linked: Vec<Item>,
}

/// An item the tracker created.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Created {
    pub iid: u64,
    pub url: String,
}

pub trait Tracker {
    fn all_items(&self) -> Result<Vec<Item>, Error>;
    /// One item with its labels and comments; `Error::NotFound` when there is none.
    fn item_with_comments(&self, iid: u64) -> Result<Item, Error>;
    /// `item_with_comments`, with the HTML the source renders for the description and each
    /// comment where it renders any; a source that renders none leaves both `None`.
    fn item_rendered(&self, iid: u64) -> Result<Item, Error> {
        self.item_with_comments(iid)
    }
    /// The given items with their linked items, in one request; an absent item is left out.
    fn level(&self, iids: &[u64]) -> Result<HashMap<u64, Linked>, Error>;
    fn create_item(&self, title: &str, desc: &str, labels: &[String]) -> Result<Created, Error>;
    /// A `relates_to` link between two items; an existing one is success.
    fn add_link(&self, a: u64, b: u64) -> Result<(), Error>;
    fn set_desc(&self, iid: u64, desc: &str) -> Result<(), Error>;
    /// Removes the link between two items; no link there is success.
    fn remove_link(&self, a: u64, b: u64) -> Result<(), Error>;
}

/// A level taken from items that carry their own `links`.
pub fn level_of(items: &[Item], iids: &[u64]) -> HashMap<u64, Linked> {
    let by: HashMap<u64, &Item> = items.iter().map(|it| (it.iid, it)).collect();
    iids.iter()
        .filter_map(|n| by.get(n))
        .map(|it| {
            let linked = it
                .link_ends()
                .iter()
                .filter_map(|l| by.get(l))
                .map(|l| (*l).clone())
                .collect();
            (
                it.iid,
                Linked {
                    item: (*it).clone(),
                    linked,
                },
            )
        })
        .collect()
}
