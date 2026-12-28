use super::TRACKER;
use crate::core::item::Item;
use crate::tracker::Error;
use serde_json::{Value, json};

pub(super) fn wi(iid: u64, state: &str, desc: &str, links: Option<(Vec<Value>, bool)>) -> Value {
    let mut widgets = vec![json!({ "description": desc })];
    if let Some((nodes, more)) = links {
        widgets.push(
            json!({ "linkedItems": { "pageInfo": { "hasNextPage": more }, "nodes": nodes } }),
        );
    }
    json!({ "iid": iid.to_string(), "title": format!("t{iid}"), "state": state, "widgets": widgets })
}

pub(super) fn level_answer(nodes: Vec<Value>) -> Value {
    json!({ "project": { "workItems": { "nodes": nodes } } })
}

pub(super) fn page_info_answer(page_info: Value) -> Value {
    json!({ "project": { "workItems": { "pageInfo": page_info, "nodes": [{
        "iid": "1", "title": "t1", "state": "OPEN", "workItemType": { "name": "Issue" },
        "widgets": [] }] } } })
}

pub(super) fn note(body: &str, at: &str, system: bool, internal: bool) -> Value {
    json!({ "system": system, "internal": internal, "createdAt": at, "body": body,
            "author": { "username": "mina" } })
}

pub(super) fn notes_widget(nodes: Vec<Value>, next: Option<&str>) -> Value {
    json!({ "notes": { "pageInfo": { "hasNextPage": next.is_some(), "endCursor": next }, "nodes": nodes } })
}

pub(super) fn full_node(iid: u64, widgets: Vec<Value>) -> Value {
    json!({ "iid": iid.to_string(), "title": format!("t{iid}"), "state": "OPEN",
            "workItemType": { "name": "Issue" }, "widgets": widgets })
}

pub(super) fn page(nodes: Vec<Value>, next: Option<&str>) -> Value {
    json!({ "project": { "workItems": {
        "pageInfo": { "hasNextPage": next.is_some(), "endCursor": next }, "nodes": nodes } } })
}

pub(super) fn scripted<'a>(
    answers: Vec<Value>,
    asked: &'a std::cell::RefCell<Vec<String>>,
) -> impl FnMut(&str) -> Result<Value, Error> + 'a {
    let mut answers = answers.into_iter();
    move |q: &str| {
        asked.borrow_mut().push(q.to_string());
        Ok(answers.next().expect("no more queries were expected"))
    }
}

pub(super) fn bodies(item: &Item) -> Vec<&str> {
    item.comments
        .as_ref()
        .unwrap()
        .iter()
        .map(|c| c.body.as_str())
        .collect()
}

pub(super) fn labels_widget(titles: &[&str], more: bool) -> Value {
    json!({ "labels": { "pageInfo": { "hasNextPage": more },
        "nodes": titles.iter().map(|t| json!({ "title": t })).collect::<Vec<_>>() } })
}

pub(super) fn names_too_many_labels(got: Result<impl std::fmt::Debug, Error>, iid: u64) {
    match got {
        Err(Error::Source { what, why: m }) if what == TRACKER => assert!(
            m.starts_with(&format!("#{iid} has more than 100 labels")),
            "{m}"
        ),
        other => panic!("expected #{iid}'s labels to overflow, got {other:?}"),
    }
}

pub(super) fn glab_success(address: &str, kind: &str, token: &str) -> String {
    format!(
        r#"{{"type":"success","instance_url":"{address}","token":{{"type":"{kind}","token":"{token}"}}}}"#
    )
}
