//! The target versions a version-axis badge gives the roots, put in version order and grouped.

use crate::core::item::State;
use crate::core::tree::{self, Node};
use serde_json::{Value, json};
use std::cmp::Ordering;
use std::collections::BTreeMap;

/// One target version and the roots that carry it; `value` is `None` for the roots that carry none,
/// the dropped ones in a group of their own.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Group {
    pub value: Option<String>,
    /// The roots' numbers, in the order the roots were given.
    pub roots: Vec<u64>,
    /// How many of them are finished, by `tree::is_finished`.
    pub done: usize,
    pub released: bool,
    /// Whether these are the closed roots with no version that carry a dropped label.
    pub dropped: bool,
}

/// The version axis the repo config sets, as the rules about a root's target version read it.
#[derive(Debug, Clone, Copy)]
pub struct VersionAxis<'a> {
    /// What the label of a root's target version starts with.
    pub prefix: &'a str,
    /// The labels, whole, that mark a root closed as not done.
    pub dropped: &'a [String],
}

impl VersionAxis<'_> {
    fn values<'l>(&self, labels: &'l [String]) -> impl Iterator<Item = &'l str> {
        labels.iter().filter_map(|l| l.strip_prefix(self.prefix))
    }

    pub(crate) fn has_target_version(&self, labels: &[String]) -> bool {
        self.values(labels).next().is_some()
    }

    pub(crate) fn is_dropped(&self, state: State, labels: &[String]) -> bool {
        state == State::Closed
            && !self.has_target_version(labels)
            && labels.iter().any(|l| self.dropped.contains(l))
    }
}

fn parts(value: &str) -> Option<Vec<&str>> {
    let rest = value.strip_prefix('v').unwrap_or(value);
    let parts: Vec<&str> = rest.split('.').collect();
    parts
        .iter()
        .all(|p| !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit()))
        .then_some(parts)
}

fn by_number(a: &str, b: &str) -> Ordering {
    let (a, b) = (a.trim_start_matches('0'), b.trim_start_matches('0'));
    a.len().cmp(&b.len()).then_with(|| a.cmp(b))
}

/// Versions first, by their integers part by part, one that is the start of the other first; then
/// every other value, by text. Two values that are the same version (`v1.0` and `1.0`) are equal.
pub fn order(a: &str, b: &str) -> Ordering {
    match (parts(a), parts(b)) {
        (Some(x), Some(y)) => x
            .iter()
            .zip(&y)
            .map(|(p, q)| by_number(p, q))
            .find(|o| o.is_ne())
            .unwrap_or_else(|| x.len().cmp(&y.len())),
        (Some(_), None) => Ordering::Less,
        (None, Some(_)) => Ordering::Greater,
        (None, None) => a.cmp(b),
    }
}

/// The roots grouped by the rest of each label they carry under `prefix`: the values not in
/// `released` in `order`, then the roots that carry none, then the released values, the newest
/// first, then the dropped roots: the closed ones that carry no value and a label in `dropped`.
/// Values that are the same version keep their text order. A root with two values is in both groups;
/// a released value no root carries has no group, nor have the dropped roots when there are none.
pub fn groups(roots: &[Node], prefix: &str, released: &[String], dropped: &[String]) -> Vec<Group> {
    let mut by_value: BTreeMap<&str, Vec<&Node>> = BTreeMap::new();
    let mut none = Vec::new();
    let mut set_apart = Vec::new();
    let axis = VersionAxis { prefix, dropped };
    for root in roots {
        if axis.is_dropped(root.state, &root.labels) {
            set_apart.push(root);
        } else if !axis.has_target_version(&root.labels) {
            none.push(root);
        }
        for value in axis.values(&root.labels) {
            by_value.entry(value).or_default().push(root);
        }
    }
    let mut values: Vec<&str> = by_value.keys().copied().collect();
    values.sort_by(|a, b| order(a, b));
    let is_released = |v: &&str| released.iter().any(|r| r == v);
    let group = |value: Option<&str>, roots: &[&Node]| Group {
        value: value.map(str::to_string),
        roots: roots.iter().map(|r| r.iid).collect(),
        done: roots.iter().filter(|r| tree::is_finished(r)).count(),
        released: value.is_some_and(|v| is_released(&v)),
        dropped: false,
    };
    let mut out: Vec<Group> = values
        .iter()
        .filter(|v| !is_released(v))
        .map(|v| group(Some(v), &by_value[v]))
        .collect();
    out.push(group(None, &none));
    out.extend(
        values
            .iter()
            .rev()
            .filter(|v| is_released(v))
            .map(|v| group(Some(v), &by_value[v])),
    );
    if !set_apart.is_empty() {
        out.push(Group {
            dropped: true,
            ..group(None, &set_apart)
        });
    }
    out
}

