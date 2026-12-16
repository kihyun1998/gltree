//! The target versions a version-axis badge gives the roots, put in version order and grouped.

use crate::core::tree::{self, Node};
use serde_json::{Value, json};
use std::cmp::Ordering;
use std::collections::BTreeMap;

/// One target version and the roots that carry it; `value` is `None` for the roots that carry none.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Group {
    pub value: Option<String>,
    /// The roots' numbers, in the order the roots were given.
    pub roots: Vec<u64>,
    /// How many of them are finished, by `tree::is_finished`.
    pub done: usize,
    pub released: bool,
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
/// first. Values that are the same version keep their text order. A root with two values is in both
/// groups; a released value no root carries has no group.
pub fn groups(roots: &[Node], prefix: &str, released: &[String]) -> Vec<Group> {
    let mut by_value: BTreeMap<&str, Vec<&Node>> = BTreeMap::new();
    let mut none = Vec::new();
    for root in roots {
        let values: Vec<&str> = root
            .labels
            .iter()
            .filter_map(|l| l.strip_prefix(prefix))
            .collect();
        if values.is_empty() {
            none.push(root);
        }
        for value in values {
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
    out
}

/// Each group as `{value, roots, done, open, released}`, `open` being its roots not finished.
pub fn to_json(groups: &[Group]) -> Value {
    groups
        .iter()
        .map(|g| {
            json!({
                "value": g.value, "roots": g.roots, "done": g.done,
                "open": g.roots.len() - g.done, "released": g.released,
            })
        })
        .collect()
}
