//! Turning a tracker written in the first-line format into headers (ADR-0004): the old head's
//! key lines become the header, the lists derived on the other ends are filled, and every
//! reference gets its link. The only reader of the old format left: `check` reports what it reads.

use crate::core::derived;
use crate::core::header::{self, Header};
use crate::core::item::Item;
use crate::tracker::{Error, Tracker};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet, HashMap};

/// The version of the JSON shape `to_json` prints.
pub const JSON_VERSION: u32 = 2;

/// The words a repo's old head used for `from` and `related`; `Parent`, `Blocked by` and
/// `Depends on` are the format's own.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Words {
    pub from: Vec<String>,
    pub related: Vec<String>,
}

impl Default for Words {
    fn default() -> Self {
        Words {
            from: vec!["From".into()],
            related: vec!["Related".into()],
        }
    }
}

impl Words {
    /// The words of the repo config's `old_head_keys`, which does not say whether one stands for
    /// `from` or `related`: they tell a head line, not where it moves.
    pub fn of_old_head_keys(keys: &[String]) -> Self {
        let mut words = Words::default();
        words.related.extend_from_slice(keys);
        words
    }
}

/// One item the migration changes: the old head's lines, the description before and after,
/// and what moved.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Change {
    pub iid: u64,
    pub old_head: Vec<String>,
    pub before: String,
    pub after: String,
    pub kinds: Vec<&'static str>,
}

/// Why an old head is a person's to decide.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Why {
    /// Its `Parent` or `From` lines name more than one number.
    MoreThanOneNumber,
    /// A `Parent` line gives a reason.
    ParentWithAReason,
    /// A line names the item itself.
    NamesItself,
}

impl Why {
    fn text(self) -> &'static str {
        match self {
            Why::MoreThanOneNumber => "Parent and From take one number each",
            Why::ParentWithAReason => "Parent takes no reason",
            Why::NamesItself => "an item cannot name itself",
        }
    }
}

/// One item the migration leaves as it is for a person: why, and the old head's lines in
/// question.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Undecided {
    pub iid: u64,
    pub whys: BTreeSet<Why>,
    pub lines: Vec<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Plan {
    pub changes: Vec<Change>,
    pub undecided: Vec<Undecided>,
    /// Links the references need and the tracker lacks, each pair once, lower number first.
    pub links: Vec<(u64, u64)>,
}

fn in_parentheses(before: &str, after: &str) -> bool {
    let open = before.chars().fold(0usize, |depth, c| match c {
        '(' => depth + 1,
        ')' => depth.saturating_sub(1),
        _ => depth,
    });
    open > 0 && after.contains(')')
}

fn next_number(text: &str) -> Option<(&str, &str, &str)> {
    let word = |c: char| c.is_ascii_alphanumeric();
    text.match_indices('#').find_map(|(at, _)| {
        let (before, after) = (&text[..at], &text[at + 1..]);
        let d = after.chars().take_while(char::is_ascii_digit).count();
        let (digits, rest) = after.split_at(d);
        let names_an_issue = digits.bytes().any(|b| b != b'0')
            && !before.ends_with(|c| c == '&' || word(c))
            && !rest.starts_with(word)
            && !in_parentheses(before, rest);
        names_an_issue.then_some((before, digits, rest))
    })
}

fn numbers(value: &str) -> Option<Vec<(u64, &str)>> {
    let (before, digits, mut rest) = next_number(value.trim())?;
    if !before.is_empty() {
        return None;
    }
    let mut n = digits.parse().ok()?;
    let mut found = Vec::new();
    while let Some((text, digits, after)) = next_number(rest) {
        found.push((n, text));
        (n, rest) = (digits.parse().ok()?, after);
    }
    found.push((n, rest));
    Some(found)
}

const SEPARATORS: [char; 6] = [',', '·', ';', ':', '—', '–'];
const JOINERS: [char; 3] = ['-', '/', '.'];
const QUOTES: &str = "\"'“”‘’«»「」『』";

fn of_a_reason(c: char) -> bool {
    c.is_alphanumeric() || c == '+' || QUOTES.contains(c)
}

fn stands_apart(word: &str, parenthesis: char) -> bool {
    !word.is_empty() && !word.contains(|c| c == parenthesis || of_a_reason(c))
}

fn after_mark(text: &str) -> Option<&str> {
    let (word, after) = text.split_at(text.find(char::is_whitespace).unwrap_or(text.len()));
    if stands_apart(word, '(') {
        return Some(after);
    }
    let rest = text.trim_start_matches(JOINERS);
    text.strip_prefix(SEPARATORS)
        .or_else(|| (rest != text && !rest.starts_with(char::is_alphanumeric)).then_some(rest))
}

fn before_mark(text: &str) -> Option<&str> {
    let before = text.trim_end_matches(|c: char| !c.is_whitespace());
    if stands_apart(&text[before.len()..], ')') {
        return Some(before);
    }
    let rest = text.trim_end_matches(JOINERS);
    text.strip_suffix(SEPARATORS)
        .or_else(|| (rest != text && !rest.ends_with(char::is_alphanumeric)).then_some(rest))
}

fn without_separators(text: &str) -> &str {
    let mut text = text.trim();
    while let Some(rest) = after_mark(text) {
        text = rest.trim_start();
    }
    while let Some(rest) = before_mark(text) {
        text = rest.trim_end();
    }
    text
}

fn inside_parentheses(text: &str) -> Option<&str> {
    let inner = text.strip_prefix('(')?.strip_suffix(')')?;
    let left_open = inner.chars().try_fold(0usize, |depth, c| match c {
        '(' => Some(depth + 1),
        ')' => depth.checked_sub(1),
        _ => Some(depth),
    });
    (left_open == Some(0)).then_some(inner)
}

fn reason(text: &str) -> &str {
    let text = without_separators(text).trim_end_matches('.').trim_end();
    let inner = inside_parentheses(text).unwrap_or(text).trim();
    inner.trim_end_matches('.').trim_end()
}