/// Each group as `{value, roots, done, open, released, dropped}`, `open` being its roots not finished.
pub fn to_json(groups: &[Group]) -> Value {
    groups
        .iter()
        .map(|g| {
            json!({
                "value": g.value, "roots": g.roots, "done": g.done,
                "open": g.roots.len() - g.done, "released": g.released, "dropped": g.dropped,
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::item::{Item, State::*};
    use crate::core::scheme::FrontMatter;
    use crate::tracker::fake::FakeTracker;

    fn item(iid: u64, state: State, desc: &str, labels: &[&str]) -> Item {
        let mut item = Item::new(iid, state, "t", desc);
        item.labels = labels.iter().map(|l| l.to_string()).collect();
        item
    }

    fn grouped(items: &[Item], released: &[&str], dropped: &[&str]) -> Vec<Group> {
        let texts = |all: &[&str]| all.iter().map(|t| t.to_string()).collect::<Vec<_>>();
        let nodes = tree::tree(&FakeTracker::new(items.to_vec()), &FrontMatter, None).unwrap();
        groups(&nodes, "target::", &texts(released), &texts(dropped))
    }

    fn group(value: Option<&str>, roots: &[u64], done: usize) -> Group {
        Group {
            value: value.map(str::to_string),
            roots: roots.to_vec(),
            done,
            released: false,
            dropped: false,
        }
    }

    #[test]
    fn only_a_closed_root_with_no_version_and_a_dropped_label_is_set_apart() {
        let items = [
            item(1, Open, "", &[]),
            item(2, Open, "", &["wontfix"]),
            item(3, Closed, "", &["bug", "wontfix-later"]),
            item(4, Closed, "", &["bug", "wontfix"]),
            item(5, Closed, "", &["duplicate"]),
            item(6, Closed, "", &["target::1.0", "wontfix"]),
            item(7, Open, "", &["target::1.0", "wontfix"]),
            item(8, Closed, "", &["target::1.0"]),
        ];
        assert_eq!(
            grouped(&items, &[], &["wontfix", "duplicate"]),
            [
                group(Some("1.0"), &[6, 7, 8], 2),
                group(None, &[1, 2, 3], 1),
                Group {
                    dropped: true,
                    ..group(None, &[4, 5], 2)
                },
            ]
        );
    }

    #[test]
    fn the_dropped_roots_come_after_the_released_versions() {
        let items = [
            item(1, Closed, "", &["wontfix"]),
            item(2, Closed, "", &["target::0.9"]),
            item(3, Open, "", &["target::1.0"]),
        ];
        assert_eq!(
            grouped(&items, &["0.9"], &["wontfix"]),
            [
                group(Some("1.0"), &[3], 0),
                group(None, &[], 0),
                Group {
                    released: true,
                    ..group(Some("0.9"), &[2], 1)
                },
                Group {
                    dropped: true,
                    ..group(None, &[1], 1)
                },
            ]
        );
    }

    #[test]
    fn no_dropped_root_means_no_group_for_them() {
        let items = [item(1, Closed, "", &["bug"])];
        assert_eq!(grouped(&items, &[], &["wontfix"]), [group(None, &[1], 1)]);
    }

    #[test]
    fn a_dropped_root_over_an_open_child_is_not_done() {
        let items = [
            item(1, Closed, "+++\nchildren = [2]\n+++\n", &["wontfix"]),
            item(2, Open, "+++\nparent = 1\n+++\n", &[]),
        ];
        assert_eq!(
            grouped(&items, &[], &["wontfix"]),
            [
                group(None, &[], 0),
                Group {
                    dropped: true,
                    ..group(None, &[1], 0)
                },
            ]
        );
    }
}
