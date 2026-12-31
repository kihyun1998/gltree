//! The priorities a priority-axis badge gives the roots, grouped in the order the badge lists.

use crate::core::tree::Node;
use serde_json::{Value, json};
use std::collections::BTreeMap;

/// One priority and the roots that carry it; `value` is `None` for the roots that carry none.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Group {
    pub value: Option<String>,
    /// The roots' numbers, in the order the roots were given.
    pub roots: Vec<u64>,
}

/// The roots grouped by the rest of the label they carry under `prefix`: the values in `order`, as it
/// lists them, then every other value, by text, then the roots that carry none, a group always there.
/// A root with two values is only in the group that comes first; a value no root carries has no group.
pub fn groups(roots: &[Node], prefix: &str, order: &[String]) -> Vec<Group> {
    let mut by_place: BTreeMap<(usize, &str), Vec<u64>> = BTreeMap::new();
    let mut none = Vec::new();
    let place = |value| {
        let listed = order.iter().position(|v| v == value);
        (listed.unwrap_or(order.len()), value)
    };
    for root in roots {
        let values = root.labels.iter().filter_map(|l| l.strip_prefix(prefix));
        match values.map(place).min() {
            Some(place) => by_place.entry(place).or_default().push(root.iid),
            None => none.push(root.iid),
        }
    }
    by_place
        .into_iter()
        .map(|((_, value), roots)| (Some(value.to_string()), roots))
        .chain([(None, none)])
        .map(|(value, roots)| Group { value, roots })
        .collect()
}

/// Each group as `{value, roots}`.
pub fn to_json(groups: &[Group]) -> Value {
    groups
        .iter()
        .map(|g| json!({ "value": g.value, "roots": g.roots }))
        .collect()
}