fn note(found: &[(u64, &str)]) -> Option<String> {
    let reasons: Vec<(u64, &str)> = found
        .iter()
        .map(|&(n, text)| (n, reason(text)))
        .filter(|(_, reason)| !reason.is_empty())
        .collect();
    match reasons[..] {
        [] => None,
        [(_, reason)] => Some(reason.to_string()),
        _ => {
            let each: Vec<String> = reasons.iter().map(|(n, r)| format!("#{n}: {r}")).collect();
            Some(each.join("; "))
        }
    }
}

enum Line {
    Ref(&'static str, BTreeSet<u64>, Option<String>),
    Extra(String, String),
}

fn read_line(line: &str, words: &Words, extra_keys: &[String]) -> Option<Line> {
    let (key, value) = line.split_once(": ")?;
    let extra = key.to_lowercase().replace(' ', "_");
    if extra_keys.contains(&extra) {
        return Some(Line::Extra(extra, value.trim().to_string()));
    }
    let name = match key {
        "Parent" => "parent",
        "Blocked by" | "Depends on" => "blocked_by",
        k if words.from.iter().any(|w| w == k) => "from",
        k if words.related.iter().any(|w| w == k) => "related",
        _ => return None,
    };
    let found = numbers(value)?;
    let ns: BTreeSet<u64> = found.iter().map(|&(n, _)| n).collect();
    let reads_on = found[0].1.trim_start().starts_with(of_a_reason);
    if name == "parent" && ns.len() == 1 && reads_on {
        return None;
    }
    Some(Line::Ref(name, ns, note(&found)))
}

/// The first line of `body` where the migration would move it or leave it for a person to decide.
pub fn old_head<'a>(body: &'a str, words: &Words, extra_keys: &[String]) -> Option<&'a str> {
    let line = body
        .split('\n')
        .map(|l| l.trim_end_matches('\r'))
        .find(|l| !l.trim().is_empty())?;
    read_line(line, words, extra_keys).map(|_| line)
}

type Lines = Vec<(&'static str, String)>;

/// What an old head gives.
#[derive(Debug, Clone, PartialEq)]
pub enum OldHead<'a> {
    /// The header, the head's lines, and the body after them.
    Moves(Header, Lines, &'a str),
    /// Why a person decides, and the lines in question.
    Undecided(BTreeSet<Why>, Vec<String>),
}

struct HeadLine<'a> {
    key: &'static str,
    text: &'a str,
    numbers: BTreeSet<u64>,
    reason: bool,
}

fn for_a_person<'a>(
    iid: u64,
    head: &[HeadLine],
    named: &BTreeMap<&str, BTreeSet<u64>>,
) -> Option<OldHead<'a>> {
    let mut whys = BTreeSet::new();
    let mut lines = Vec::new();
    for line in head {
        let takes_one = matches!(line.key, "parent" | "from");
        let of_line: Vec<Why> = [
            (
                Why::MoreThanOneNumber,
                takes_one && named[line.key].len() > 1,
            ),
            (Why::ParentWithAReason, line.key == "parent" && line.reason),
            (Why::NamesItself, line.numbers.contains(&iid)),
        ]
        .into_iter()
        .filter_map(|(why, holds)| holds.then_some(why))
        .collect();
        if !of_line.is_empty() {
            whys.extend(of_line);
            lines.push(line.text.to_string());
        }
    }
    (!whys.is_empty()).then_some(OldHead::Undecided(whys, lines))
}

/// The old head item `iid`'s description opens with, or holds right under a header of derived
/// lists alone, which stay in the header it gives; `None` where there is none, or where the header
/// holds anything else. `related` is taken as a derived list here: whether each number in it is
/// mirrored is the caller's to tell.
pub fn read_head<'a>(
    iid: u64,
    split: &header::Split<'a>,
    words: &Words,
    extra_keys: &[String],
) -> Option<OldHead<'a>> {
    let desc = split.body;
    let mut h = split.header.clone().unwrap_or_default();
    let derived_alone = Header {
        children: h.children.clone(),
        blocks: h.blocks.clone(),
        related: h.related.clone(),
        ..Header::default()
    };
    if h != derived_alone {
        return None;
    }
    let (mut end, mut at) = (None, 0);
    let mut head: Vec<HeadLine> = Vec::new();
    let mut named: BTreeMap<&str, BTreeSet<u64>> = BTreeMap::new();
    for raw in desc.split_inclusive('\n') {
        let text = raw.trim_end_matches(['\r', '\n']);
        at += raw.len();
        if text.trim().is_empty() {
            continue;
        }
        let Some(read) = read_line(text, words, extra_keys) else {
            break;
        };
        let (key, numbers, reason) = match read {
            Line::Ref(key, numbers, note) => {
                named.entry(key).or_default().extend(&numbers);
                let reason = note.is_some();
                if let Some(n) = note {
                    let slot = h.notes.entry(key.to_string()).or_default();
                    if !slot.is_empty() {
                        slot.push_str("; ");
                    }
                    slot.push_str(&n);
                }
                (key, numbers, reason)
            }
            Line::Extra(key, value) => {
                h.extra.insert(key, toml::Value::String(value));
                ("extra", BTreeSet::new(), false)
            }
        };
        head.push(HeadLine {
            key,
            text,
            numbers,
            reason,
        });
        end = Some(at);
    }
    let end = end?;
    if let Some(undecided) = for_a_person(iid, &head, &named) {
        return Some(undecided);
    }
    named.entry("related").or_default().extend(&h.related);
    let mut take = |key| named.remove(key).into_iter().flatten();
    (h.parent, h.from) = (take("parent").next(), take("from").next());
    h.related = take("related").collect();
    h.blocked_by = take("blocked_by").collect();
    if h.from.is_some() && h.from == h.parent {
        if let Some(n) = h.notes.remove("from") {
            h.notes.entry("parent".into()).or_insert(n);
        }
        h.from = None;
    }
    let lines = head.iter().map(|l| (l.key, l.text.to_string())).collect();
    let body = desc[end..].trim_start_matches(['\r', '\n']);
    Some(OldHead::Moves(h, lines, body))
}

type WaitsOn = BTreeMap<u64, Vec<u64>>;

fn on_a_ring(iid: u64, open: &BTreeSet<u64>, waits_on: &WaitsOn) -> bool {
    let mut seen = BTreeSet::new();
    let mut next = vec![iid];
    while let Some(n) = next.pop() {
        for &m in waits_on[&n].iter().filter(|m| open.contains(m)) {
            if m == iid {
                return true;
            }
            if seen.insert(m) {
                next.push(m);
            }
        }
    }
    false
}

