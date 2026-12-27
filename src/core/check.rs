//! Every way a tracker breaks the tree convention.

use crate::core::derived;
use crate::core::header;
use crate::core::item::{Item, State};
use crate::core::migrate::{self, Words};
use crate::core::scheme::RelationScheme;
use crate::core::versions::VersionAxis;
use serde_json::{Value, json};
use std::collections::{BTreeMap, HashMap, HashSet};

/// The version of the JSON shape `to_json` prints.
pub const JSON_VERSION: u32 = 1;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Finding {
    pub kind: &'static str,
    pub iid: u64,
    pub detail: String,
}

/// What a state policy sees of an item's place in the tree.
pub struct Family<'a> {
    pub is_root: bool,
    pub children: &'a [&'a Item],
    pub descendants: &'a [&'a Item],
}

/// The rule for when an item may be closed or open against the items below it.
pub trait StatePolicy {
    fn judge(&self, item: &Item, family: &Family) -> Option<(&'static str, &'static str)>;
}

/// A root closes when every descendant is closed; anything below a root closes on its own work.
pub struct RootsOnly;

/// Every parent stays open while any direct child is open, and closes when all of them are.
pub struct EveryParent;

impl StatePolicy for EveryParent {
    fn judge(&self, item: &Item, family: &Family) -> Option<(&'static str, &'static str)> {
        let children = family.children;
        if children.is_empty() {
            return None;
        }
        let any_open = children.iter().any(|c| c.state == State::Open);
        match item.state {
            State::Closed if any_open => {
                Some(("closed-parent-open-child", "closed, with an open child"))
            }
            State::Open if !any_open => {
                Some(("open-parent-all-closed", "open, every child closed"))
            }
            _ => None,
        }
    }
}

impl StatePolicy for RootsOnly {
    fn judge(&self, item: &Item, family: &Family) -> Option<(&'static str, &'static str)> {
        let (is_root, descendants) = (family.is_root, family.descendants);
        if !is_root || descendants.is_empty() {
            return None;
        }
        let open = |d: &&&Item| d.state == State::Open;
        match item.state {
            State::Closed if descendants.iter().any(|d| open(&d)) => Some((
                "closed-parent-open-child",
                "closed, with an open descendant",
            )),
            State::Open if !descendants.iter().any(|d| open(&d)) => {
                Some(("open-parent-all-closed", "open, every descendant closed"))
            }
            _ => None,
        }
    }
}

pub fn check(
    items: &[Item],
    scheme: &dyn RelationScheme,
    policy: &dyn StatePolicy,
    extra_keys: &[String],
) -> Vec<Finding> {
    check_with(items, scheme, policy, extra_keys, &[], None)
}

