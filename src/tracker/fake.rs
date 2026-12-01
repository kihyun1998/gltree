use super::{Created, Error, Linked, Tracker, level_of};
use crate::core::item::Item;
use std::cell::{Cell, RefCell};
use std::collections::HashMap;

/// An in-memory tracker for tests and for callers that already hold the items.
/// Its links are each item's `links`; `levels` records every `level` call and `writes` every
/// write, as text; `fail_all_items` makes `all_items` fail, `fail_links` `add_link`,
/// `fail_unlinks` `remove_link`, and `fail_descs` every `set_desc` after the first that many succeed.
pub struct FakeTracker {
    pub items: RefCell<Vec<Item>>,
    pub levels: RefCell<Vec<Vec<u64>>>,
    pub writes: RefCell<Vec<String>>,
    pub fail_all_items: Cell<bool>,
    pub fail_links: Cell<bool>,
    pub fail_unlinks: Cell<bool>,
    pub fail_descs: Cell<Option<usize>>,
}

impl FakeTracker {
    pub fn new(items: Vec<Item>) -> Self {
        FakeTracker {
            items: RefCell::new(items),
            levels: RefCell::new(vec![]),
            writes: RefCell::new(vec![]),
            fail_all_items: Cell::new(false),
            fail_links: Cell::new(false),
            fail_unlinks: Cell::new(false),
            fail_descs: Cell::new(None),
        }
    }

    pub fn item(&self, iid: u64) -> Option<Item> {
        self.items.borrow().iter().find(|it| it.iid == iid).cloned()
    }
}

impl Tracker for FakeTracker {
    fn all_items(&self) -> Result<Vec<Item>, Error> {
        if self.fail_all_items.get() {
            return Err(Error::Server("a full read".into()));
        }
        Ok(self.items.borrow().clone())
    }

    fn item_with_comments(&self, iid: u64) -> Result<Item, Error> {
        self.item(iid).ok_or(Error::NotFound(iid))
    }

    fn level(&self, iids: &[u64]) -> Result<HashMap<u64, Linked>, Error> {
        let mut asked = iids.to_vec();
        asked.sort();
        self.levels.borrow_mut().push(asked);
        Ok(level_of(&self.items.borrow(), iids))
    }

    fn create_item(&self, title: &str, desc: &str, labels: &[String]) -> Result<Created, Error> {
        let mut items = self.items.borrow_mut();
        let iid = items.iter().map(|it| it.iid).max().unwrap_or(0) + 1;
        let mut it = Item::new(iid, crate::core::item::State::Open, title, desc);
        it.labels = labels.to_vec();
        it.links = Some(vec![]);
        items.push(it);
        self.writes
            .borrow_mut()
            .push(format!("create #{iid} {title:?} {labels:?}"));
        Ok(Created {
            iid,
            url: format!("fake://{iid}"),
        })
    }

    fn add_link(&self, a: u64, b: u64) -> Result<(), Error> {
        if self.fail_links.get() {
            return Err(Error::Server("link refused".into()));
        }
        for it in self.items.borrow_mut().iter_mut() {
            let other = if it.iid == a {
                b
            } else if it.iid == b {
                a
            } else {
                continue;
            };
            let links = it.links.get_or_insert_with(Vec::new);
            if !links.contains(&other) {
                links.push(other);
            }
        }
        self.writes.borrow_mut().push(format!("link #{a} #{b}"));
        Ok(())
    }

    fn set_desc(&self, iid: u64, desc: &str) -> Result<(), Error> {
        if let Some(left) = self.fail_descs.get() {
            if left == 0 {
                return Err(Error::Server("edit refused".into()));
            }
            self.fail_descs.set(Some(left - 1));
        }
        let mut items = self.items.borrow_mut();
        let it = items
            .iter_mut()
            .find(|it| it.iid == iid)
            .ok_or(Error::NotFound(iid))?;
        it.desc = desc.into();
        self.writes.borrow_mut().push(format!("desc #{iid}"));
        Ok(())
    }

    fn remove_link(&self, a: u64, b: u64) -> Result<(), Error> {
        if self.fail_unlinks.get() {
            return Err(Error::Server("unlink refused".into()));
        }
        for it in self.items.borrow_mut().iter_mut() {
            let other = if it.iid == a {
                b
            } else if it.iid == b {
                a
            } else {
                continue;
            };
            if let Some(links) = it.links.as_mut() {
                links.retain(|l| *l != other);
            }
        }
        self.writes.borrow_mut().push(format!("unlink #{a} #{b}"));
        Ok(())
    }
}