fn undecided_among(waits_on: &WaitsOn) -> BTreeSet<u64> {
    let mut listed = BTreeSet::new();
    let mut open: BTreeSet<u64> = waits_on.keys().copied().collect();
    while !open.is_empty() {
        let waits = |n: &u64, on: &BTreeSet<u64>| waits_on[n].iter().any(|m| on.contains(m));
        open.retain(|n| !waits(n, &listed));
        let mut now: BTreeSet<u64> = open.iter().copied().filter(|n| !waits(n, &open)).collect();
        if now.is_empty() {
            now = open
                .iter()
                .copied()
                .filter(|&n| on_a_ring(n, &open, waits_on))
                .collect();
        }
        open.retain(|n| !now.contains(n));
        listed.extend(now);
    }
    listed
}

fn read_heads<'a>(
    items: &'a [Item],
    words: &Words,
    extra_keys: &[String],
) -> Vec<Option<OldHead<'a>>> {
    let naming = derived::naming_index(items);
    let in_form: BTreeMap<u64, header::Split> = items
        .iter()
        .filter_map(|it| Some((it.iid, header::parse(&it.desc, extra_keys).ok()?)))
        .collect();
    let mut waits_on = WaitsOn::new();
    let mut heads: BTreeMap<u64, OldHead> = BTreeMap::new();
    for (&iid, split) in &in_form {
        let Some(head) = read_head(iid, split, words, extra_keys) else {
            continue;
        };
        let mut unmirrored = split.header.clone().unwrap_or_default().related;
        if !unmirrored.is_empty() {
            let mirrored = derived::expected_in(&naming, iid).related_in;
            unmirrored.retain(|n| !mirrored.contains(n));
        }
        if unmirrored
            .iter()
            .all(|n| *n != iid && in_form.contains_key(n))
        {
            waits_on.insert(iid, unmirrored);
            heads.insert(iid, head);
        }
    }
    let undecided = |iid: &u64| matches!(heads[iid], OldHead::Undecided(..));
    let listed = undecided_among(
        &waits_on
            .iter()
            .filter(|(iid, _)| undecided(iid))
            .map(|(iid, on)| (*iid, on.clone()))
            .collect(),
    );
    heads.retain(|iid, head| match head {
        OldHead::Undecided(..) => listed.contains(iid),
        OldHead::Moves(..) => !waits_on[iid].iter().any(|n| listed.contains(n)),
    });
    items.iter().map(|it| heads.remove(&it.iid)).collect()
}

/// The migration of `items`: each old head turned into a header, then every derived list filled
/// over the whole set, then the links the references lack. An item whose head needs a decision
/// keeps its description. In an item already in form only the derived lists change, so planning a
/// migrated tracker gives an empty plan.
pub fn plan(items: &[Item], words: &Words, extra_keys: &[String]) -> Result<Plan, Error> {
    let mut heads: HashMap<u64, Lines> = HashMap::new();
    let mut plan = Plan::default();
    let mut migrated: Vec<Item> = Vec::new();
    for (it, head) in items.iter().zip(read_heads(items, words, extra_keys)) {
        let mut it = it.clone();
        match head {
            Some(OldHead::Moves(h, lines, body)) => {
                let text = header::with_header(body, &h)
                    .map_err(|e| Error::malformed(format!("#{}'s description", it.iid), e))?;
                heads.insert(it.iid, lines);
                it.desc = text;
            }
            Some(OldHead::Undecided(whys, lines)) => {
                plan.undecided.push(Undecided {
                    iid: it.iid,
                    whys,
                    lines,
                });
            }
            None => {}
        }
        migrated.push(it);
    }
    let undecided: BTreeSet<u64> = plan.undecided.iter().map(|u| u.iid).collect();
    let naming = derived::naming_index(&migrated);
    let finals: Vec<(u64, String)> = migrated
        .iter()
        .map(|it| {
            let kept = || (it.iid, it.desc.clone());
            if undecided.contains(&it.iid) {
                return kept();
            }
            let Ok(split) = header::parse(&it.desc, extra_keys) else {
                return kept();
            };
            let h = split.header.unwrap_or_default();
            let r = derived::rebuilt(&h, &derived::expected_in(&naming, it.iid));
            (
                it.iid,
                header::with_header(&it.desc, &r).unwrap_or_else(|_| it.desc.clone()),
            )
        })
        .collect();
    let before: HashMap<u64, &Item> = items.iter().map(|it| (it.iid, it)).collect();
    let mut pairs: BTreeSet<(u64, u64)> = BTreeSet::new();
    for (iid, after) in &finals {
        let old = before[iid];
        for (_, m) in header::refs_of(after) {
            let linked = old.links.as_ref().is_some_and(|l| l.contains(&m));
            let known = before.contains_key(&m);
            if !linked && known && m != *iid && old.links.is_some() {
                pairs.insert((m.min(*iid), m.max(*iid)));
            }
        }
        if *after == old.desc {
            continue;
        }
        let head = heads.remove(iid).unwrap_or_default();
        let (keys, old_head): (BTreeSet<&str>, Vec<String>) = head.into_iter().unzip();
        let mut kinds = Vec::new();
        if let Ok(header::Split {
            header: Some(h), ..
        }) = header::parse(after, extra_keys)
        {
            kinds.extend(keys);
            if !h.notes.is_empty() && !old_head.is_empty() {
                kinds.push("notes");
            }
            if !h.children.is_empty() || !h.blocks.is_empty() || old_head.is_empty() {
                kinds.push("derived");
            }
        }
        plan.changes.push(Change {
            iid: *iid,
            old_head,
            before: old.desc.clone(),
            after: after.clone(),
            kinds,
        });
    }
    plan.changes.sort_by_key(|c| c.iid);
    plan.undecided.sort_by_key(|u| u.iid);
    plan.links = pairs.into_iter().collect();
    Ok(plan)
}