/// `check`, with the repo's own first-line words added to the ones `old-header` knows, and its
/// version axis, under which a root carries a label.
pub fn check_with(
    items: &[Item],
    scheme: &dyn RelationScheme,
    policy: &dyn StatePolicy,
    extra_keys: &[String],
    old_head_keys: &[String],
    version_axis: Option<VersionAxis>,
) -> Vec<Finding> {
    let by: HashMap<u64, &Item> = items.iter().map(|it| (it.iid, it)).collect();
    let mut sorted: Vec<&Item> = items.iter().collect();
    sorted.sort_by_key(|it| it.iid);
    let mut kids: BTreeMap<u64, Vec<&Item>> = BTreeMap::new();
    for it in &sorted {
        if let Some(p) = scheme.parent_of(it) {
            kids.entry(p).or_default().push(it);
        }
    }
    let refs: HashMap<u64, Vec<(&'static str, u64)>> = items
        .iter()
        .map(|it| (it.iid, header::refs_of(&it.desc)))
        .collect();
    let names = |a: u64, b: u64| refs.get(&a).is_some_and(|r| r.iter().any(|(_, n)| *n == b));
    let naming = derived::naming_index(items);
    let words = Words::of_old_head_keys(old_head_keys);
    let versioned_since = version_axis.and_then(|axis| {
        items
            .iter()
            .filter(|it| {
                it.state == State::Closed
                    && axis.has_target_version(&it.labels)
                    && scheme.parent_of(it).is_none()
            })
            .filter_map(|it| it.closed_at.as_deref())
            .min()
    });
    let mut out = Vec::new();
    for it in sorted {
        let mut stale = Vec::new();
        let mut add = |kind: &'static str, detail: String| {
            out.push(Finding {
                kind,
                iid: it.iid,
                detail,
            })
        };
        let body = match header::parse(&it.desc, extra_keys) {
            Err(e) => {
                add("header", e);
                header::loose(&it.desc).body
            }
            Ok(split) => {
                if let Some(key) = split.header.as_ref().and_then(|h| h.naming(it.iid)) {
                    add("header", format!("`{key}` names the item itself"));
                }
                let h = split.header.clone().unwrap_or_default();
                stale = derived::changes(it.iid, &h, &derived::expected_in(&naming, it.iid));
                split.body
            }
        };
        if let Some(line) = migrate::old_head(body, &words, extra_keys) {
            add(
                "old-header",
                format!("the body still opens with `{line}`; move it into the header"),
            );
        }
        if it.kind == "task" {
            add("task", "still a Task".into());
        }
        let p = scheme.parent_of(it);
        if let Some(p) = p.filter(|p| !by.contains_key(p)) {
            add("missing-parent", format!("#{p} does not exist"));
        }
        let mine = &refs[&it.iid];
        for (key, n) in mine
            .iter()
            .filter(|(k, n)| *k != "parent" && !by.contains_key(n))
        {
            add(
                "missing-reference",
                format!("`{key}` names #{n}, which does not exist"),
            );
        }
        if let Some(links) = &it.links {
            let unlinked = |n: u64| n != it.iid && !links.contains(&n);
            if let Some(p) = p.filter(|p| unlinked(*p)) {
                add(
                    "unlinked",
                    format!("no relates_to link to #{p}, so tree <root> misses it"),
                );
            }
            for (key, n) in mine.iter().filter(|(k, n)| *k != "parent" && unlinked(*n)) {
                add(
                    "unlinked",
                    format!("no relates_to link to #{n}, named by `{key}`"),
                );
            }
            for &l in links.iter().filter(|l| **l > it.iid) {
                if !names(it.iid, l) && !names(l, it.iid) {
                    add(
                        "stray-link",
                        format!("the link to #{l} is explained by no reference on either end"),
                    );
                }
            }
        }
        for c in &stale {
            let list = |ns: &[u64]| {
                let ns: Vec<String> = ns.iter().map(|n| format!("#{n}")).collect();
                format!("[{}]", ns.join(", "))
            };
            add(
                "derived",
                format!(
                    "`{}` holds {}, the truth gives {}; gltree sync {} rewrites it",
                    c.key,
                    list(&c.before),
                    list(&c.after),
                    it.iid
                ),
            );
        }
        let blockers = |n: u64| {
            refs.get(&n)
                .into_iter()
                .flatten()
                .filter(|(k, _)| *k == "blocked_by")
                .map(|(_, b)| *b)
        };
        let (mut seen, mut stack): (HashSet<u64>, Vec<u64>) =
            (HashSet::new(), blockers(it.iid).collect());
        while let Some(b) = stack.pop() {
            if b == it.iid {
                add(
                    "blocker-cycle",
                    "following blocked_by leads back here".into(),
                );
                break;
            }
            if seen.insert(b) {
                stack.extend(blockers(b));
            }
        }
        let (mut seen, mut cur) = (HashSet::from([it.iid]), p);
        while let Some(c) = cur.filter(|c| by.contains_key(c)) {
            if !seen.insert(c) {
                add("cycle", "following parents leads back here".into());
                break;
            }
            cur = scheme.parent_of(by[&c]);
        }
        let ds = descendants(it.iid, &kids);
        let cs = kids.get(&it.iid).cloned().unwrap_or_default();
        let family = Family {
            is_root: p.is_none(),
            children: &cs,
            descendants: &ds,
        };
        if let Some(axis) = version_axis
            && p.is_none()
            && !axis.has_target_version(&it.labels)
            && !axis.is_dropped(it.state, &it.labels)
        {
            let judged = match it.state {
                State::Open => true,
                State::Closed => versioned_since
                    .zip(it.closed_at.as_deref())
                    .is_some_and(|(since, at)| at >= since),
            };
            if judged {
                add(
                    "no-version",
                    format!("{} root with no `{}` label", it.state.as_str(), axis.prefix),
                );
            }
        }
        if let Some((kind, detail)) = policy.judge(it, &family) {
            add(kind, detail.into());
        }
    }
    out
}