/// `items` with the plan's descriptions and links applied, as the tracker will read after `apply`.
pub fn applied(items: &[Item], plan: &Plan) -> Vec<Item> {
    let after: HashMap<u64, &str> = plan
        .changes
        .iter()
        .map(|c| (c.iid, c.after.as_str()))
        .collect();
    let mut out = items.to_vec();
    for it in &mut out {
        if let Some(a) = after.get(&it.iid) {
            it.desc = (*a).to_string();
        }
        for &(a, b) in &plan.links {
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
    }
    out
}

/// Writes the plan: every description, then every link. A failure names what is left.
pub fn apply(tracker: &dyn Tracker, plan: &Plan) -> Result<(), Error> {
    for (i, c) in plan.changes.iter().enumerate() {
        tracker.set_desc(c.iid, &c.after).map_err(|e| {
            Error::Unfinished(format!(
                "{i} of {} items written, then #{} failed ({e}); fix what it names, then run migrate --apply again",
                plan.changes.len(),
                c.iid
            ))
        })?;
    }
    for (i, &(a, b)) in plan.links.iter().enumerate() {
        tracker.add_link(a, b).map_err(|e| {
            Error::Unfinished(format!(
                "every item written and {i} of {} links made, then #{a} and #{b} failed ({e}); fix what it names, then run migrate --apply again",
                plan.links.len()
            ))
        })?;
    }
    Ok(())
}

/// Counts by kind of change: items per kind, items and links in all, and the items that need a
/// decision where there are any.
pub fn counts(plan: &Plan) -> BTreeMap<&'static str, usize> {
    let mut m = BTreeMap::new();
    for c in &plan.changes {
        for k in &c.kinds {
            *m.entry(*k).or_insert(0) += 1;
        }
    }
    m.insert("items", plan.changes.len());
    m.insert("links", plan.links.len());
    if !plan.undecided.is_empty() {
        m.insert("undecided", plan.undecided.len());
    }
    m
}

/// Each change as its old head (`- `) and its new block (`+ `), then the links, the items
/// that need a decision and the counts.
pub fn render(plan: &Plan, applied: bool) -> Vec<String> {
    let mut lines = Vec::new();
    for c in &plan.changes {
        lines.push(format!("#{} ({})", c.iid, c.kinds.join(", ")));
        for l in &c.old_head {
            lines.push(format!("  - {l}"));
        }
        let block = header::render(&header::loose(&c.after).header.unwrap_or_default());
        for l in block.lines() {
            lines.push(format!("  + {l}"));
        }
    }
    for (a, b) in &plan.links {
        lines.push(format!("link #{a} #{b}"));
    }
    for u in &plan.undecided {
        let whys: Vec<&str> = u.whys.iter().map(|why| why.text()).collect();
        lines.push(format!(
            "#{} needs a decision: {}; edit the old head, then run migrate again",
            u.iid,
            whys.join(", ")
        ));
        lines.extend(u.lines.iter().map(|l| format!("  ? {l}")));
    }
    let c = counts(plan);
    let list: Vec<String> = c.iter().map(|(k, v)| format!("{k} {v}")).collect();
    let verb = if applied { "written" } else { "dry run" };
    lines.push(format!("{verb}: {}", list.join(", ")));
    lines
}

pub fn to_json(plan: &Plan, applied: bool) -> Value {
    let changes: Vec<Value> = plan
        .changes
        .iter()
        .map(|c| json!({ "item": c.iid, "kinds": c.kinds, "old_head": c.old_head, "after": c.after }))
        .collect();
    let links: Vec<Value> = plan.links.iter().map(|(a, b)| json!([a, b])).collect();
    let undecided: Vec<Value> = plan
        .undecided
        .iter()
        .map(|u| json!({ "item": u.iid, "lines": u.lines }))
        .collect();
    json!({ "version": JSON_VERSION, "applied": applied, "counts": counts(plan), "changes": changes, "links": links, "undecided": undecided })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::item::State::Open;

    fn item(iid: u64, desc: &str, links: &[u64]) -> Item {
        let mut it = Item::new(iid, Open, &format!("t{iid}"), desc);
        it.links = Some(links.to_vec());
        it
    }

    fn words() -> Words {
        Words {
            from: vec!["From".into(), "출처".into()],
            related: vec!["Related".into(), "관련".into()],
        }
    }

    #[test]
    fn an_old_head_is_the_first_line_that_is_not_blank_with_a_word_or_a_key_the_caller_knows() {
        let own = Words::of_old_head_keys(&["Origin".into()]);
        let marker = ["marker".to_string()];
        for line in ["Parent: #12", "Origin: #649 (a find)", "Marker: K-1"] {
            assert_eq!(
                old_head(&format!("\r\n \n{line}\r\nbody"), &own, &marker),
                Some(line)
            );
        }
        for body in ["## Problem\nParent: #1", "x\n\nParent: #1", "\n", ""] {
            assert_eq!(old_head(body, &own, &marker), None, "{body}");
        }
        for body in ["Origin: #649", "Marker: K-1"] {
            assert_eq!(old_head(body, &Words::default(), &[]), None, "{body}");
        }
    }

    fn head(desc: &str) -> Option<(Header, Vec<String>, &str)> {
        let marker = ["marker".to_string()];
        let split = header::parse(desc, &marker).ok()?;
        match read_head(99, &split, &words(), &marker)? {
            OldHead::Moves(h, lines, body) => {
                Some((h, lines.into_iter().map(|(_, l)| l).collect(), body))
            }
            OldHead::Undecided(_, lines) => panic!("needs a decision: {lines:?}"),
        }
    }

    #[test]
    fn a_parent_line_and_a_blank_line_become_a_header() {
        let (h, lines, body) = head("Parent: #12\n\nBody.\nMore.").unwrap();
        assert_eq!(
            (h.parent, lines, body),
            (Some(12), vec!["Parent: #12".to_string()], "Body.\nMore.")
        );
    }

    #[test]
    fn key_lines_a_blank_line_split_off_the_top_join_the_head() {
        let (h, lines, body) =
            head("marker: K-1 (x)\r\n\r\nParent: #3\r\n\r\nBlocked by: #4, #2 (the store)\r\nBody")
                .unwrap();
        assert_eq!(h.parent, Some(3));
        assert_eq!(h.blocked_by, [2, 4]);
        assert_eq!(h.notes["blocked_by"], "the store");
        assert_eq!(h.extra["marker"].as_str(), Some("K-1 (x)"));
        assert_eq!(lines.len(), 3);
        assert_eq!(body, "Body");
    }

    #[test]
    fn the_repos_words_and_depends_on_are_read() {
        let (h, ..) =
            head("출처: #649 (후속 — #649 의 일부가 아님)\n관련: #7, #8\nDepends on: #9\n\nx")
                .unwrap();
        assert_eq!(
            (h.from, h.related.clone(), h.blocked_by.clone()),
            (Some(649), vec![7, 8], vec![9])
        );
        assert_eq!(h.notes["from"], "후속 — #649 의 일부가 아님");
        assert!(!h.notes.contains_key("related"));
    }

    #[test]
    fn every_number_on_a_list_line_is_read_whatever_stands_between_them() {
        let read = |line: &str| {
            let (h, ..) = head(&format!("{line}\n\nx")).unwrap();
            let ns = [h.blocked_by, h.related].concat();
            (ns, h.notes.into_values().next())
        };
        let with = |ns: &[u64], note: &str| (ns.to_vec(), Some(note.to_string()));
        assert_eq!(
            read("Blocked by: #4 (a), #5 (b)."),
            with(&[4, 5], "#4: a; #5: b")
        );
        assert_eq!(read("Related: #4 (a), #5"), with(&[4, 5], "a"));
        assert_eq!(
            read("Blocked by: #9 (the state) / #4 · #5 — the window"),
            with(&[4, 5, 9], "#9: the state; #5: the window")
        );
        assert_eq!(read("Related: #4, #5 / #6·#7"), (vec![4, 5, 6, 7], None));
    }

    fn note(line: &str) -> Option<String> {
        let (h, ..) = head(&format!("{line}\n\nx")).unwrap();
        h.notes.into_values().next()
    }

    #[test]
    fn a_note_is_the_reason_without_the_number_it_follows() {
        for (line, reason) in [
            (
                "From: #8 (found during the review)",
                "found during the review",
            ),
            ("Blocked by: #4 (the state).", "the state"),
            ("Blocked by: #4 (split from #7)", "split from #7"),
            ("Related: #4 (a (b))", "a (b)"),
            ("Related: #4 (a.), #5", "a"),
            ("Related: #4 (a) and (b)", "(a) and (b)"),
            ("Related: #4, #5 · code review", "code review"),
            ("Related: #4 (a)/#5", "a"),
            ("Related: #4 /api is slow", "/api is slow"),
            ("Related: #4 lives in src/", "lives in src/"),
        ] {
            assert_eq!(note(line).as_deref(), Some(reason), "{line}");
        }
    }

    #[test]
    fn a_dash_or_a_colon_between_a_number_and_its_reason_is_dropped() {
        let cases = [
            ("From: #8 — found there", "found there"),
            ("From: #8 - found there", "found there"),
            ("From: #8: found there", "found there"),
            ("From: #8 — (found there).", "found there"),
            ("Related: #4, #5, — a", "a"),
            ("Related: #4: a, #5: b", "#4: a; #5: b"),
            ("Related: #4 (a) — #5 (b)", "#4: a; #5: b"),
            ("Related: #4 (a) —, #5", "a"),
            ("Related: #4 — #5 - #6: a", "a"),
            ("From: #8 – found there", "found there"),
            ("From: #8 -- found there", "found there"),
            ("From: #8. — found there", "found there"),
            ("From: #8. - found there", "found there"),
            ("From: #8. -- found there", "found there"),
            ("Related: #4 (a) – #5 (b)", "#4: a; #5: b"),
            ("Related: #4 (a) -- #5 (b)", "#4: a; #5: b"),
            ("Related: #4 uses i-- #5 (b)", "#4: uses i--; #5: b"),
            ("Related: #4. -1 is wrong", "-1 is wrong"),
            ("Related: #4. : a", "a"),
            ("Related: #4 .gitignore is wrong", ".gitignore is wrong"),
            ("Related: #4 -1 is wrong", "-1 is wrong"),
            ("Related: #4 --flag is wrong", "--flag is wrong"),
            ("Related: #4 — a well-known one - b", "a well-known one - b"),
            ("Related: #4 and #5", "and"),
            ("Related: #4 + #5", "+"),
        ];
        let notes = cases.map(|(line, _)| note(line).unwrap_or_default());
        assert_eq!(notes, cases.map(|(_, reason)| reason.to_string()));
    }

    #[test]
    fn a_mark_that_stands_apart_is_dropped_and_one_joined_to_the_reason_stays() {
        let cases = [
            ("From: #1. a", "a"),
            ("From: #1. (a)", "a"),
            ("From: #1.(a)", "a"),
            ("From: #1 → a", "a"),
            ("From: #1 => * a", "a"),
            ("From: #1 --- a", "a"),
            ("From: #1) a", "a"),
            ("From: #1 --(a)", "a"),
            ("Related: #4 (a) → #5 (b)", "#4: a; #5: b"),
            ("Related: #4 a | #5 b", "#4: a; #5: b"),
            ("Related: #4 & #5: a", "a"),
            ("From: #1 :smile: a", "smile: a"),
            ("From: #1. .gitignore is wrong", ".gitignore is wrong"),
            ("From: #1 — `f()`", "`f()`"),
            ("Related: #4 `f()`, #5", "`f()`"),
            ("From: #1 [a](b) is wrong", "[a](b) is wrong"),
            ("From: #1 @a said so", "@a said so"),
            ("From: #1 - \"a\" is wrong", "\"a\" is wrong"),
            ("Related: #4 “ a ” #5", "“ a ”"),
            ("Related: #4 (a) + #5 (b)", "#4: (a) +; #5: b"),
            ("Related: #4 is it so? #5", "is it so?"),
            ("Related: #4 ( a ) #5", "a"),
            ("From: #1 a ✅", "a"),
            ("From: #1 —a", "a"),
            ("From: #1 –a", "a"),
            ("Related: #4 ·a· #5", "a"),
            ("From: #1 ( a ) b", "( a ) b"),
            ("Related: #4 b ( a ) #5", "b ( a )"),
        ];
        let notes = cases.map(|(line, _)| note(line).unwrap_or_default());
        assert_eq!(notes, cases.map(|(_, reason)| reason.to_string()));
    }

    #[test]
    fn a_line_with_no_reason_gets_no_note() {
        for line in [
            "Blocked by: #4 → #5 & #6 ***",
            "Blocked by: #4.",
            "Blocked by: #4,",
            "Blocked by: #4; #5;",
            "Blocked by: #4 ()",
            "Blocked by: #4., #5 / #6·#7.",
            "Blocked by: #4 — #5 - #6: #7",
            "Blocked by: #4 —",
            "Blocked by: #4 --",
            "Blocked by: #4. — #5 – #6 -- #7",
        ] {
            assert_eq!(note(line), None, "{line}");
        }
    }

    #[test]
    fn reasons_of_several_numbers_each_follow_their_number() {
        for (line, reasons) in [
            ("Blocked by: #4 (a), #5 (b)", "#4: a; #5: b"),
            ("Blocked by: #5 (b) / #6 · #4 (a (c)).", "#5: b; #4: a (c)"),
            ("Blocked by: #4 (a); #5 (b);", "#4: a; #5: b"),
            (
                "Blocked by: #4 (a)\nBlocked by: #5 (b), #6 (c)",
                "a; #5: b; #6: c",
            ),
            ("Blocked by: #4\nBlocked by: #5 (b)", "b"),
        ] {
            assert_eq!(note(line).as_deref(), Some(reasons), "{line}");
        }
    }

    #[test]
    fn a_hash_that_names_no_issue_of_this_tracker_is_not_a_reference() {
        for reason in [
            "group/app#7",
            "colour #00ff00",
            "can&#39;t split",
            "see #12abc",
            "case #0",
        ] {
            let (h, ..) = head(&format!("Related: #4 ({reason})\n\nx")).unwrap();
            assert_eq!(h.related, [4], "{reason}");
            assert_eq!(h.notes["related"], reason);
        }
        assert!(head("Related: #0\n\nx").is_none());
    }

    #[test]
    fn a_number_inside_a_reasons_parentheses_is_part_of_the_reason() {
        let read = |line: &str| {
            let (h, ..) = head(&format!("{line}\n\nx")).unwrap();
            (h.from, [h.blocked_by, h.related].concat())
        };
        assert_eq!(read("Blocked by: #4 (split from #7)"), (None, vec![4]));
        assert_eq!(
            read("Related: #4 (from #7 (and #8) or #2), #5 (#9)"),
            (None, vec![4, 5])
        );
        assert_eq!(
            read("From: #12 (found while reviewing #9)"),
            (Some(12), vec![])
        );
        assert_eq!(read("Related: #4 (a, #5"), (None, vec![4, 5]));
        assert_eq!(read("Related: #4 a), #5 (b)"), (None, vec![4, 5]));
        let (h, ..) = head("Blocked by: #4 (split from #7)\n\nx").unwrap();
        assert_eq!(h.notes["blocked_by"], "split from #7");
    }

    #[test]
    fn a_line_that_names_no_number_ends_the_head_and_stays_in_the_body() {
        let (h, _, body) = head("Parent: #1\n\nBlocked by: none — landed\nBody").unwrap();
        assert_eq!((h.parent, h.blocked_by.clone()), (Some(1), vec![]));
        assert_eq!(body, "Blocked by: none — landed\nBody");
        let (_, _, body) = head("Parent: #1\n\nParent: `../PRD.md` · decision\nx").unwrap();
        assert_eq!(body, "Parent: `../PRD.md` · decision\nx");
        assert!(head("Body first\nParent: #1").is_none());
        assert!(head("+++\nparent = 1\n+++\n").is_none());
        assert!(head("Parent: #1 is quoted").is_none());
        assert!(head("Blocked by: none — #4 landed").is_none());
    }

    #[test]
    fn from_equal_to_parent_keeps_the_parent_and_its_note() {
        let (h, ..) = head("Parent: #5\nFrom: #5 (found here)\n\nx").unwrap();
        assert_eq!((h.parent, h.from), (Some(5), None));
        assert_eq!(h.notes["parent"], "found here");
    }

    fn tracker() -> Vec<Item> {
        vec![
            item(1, "", &[2, 3]),
            item(2, "Parent: #1\n\nBlocked by: #4\nbody two", &[1]),
            item(3, "marker: K-3\n\nParent: #1\n\n## Body\r\ntext", &[1]),
            item(4, "From: #2 (seen there)\n\nfour", &[2]),
        ]
    }

    #[test]
    fn a_description_whose_header_never_closes_is_reported_as_that_description() {
        let items = vec![
            item(1, "", &[2]),
            item(2, "Parent: #1\n\n+++\nparent = 1\n", &[1]),
        ];
        let e = plan(&items, &words(), &[]).unwrap_err().to_string();
        assert!(e.starts_with("#2's description is malformed: "), "{e}");
        assert!(!e.contains("snapshot"), "{e}");
    }

    #[test]
    fn the_plan_moves_every_head_fills_every_derived_list_and_links_every_reference() {
        let items = tracker();
        let p = plan(&items, &words(), &["marker".into()]).unwrap();
        let after: Vec<(u64, &str)> = p
            .changes
            .iter()
            .map(|c| (c.iid, c.after.as_str()))
            .collect();
        assert_eq!(
            after,
            [
                (1, "+++\nchildren = [2, 3]\n+++\n"),
                (2, "+++\nparent = 1\nblocked_by = [4]\n+++\n\nbody two"),
                (
                    3,
                    "+++\nparent = 1\n\n[extra]\nmarker = \"K-3\"\n+++\n\n## Body\r\ntext"
                ),
                (
                    4,
                    "+++\nfrom = 2\nblocks = [2]\n\n[notes]\nfrom = \"seen there\"\n+++\n\nfour"
                ),
            ]
        );
        assert_eq!(p.links, [(2, 4)]);
        let checked = crate::core::check::check(
            &applied(&items, &p),
            &crate::core::scheme::FrontMatter,
            &crate::core::check::RootsOnly,
            &["marker".into()],
        );
        assert!(checked.is_empty(), "{checked:?}");
        let again = plan(&applied(&items, &p), &words(), &["marker".into()]).unwrap();
        assert_eq!(again, Plan::default());
    }

    #[test]
    fn a_parent_or_a_from_given_two_numbers_is_left_for_a_person_and_not_written() {
        let items = vec![
            item(1, "", &[]),
            item(2, "Parent: #1\nBlocked by: #1\nParent: #3\n\ntwo", &[]),
            item(3, "From: #1 (seen), #2\n\nthree", &[]),
            item(4, "Parent: #1 (a) / #2\nFrom: #3\n\nfour", &[]),
            item(5, "Parent: #2, #2\nFrom: #1 (in #1)\n\nfive", &[]),
        ];
        let p = plan(&items, &words(), &[]).unwrap();
        let left: Vec<(u64, Vec<&str>)> = p
            .undecided
            .iter()
            .map(|u| (u.iid, u.lines.iter().map(String::as_str).collect()))
            .collect();
        assert_eq!(
            left,
            [
                (2, vec!["Parent: #1", "Parent: #3"]),
                (3, vec!["From: #1 (seen), #2"]),
                (4, vec!["Parent: #1 (a) / #2"]),
            ]
        );
        let t = crate::tracker::fake::FakeTracker::new(items);
        apply(&t, &p).unwrap();
        assert_eq!(*t.writes.borrow(), ["desc #5", "link #1 #5", "link #2 #5"]);
    }

    #[test]
    fn an_old_head_under_a_header_of_derived_lists_alone_is_still_read() {
        let t = crate::tracker::fake::FakeTracker::new(vec![
            item(1, "", &[]),
            item(2, "", &[]),
            item(3, "From: #1·#2 code review\n\nthree", &[5, 6]),
            item(5, "+++\nparent = 3\n+++\n", &[3]),
            item(6, "+++\nblocked_by = [3]\n+++\n", &[3]),
        ]);
        derived::sync_one(&t, &[], 3, false).unwrap();
        let synced = t.item(3).unwrap().desc;
        assert_eq!(
            synced,
            "+++\nchildren = [5]\nblocks = [6]\n+++\n\nFrom: #1·#2 code review\n\nthree"
        );
        let p = plan(&t.all_items().unwrap(), &words(), &[]).unwrap();
        assert_eq!(
            p.undecided,
            [Undecided {
                iid: 3,
                whys: BTreeSet::from([Why::MoreThanOneNumber]),
                lines: vec!["From: #1·#2 code review".into()]
            }]
        );
        assert!(p.changes.is_empty(), "{:?}", p.changes);
        t.set_desc(3, &synced.replace("#1·#2 code review", "#1"))
            .unwrap();
        let p = plan(&t.all_items().unwrap(), &words(), &[]).unwrap();
        assert_eq!(p.undecided, []);
        apply(&t, &p).unwrap();
        assert_eq!(
            t.item(3).unwrap().desc,
            "+++\nfrom = 1\nchildren = [5]\nblocks = [6]\n+++\n\nthree"
        );
        let again = plan(&t.all_items().unwrap(), &words(), &[]).unwrap();
        assert_eq!(again, Plan::default());
    }

    fn planned(items: &[Item]) -> (Vec<(u64, String)>, Plan) {
        let p = plan(items, &words(), &[]).unwrap();
        let after = p.changes.iter().map(|c| (c.iid, c.after.clone())).collect();
        (after, plan(&applied(items, &p), &words(), &[]).unwrap())
    }

    #[test]
    fn an_old_head_under_a_related_list_is_read_where_each_number_names_or_will_name_the_item() {
        let under = |related: &str| {
            [
                item(1, "", &[]),
                item(
                    3,
                    &format!("+++\nrelated = {related}\n+++\n\nFrom: #1\nRelated: #7\n\nthree"),
                    &[],
                ),
                item(5, "+++\nrelated = [3]\n+++\n", &[]),
                item(6, "+++\nblocked_by = [1]\n+++\n", &[]),
                item(7, "Related: #3\n\nseven", &[]),
                item(8, "+++\nparnet = 3\n+++\n", &[]),
                item(9, "Related: #3\nFrom: #1·#5\n\nnine", &[]),
                item(10, "+++\nrelated = [3]\n+++\n\nFrom: #1·#5\n\nten", &[]),
            ]
        };
        for (related, after) in [
            ("[5]", "[5, 7, 10]"),
            ("[6]", "[5, 6, 7, 10]"),
            ("[7]", "[5, 7, 10]"),
            ("[5, 6, 7]", "[5, 6, 7, 10]"),
            ("[10]", "[5, 7, 10]"),
        ] {
            let (changes, again) = planned(&under(related));
            let three = changes.iter().find(|(iid, _)| *iid == 3).unwrap();
            assert_eq!(
                three.1,
                format!("+++\nfrom = 1\nrelated = {after}\n+++\n\nthree"),
                "{related}"
            );
            assert!(again.changes.is_empty(), "{related}: {:?}", again.changes);
        }
        for related in [
            "[3]",
            "[5, 99]",
            "[8]",
            "[9]",
            "[5]\n\n[notes]\nrelated = \"a\"",
            "[5]\nblocked_by = [6]",
        ] {
            let (changes, again) = planned(&under(related));
            let three = changes.iter().find(|(iid, _)| *iid == 3).unwrap();
            assert!(
                three.1.ends_with("\n+++\n\nFrom: #1\nRelated: #7\n\nthree"),
                "{related}: {three:?}"
            );
            assert!(again.changes.is_empty(), "{related}: {:?}", again.changes);
        }
    }

    #[test]
    fn an_item_left_for_a_decision_keeps_its_description_and_its_header_still_gets_mirrors_and_links()
     {
        let items = [
            item(1, "", &[]),
            item(2, "", &[]),
            item(3, "+++\nrelated = [4]\n+++\n\nFrom: #1·#2\n\nthree", &[]),
            item(4, "", &[]),
        ];
        let p = plan(&items, &words(), &[]).unwrap();
        assert_eq!(p.undecided.iter().map(|u| u.iid).collect::<Vec<_>>(), [3]);
        let after: Vec<(u64, &str)> = p
            .changes
            .iter()
            .map(|c| (c.iid, c.after.as_str()))
            .collect();
        assert_eq!(after, [(4, "+++\nrelated = [3]\n+++\n")]);
        assert_eq!(p.links, [(3, 4)]);
    }

    #[test]
    fn a_related_item_left_alone_under_its_own_header_still_gets_the_mirror() {
        let (changes, again) = planned(&[
            item(1, "", &[]),
            item(2, "", &[]),
            item(3, "+++\nrelated = [4]\n+++\n\nFrom: #1\n\nthree", &[]),
            item(4, "+++\nrelated = [5]\n+++\n\nFrom: #1·#2\n\nfour", &[]),
            item(5, "From: #1·#2\n\nfive", &[]),
        ]);
        assert_eq!(
            changes,
            [
                (3, "+++\nfrom = 1\nrelated = [4]\n+++\n\nthree".to_string()),
                (
                    4,
                    "+++\nrelated = [3, 5]\n+++\n\nFrom: #1·#2\n\nfour".to_string()
                ),
            ]
        );
        assert!(again.changes.is_empty(), "{:?}", again.changes);
    }

    fn under_related(iid: u64, related: &str, from: &str) -> Item {
        let desc = format!("+++\nrelated = {related}\n+++\n\nFrom: {from}\n\nx");
        item(iid, &desc, &[])
    }

    fn listed_by_both_runs(items: &[Item]) -> Vec<u64> {
        let p = plan(items, &words(), &[]).unwrap();
        assert!(
            p.changes.iter().all(|c| c.old_head.is_empty()),
            "{:?}",
            p.changes
        );
        let again = plan(&applied(items, &p), &words(), &[]).unwrap();
        assert_eq!((again.changes, again.links), (vec![], vec![]));
        assert_eq!(again.undecided, p.undecided);
        p.undecided.iter().map(|u| u.iid).collect()
    }

    #[test]
    fn items_left_for_a_decision_in_a_ring_are_all_listed_and_what_points_at_them_is_left() {
        let listed = listed_by_both_runs(&[
            item(1, "", &[]),
            item(2, "", &[]),
            under_related(3, "[4]", "#1·#2"),
            under_related(4, "[5]", "#1·#2"),
            under_related(5, "[3]", "#1·#2"),
            item(6, "From: #1·#2\n\nsix", &[]),
            under_related(8, "[3]", "#1"),
            under_related(9, "[3]", "#1·#2"),
            under_related(10, "[9]", "#1·#2"),
        ]);
        assert_eq!(listed, [3, 4, 5, 6, 10]);
    }

    #[test]
    fn a_ring_is_listed_where_it_points_at_another_and_is_none_where_one_of_it_is_left() {
        let listed = listed_by_both_runs(&[
            item(1, "", &[]),
            item(2, "", &[]),
            under_related(3, "[4]", "#1·#2"),
            under_related(4, "[5]", "#1·#2"),
            under_related(5, "[3]", "#1·#2"),
            under_related(11, "[3, 12]", "#1·#2"),
            under_related(12, "[13]", "#1·#2"),
            under_related(13, "[11]", "#1·#2"),
        ]);
        assert_eq!(listed, [3, 4, 5, 11, 12, 13]);

        let listed = listed_by_both_runs(&[
            item(1, "", &[]),
            item(2, "", &[]),
            under_related(3, "[4]", "#1·#2"),
            under_related(4, "[5]", "#1·#2"),
            under_related(5, "[3, 6]", "#1·#2"),
            item(6, "From: #1·#2\n\nsix", &[]),
        ]);
        assert_eq!(listed, [4, 6]);
    }

    #[test]
    fn a_header_that_names_its_own_item_plans_no_link_from_the_item_to_itself() {
        let items = [
            item(1, "", &[]),
            item(7, "+++\nrelated = [1, 7]\n+++\n", &[]),
        ];
        let p = plan(&items, &words(), &[]).unwrap();
        assert_eq!(p.links, [(1, 7)]);
    }

    #[test]
    fn a_header_that_holds_more_than_derived_lists_is_left_as_it_is() {
        for block in [
            "parent = 1",
            "from = 1",
            "blocked_by = [1]",
            "children = [5]\n\n[extra]\nmarker = \"K\"",
            "children = [5]\nunknown = 1",
        ] {
            let desc = format!("+++\n{block}\n+++\n\nFrom: #2\n\nx");
            assert!(head(&desc).is_none(), "{block}");
        }
    }

    #[test]
    fn the_body_after_the_head_is_kept_byte_for_byte() {
        let items = tracker();
        let p = plan(&items, &words(), &["marker".into()]).unwrap();
        let three = p.changes.iter().find(|c| c.iid == 3).unwrap();
        assert!(three.after.ends_with("\n## Body\r\ntext"));
        assert_eq!(three.old_head, ["marker: K-3", "Parent: #1"]);
    }

    #[test]
    fn counts_name_each_kind_and_apply_writes_then_links() {
        let items = tracker();
        let p = plan(&items, &words(), &["marker".into()]).unwrap();
        let c = counts(&p);
        assert_eq!(
            (
                c["items"],
                c["links"],
                c["parent"],
                c["extra"],
                c["from"],
                c["blocked_by"]
            ),
            (4, 1, 2, 1, 1, 1)
        );
        let t = crate::tracker::fake::FakeTracker::new(items);
        apply(&t, &p).unwrap();
        assert_eq!(
            *t.writes.borrow(),
            ["desc #1", "desc #2", "desc #3", "desc #4", "link #2 #4"]
        );
        t.fail_links.set(true);
        let e = apply(&t, &p).unwrap_err().to_string();
        assert!(e.contains("0 of 1 links") && e.contains("again"), "{e}");
    }

    #[test]
    fn a_refused_write_says_to_fix_what_it_names_before_applying_again() {
        let items = tracker();
        let p = plan(&items, &words(), &["marker".into()]).unwrap();
        let t = crate::tracker::fake::FakeTracker::new(items);
        t.fail_descs.set(Some(1));
        let e = apply(&t, &p).unwrap_err().to_string();
        assert!(e.starts_with("1 of 4 items written, then #2 failed"), "{e}");
        assert!(
            e.ends_with("fix what it names, then run migrate --apply again"),
            "{e}"
        );
        let again = plan(&t.all_items().unwrap(), &words(), &["marker".into()]).unwrap();
        let e = apply(&t, &again).unwrap_err().to_string();
        assert!(e.starts_with("0 of 3 items written, then #2 failed"), "{e}");
    }
}