fn descendants<'a>(n: u64, kids: &BTreeMap<u64, Vec<&'a Item>>) -> Vec<&'a Item> {
    let (mut out, mut seen) = (Vec::new(), HashSet::from([n]));
    let mut stack: Vec<&Item> = kids.get(&n).cloned().unwrap_or_default();
    while let Some(c) = stack.pop() {
        if seen.insert(c.iid) {
            out.push(c);
            stack.extend(kids.get(&c.iid).into_iter().flatten());
        }
    }
    out
}

/// `kind` padded to 26, `#N`, two spaces, the detail; then the count.
pub fn render(findings: &[Finding]) -> Vec<String> {
    let mut lines: Vec<String> = findings
        .iter()
        .map(|f| format!("{:<26} #{}  {}", f.kind, f.iid, f.detail))
        .collect();
    lines.push(format!("{} anomalies", findings.len()));
    lines
}

pub fn to_json(findings: &[Finding]) -> Value {
    let list: Vec<Value> = findings
        .iter()
        .map(|f| json!({ "kind": f.kind, "item": f.iid, "detail": f.detail }))
        .collect();
    json!({ "version": JSON_VERSION, "findings": list })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::scheme::FrontMatter;
    use State::{Closed, Open};

    fn p(n: u64) -> String {
        format!("+++\nparent = {n}\n+++\n")
    }

    fn item(iid: u64, state: State, desc: &str, links: &[u64]) -> Item {
        let mut it = Item::new(iid, state, &format!("t{iid}"), desc);
        it.links = Some(links.to_vec());
        it
    }

    fn complete(items: &[Item]) -> Vec<Item> {
        let naming = derived::naming_index(items);
        let filled: Vec<String> = items
            .iter()
            .map(|it| match header::parse(&it.desc, &[]) {
                Ok(s) => {
                    let h = s.header.unwrap_or_default();
                    let e = derived::expected_in(&naming, it.iid);
                    header::with_header(&it.desc, &derived::rebuilt(&h, &e)).unwrap()
                }
                Err(_) => it.desc.clone(),
            })
            .collect();
        let mut out = items.to_vec();
        for (it, desc) in out.iter_mut().zip(filled) {
            it.desc = desc;
        }
        out
    }

    fn kinds(items: &[Item]) -> Vec<(&'static str, u64)> {
        check(&complete(items), &FrontMatter, &RootsOnly, &[])
            .iter()
            .map(|f| (f.kind, f.iid))
            .collect()
    }

    fn every(items: &[Item]) -> Vec<(&'static str, u64)> {
        check(&complete(items), &FrontMatter, &EveryParent, &[])
            .iter()
            .map(|f| (f.kind, f.iid))
            .collect()
    }

    fn versioned(items: &[Item]) -> Vec<(&'static str, u64)> {
        check_with(
            &complete(items),
            &FrontMatter,
            &RootsOnly,
            &[],
            &[],
            Some(VersionAxis {
                prefix: "target::",
                dropped: &["wontfix".into()],
            }),
        )
        .iter()
        .map(|f| (f.kind, f.iid))
        .collect()
    }

    fn labelled(mut it: Item, labels: &[&str]) -> Item {
        it.labels = labels.iter().map(|l| l.to_string()).collect();
        it
    }

    fn closed(iid: u64, at: Option<&str>, labels: &[&str]) -> Item {
        let mut it = labelled(item(iid, Closed, "", &[]), labels);
        it.closed_at = at.map(String::from);
        it
    }

    #[test]
    fn a_version_axis_reports_an_open_root_with_no_label_under_its_prefix() {
        let items = [
            labelled(item(1, Open, "", &[2]), &["target::v1"]),
            labelled(item(2, Open, &p(1), &[1]), &[]),
            labelled(item(3, Open, "", &[]), &["bug", "target", "area::web"]),
            labelled(item(4, Closed, "", &[]), &[]),
        ];
        assert_eq!(versioned(&items), [("no-version", 3)]);
    }

    #[test]
    fn a_closed_root_with_no_version_is_reported_once_a_versioned_root_has_closed() {
        let items = [
            closed(1, Some("2026-12-02T09:00:00Z"), &["target::v1"]),
            closed(2, Some("2026-12-02T10:00:00Z"), &["bug"]),
        ];
        assert_eq!(versioned(&items), [("no-version", 2)]);
        assert!(versioned(&items[1..]).is_empty());
    }

    #[test]
    fn a_closed_root_is_judged_from_the_moment_the_first_versioned_root_closed() {
        let items = [
            closed(1, Some("2026-12-02T12:00:00Z"), &["target::v2"]),
            closed(2, Some("2026-12-02T09:00:00Z"), &["target::v1"]),
            closed(3, Some("2026-12-02T08:59:59Z"), &[]),
            closed(4, Some("2026-12-02T09:00:00Z"), &[]),
            closed(5, Some("2026-12-02T10:00:00Z"), &[]),
        ];
        assert_eq!(versioned(&items), [("no-version", 4), ("no-version", 5)]);
    }

    #[test]
    fn a_child_is_never_judged_and_its_label_starts_nothing() {
        let child = |mut it: Item| {
            (it.desc, it.links) = (p(1), Some(vec![1]));
            it
        };
        let items = [
            labelled(item(1, Open, "", &[2, 3, 6]), &["target::v1"]),
            child(closed(2, Some("2026-12-01T09:00:00Z"), &["target::v1"])),
            child(closed(3, Some("2026-12-04T09:00:00Z"), &[])),
            closed(4, Some("2026-12-02T09:00:00Z"), &[]),
            closed(5, Some("2026-12-03T09:00:00Z"), &["target::v1"]),
            child(item(6, Open, "", &[])),
        ];
        assert_eq!(versioned(&items), []);
    }

    #[test]
    fn a_closed_root_with_a_dropped_label_needs_no_version_and_an_open_one_does() {
        let items = [
            closed(1, Some("2026-12-02T09:00:00Z"), &["target::v1"]),
            closed(2, Some("2026-12-02T10:00:00Z"), &["bug", "wontfix"]),
            closed(3, Some("2026-12-02T10:00:00Z"), &["wontfix-later"]),
            labelled(item(4, Open, "", &[]), &["wontfix"]),
        ];
        assert_eq!(versioned(&items), [("no-version", 3), ("no-version", 4)]);
    }

    #[test]
    fn a_closing_date_not_recorded_is_neither_judged_nor_a_start() {
        let items = [
            closed(1, None, &["target::v1"]),
            closed(2, Some("2026-12-02T10:00:00Z"), &[]),
            closed(3, None, &[]),
        ];
        assert_eq!(versioned(&items), []);
        let mut items = items.to_vec();
        items.push(closed(4, Some("2026-12-02T09:00:00Z"), &["target::v1"]));
        assert_eq!(versioned(&items), [("no-version", 2)]);
    }

    #[test]
    fn an_open_root_with_a_version_starts_nothing() {
        let mut reopened = labelled(item(1, Open, "", &[]), &["target::v1"]);
        reopened.closed_at = Some("2026-12-02T09:00:00Z".into());
        let items = [reopened, closed(2, Some("2026-12-02T10:00:00Z"), &[])];
        assert_eq!(versioned(&items), []);
    }

    #[test]
    fn without_a_version_axis_a_root_needs_no_label() {
        let items = [
            closed(1, Some("2026-12-02T09:00:00Z"), &["target::v1"]),
            closed(2, Some("2026-12-02T10:00:00Z"), &[]),
            labelled(item(3, Open, "", &[]), &[]),
        ];
        assert!(kinds(&items).is_empty());
    }

    #[test]
    fn every_parent_holds_a_closed_slice_to_its_open_child_at_any_depth() {
        let items = [
            item(1, Open, "", &[2]),
            item(2, Closed, &p(1), &[1, 3]),
            item(3, Open, &p(2), &[2]),
        ];
        assert_eq!(
            every(&items),
            [
                ("open-parent-all-closed", 1),
                ("closed-parent-open-child", 2)
            ]
        );
    }

    #[test]
    fn every_parent_reports_an_open_parent_whose_children_are_all_closed() {
        let items = [
            item(1, Open, "", &[2]),
            item(2, Open, &p(1), &[1, 3]),
            item(3, Closed, &p(2), &[2]),
        ];
        assert_eq!(every(&items), [("open-parent-all-closed", 2)]);
    }

    #[test]
    fn every_parent_judges_direct_children_only() {
        let items = [
            item(1, Closed, "", &[2]),
            item(2, Closed, &p(1), &[1, 3]),
            item(3, Open, &p(2), &[2]),
        ];
        assert_eq!(every(&items), [("closed-parent-open-child", 2)]);
    }

    #[test]
    fn every_parent_leaves_a_consistent_tree_and_a_childless_item_alone() {
        let items = [
            item(1, Open, "", &[2]),
            item(2, Open, &p(1), &[1]),
            item(4, Closed, "", &[]),
        ];
        assert!(every(&items).is_empty());
    }

    #[test]
    fn a_linked_tree_with_an_open_child_under_an_open_root_is_clean() {
        assert!(kinds(&[item(1, Open, "", &[2]), item(2, Open, &p(1), &[1])]).is_empty());
    }

    #[test]
    fn a_header_out_of_form_is_reported_with_its_reason() {
        let found = check(
            &[
                item(1, Open, "", &[]),
                item(2, Open, "+++\nparnet = 1\n+++\n", &[]),
                item(3, Open, "+++\nparent = #1\n+++\n", &[]),
                item(4, Open, "+++\n[extra]\nmarker = \"x\"\n+++\n", &[]),
            ],
            &FrontMatter,
            &RootsOnly,
            &[],
        );
        let got: Vec<(&str, u64)> = found.iter().map(|f| (f.kind, f.iid)).collect();
        assert_eq!(got, [("header", 2), ("header", 3), ("header", 4)]);
        assert!(found[0].detail.contains("parnet"), "{}", found[0].detail);
        let declared = ["marker".to_string()];
        let found = check(
            &[item(4, Open, "+++\n[extra]\nmarker = \"x\"\n+++\n", &[])],
            &FrontMatter,
            &RootsOnly,
            &declared,
        );
        assert!(found.is_empty(), "{found:?}");
    }

    #[test]
    fn a_header_naming_the_item_itself_is_reported() {
        for (desc, key) in [
            ("+++\nfrom = 2\n+++\n", "`from`"),
            ("+++\nrelated = [1, 2]\n+++\n", "`related`"),
            ("+++\nblocked_by = [2]\n+++\n", "`blocked_by`"),
        ] {
            let found = check(
                &[item(1, Open, "", &[]), item(2, Open, desc, &[])],
                &FrontMatter,
                &RootsOnly,
                &[],
            );
            assert!(
                found
                    .iter()
                    .any(|f| f.kind == "header" && f.iid == 2 && f.detail.contains(key)),
                "{desc:?}: {found:?}"
            );
        }
    }

    fn explained() -> Vec<Item> {
        vec![
            item(1, Open, "", &[2]),
            item(
                2,
                Open,
                "+++\nparent = 1\nfrom = 3\nblocked_by = [5]\n+++\n",
                &[1, 3, 4, 5],
            ),
            item(3, Open, "", &[2]),
            item(4, Open, "+++\nrelated = [2]\n+++\n", &[2]),
            item(5, Open, "", &[2]),
        ]
    }

    #[test]
    fn a_derived_list_that_disagrees_with_the_truth_is_reported_with_both_lists() {
        let items = [
            item(1, Open, "+++\nchildren = [2, 9]\n+++\n", &[2, 3]),
            item(2, Open, &p(1), &[1]),
            item(
                3,
                Open,
                "+++\nparent = 1\nblocked_by = [4]\nrelated = [5]\n+++\n",
                &[1, 4, 5],
            ),
            item(4, Open, "", &[3]),
            item(5, Open, "+++\nrelated = [3]\n+++\n", &[3]),
        ];
        let found = check(&items, &FrontMatter, &RootsOnly, &[]);
        let got: Vec<String> = found
            .iter()
            .filter(|f| f.kind == "derived")
            .map(|f| format!("#{} {}", f.iid, f.detail))
            .collect();
        assert_eq!(
            got,
            [
                "#1 `children` holds [#2, #9], the truth gives [#2, #3]; gltree sync 1 rewrites it",
                "#4 `blocks` holds [], the truth gives [#3]; gltree sync 4 rewrites it",
            ]
        );
        let mut one_end = items.to_vec();
        one_end[4].desc = String::new();
        let found = check(&complete(&one_end[..3]), &FrontMatter, &RootsOnly, &[]);
        assert!(found.iter().all(|f| f.kind != "derived"), "{found:?}");
        let found = check(&one_end, &FrontMatter, &RootsOnly, &[]);
        assert!(
            found.iter().any(|f| f.kind == "derived"
                && f.iid == 5
                && f.detail
                    .contains("`related` holds [], the truth gives [#3]")),
            "{found:?}"
        );
    }

    #[test]
    fn a_tracker_whose_every_link_is_explained_is_clean() {
        assert!(kinds(&explained()).is_empty(), "{:?}", kinds(&explained()));
    }

    #[test]
    fn a_link_no_reference_explains_is_stray_once_at_the_lower_number() {
        for (at, desc) in [
            (1, "+++\nparent = 1\nblocked_by = [5]\n+++\n"),
            (3, "+++\nparent = 1\nfrom = 3\n+++\n"),
        ] {
            let mut items = explained();
            items[1].desc = desc.into();
            let got = kinds(&items);
            assert_eq!(got, [("stray-link", 2)], "{at}: {got:?}");
        }
        let mut items = explained();
        items[3].desc = String::new();
        assert_eq!(kinds(&items), [("stray-link", 2)]);
    }

    #[test]
    fn a_reference_without_its_link_names_its_key() {
        let mut items = explained();
        items[1].links = Some(vec![1, 4]);
        items[2].links = Some(vec![]);
        items[4].links = Some(vec![]);
        let found = check(&complete(&items), &FrontMatter, &RootsOnly, &[]);
        let got: Vec<String> = found
            .iter()
            .map(|f| format!("{} #{} {}", f.kind, f.iid, f.detail))
            .collect();
        assert_eq!(
            got,
            [
                "unlinked #2 no relates_to link to #3, named by `from`",
                "unlinked #2 no relates_to link to #5, named by `blocked_by`"
            ]
        );
    }

    #[test]
    fn a_reference_to_an_item_that_does_not_exist() {
        let items = [item(
            2,
            Open,
            "+++\nfrom = 98\nrelated = [99]\n+++\n",
            &[98, 99],
        )];
        let found = check(&complete(&items), &FrontMatter, &RootsOnly, &[]);
        let got: Vec<(&str, &str)> = found.iter().map(|f| (f.kind, f.detail.as_str())).collect();
        assert_eq!(
            got,
            [
                (
                    "missing-reference",
                    "`from` names #98, which does not exist"
                ),
                (
                    "missing-reference",
                    "`related` names #99, which does not exist"
                )
            ]
        );
    }

    #[test]
    fn a_blocker_cycle_is_reported_on_every_item_in_it_and_a_chain_is_not() {
        let items = [
            item(1, Open, "+++\nblocked_by = [2]\n+++\n", &[2, 3]),
            item(2, Open, "+++\nblocked_by = [3]\n+++\n", &[1, 3]),
            item(3, Open, "+++\nblocked_by = [1]\n+++\n", &[1, 2]),
        ];
        assert_eq!(
            kinds(&items),
            [
                ("blocker-cycle", 1),
                ("blocker-cycle", 2),
                ("blocker-cycle", 3)
            ]
        );
        let chain = [
            item(1, Open, "+++\nblocked_by = [2]\n+++\n", &[2]),
            item(2, Open, "+++\nblocked_by = [3]\n+++\n", &[1, 3]),
            item(3, Open, "", &[2]),
        ];
        assert!(kinds(&chain).is_empty());
    }

    #[test]
    fn a_body_still_opening_with_a_first_line_head_is_reported() {
        let items = [
            item(1, Open, "", &[2]),
            item(
                2,
                Open,
                "+++\nparent = 1\n+++\n\nBlocked by: #1\nbody",
                &[1],
            ),
            item(3, Open, "Parent: #1\n\nbody", &[]),
            item(4, Open, "Parent: #1 is quoted here", &[]),
        ];
        assert_eq!(kinds(&items), [("old-header", 2), ("old-header", 3)]);
        let own = [item(5, Open, "Origin: #1\n\nbody", &[])];
        assert!(kinds(&own).is_empty());
        let found = check_with(
            &own,
            &FrontMatter,
            &RootsOnly,
            &[],
            &["Origin".into()],
            None,
        );
        assert_eq!(found.len(), 1, "{found:?}");
        assert_eq!(found[0].kind, "old-header");
    }

    #[test]
    fn an_old_first_line_makes_no_parent() {
        assert_eq!(
            kinds(&[item(1, Open, "", &[]), item(2, Open, "Parent: #1", &[])]),
            [("old-header", 2)]
        );
    }

    #[test]
    fn a_leftover_task() {
        let mut t = item(2, Open, "", &[]);
        t.kind = "task".into();
        assert_eq!(kinds(&[t]), [("task", 2)]);
    }

    #[test]
    fn a_parent_that_does_not_exist() {
        assert_eq!(
            kinds(&[item(2, Open, &p(99), &[99])]),
            [("missing-parent", 2)]
        );
    }

    #[test]
    fn a_parent_without_its_link_but_only_where_links_were_recorded() {
        assert_eq!(
            kinds(&[item(1, Open, "", &[]), item(2, Open, &p(1), &[])]),
            [("unlinked", 2)]
        );
        let mut a = Item::new(1, Open, "t1", "");
        let mut b = Item::new(2, Open, "t2", &p(1));
        a.links = None;
        b.links = None;
        assert!(kinds(&[a, b]).is_empty());
    }

    #[test]
    fn a_cycle_is_reported_on_every_item_in_it() {
        let items = [item(1, Open, &p(2), &[2]), item(2, Open, &p(1), &[1])];
        assert_eq!(kinds(&items), [("cycle", 1), ("cycle", 2)]);
    }

    #[test]
    fn a_closed_root_with_an_open_grandchild_is_reported_at_the_root() {
        let items = [
            item(1, Closed, "", &[2]),
            item(2, Closed, &p(1), &[1, 3]),
            item(3, Open, &p(2), &[2]),
        ];
        assert_eq!(kinds(&items), [("closed-parent-open-child", 1)]);
    }

    #[test]
    fn an_open_root_whose_every_descendant_is_closed_is_reported() {
        let items = [item(1, Open, "", &[2]), item(2, Closed, &p(1), &[1])];
        assert_eq!(kinds(&items), [("open-parent-all-closed", 1)]);
    }

    #[test]
    fn under_roots_only_a_closed_child_over_an_open_one_is_normal() {
        let items = [
            item(1, Open, "", &[2]),
            item(2, Closed, &p(1), &[1, 3]),
            item(3, Open, &p(2), &[2]),
        ];
        assert!(kinds(&items).is_empty());
    }

    #[test]
    fn an_item_under_a_missing_parent_is_not_held_to_the_root_rule() {
        let items = [
            item(2, Closed, &p(99), &[99, 3]),
            item(3, Open, &p(2), &[2]),
        ];
        assert_eq!(kinds(&items), [("missing-parent", 2)]);
    }

    #[test]
    fn findings_come_by_number_and_header_first() {
        let mut t = item(5, Open, "+++\nparnet = 1\n+++\n", &[]);
        t.kind = "task".into();
        let items = [item(1, Open, "", &[]), t];
        assert_eq!(kinds(&items), [("header", 5), ("task", 5)]);
    }

    #[test]
    fn the_text_lines_pad_the_kind_and_count_the_findings() {
        let f = [Finding {
            kind: "missing-parent",
            iid: 2,
            detail: "#99 does not exist".into(),
        }];
        assert_eq!(
            render(&f),
            [
                "missing-parent             #2  #99 does not exist",
                "1 anomalies"
            ]
        );
        assert_eq!(render(&[]), ["0 anomalies"]);
    }

    #[test]
    fn json_lists_kind_item_and_detail_under_a_version() {
        let f = [Finding {
            kind: "cycle",
            iid: 3,
            detail: "d".into(),
        }];
        assert_eq!(
            to_json(&f),
            json!({ "version": 1, "findings": [{ "kind": "cycle", "item": 3, "detail": "d" }] })
        );
    }
}
