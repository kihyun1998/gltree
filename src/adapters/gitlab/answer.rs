use super::TRACKER;
use crate::core::item::{Comment, Item, State};
use crate::tracker::{Created, Error, Linked};
use serde_json::{Value, json};
use std::collections::HashMap;

pub(super) const ANSWER: &str = "the server's answer";

/// The id of the link from an item to `other`, from its links answer; `None` when there is none.
pub(super) fn link_id(status: u16, body: &[u8], other: u64) -> Result<Option<u64>, Error> {
    if !(200..300).contains(&status) {
        return Err(Error::Server(format!("HTTP {status} reading links")));
    }
    let v: Value = serde_json::from_slice(body)
        .map_err(|e| Error::malformed(ANSWER, format!("the links are not JSON: {e}")))?;
    Ok(v.as_array()
        .into_iter()
        .flatten()
        .find(|l| l["iid"].as_u64() == Some(other))
        .and_then(|l| l["issue_link_id"].as_u64()))
}

/// The item a create answered with, the server's refusal, or an answer gltree cannot read.
pub(super) fn created(status: u16, body: &[u8]) -> Result<Created, Error> {
    let v: Value = serde_json::from_slice(body).unwrap_or(Value::Null);
    if !(200..300).contains(&status) {
        return Err(Error::Server(format!(
            "HTTP {status} {}",
            v.get("message").map(Value::to_string).unwrap_or_default()
        )));
    }
    let iid = v["iid"]
        .as_u64()
        .ok_or_else(|| Error::malformed(ANSWER, format!("a created issue without iid: {v}")))?;
    Ok(Created {
        iid,
        url: v["web_url"].as_str().unwrap_or_default().into(),
    })
}

/// A link answer: created, or already there (409), or refused.
pub(super) fn linked(status: u16, body: &[u8]) -> Result<(), Error> {
    if (200..300).contains(&status) || status == 409 {
        return Ok(());
    }
    let v: Value = serde_json::from_slice(body).unwrap_or(Value::Null);
    Err(Error::Server(format!(
        "HTTP {status} {}",
        v.get("message").map(Value::to_string).unwrap_or_default()
    )))
}

/// A GraphQL answer's `data`, the server's own error, or an answer gltree cannot read.
pub(super) fn answer(status: u16, body: &[u8]) -> Result<Value, Error> {
    let v: Value = serde_json::from_slice(body).map_err(|_| {
        let head = String::from_utf8_lossy(&body[..body.len().min(200)]);
        if (200..300).contains(&status) {
            Error::malformed(ANSWER, format!("HTTP {status}, not JSON: {head}"))
        } else {
            Error::Server(format!("HTTP {status}: {head}"))
        }
    })?;
    if let Some(errs) = v
        .get("errors")
        .and_then(Value::as_array)
        .filter(|e| !e.is_empty())
    {
        let msgs: Vec<&str> = errs
            .iter()
            .filter_map(|e| e.get("message").and_then(Value::as_str))
            .collect();
        return Err(Error::Server(msgs.join("; ")));
    }
    if !(200..300).contains(&status) {
        let msg = v
            .get("message")
            .or(v.get("error"))
            .map(Value::to_string)
            .unwrap_or_default();
        return Err(Error::Server(format!("HTTP {status} {msg}")));
    }
    v.get("data")
        .filter(|d| !d.is_null())
        .cloned()
        .ok_or_else(|| Error::malformed(ANSWER, "an answer without data"))
}

/// The items of a level answer, each with its linked items.
pub(super) fn parse_level(data: &Value) -> Result<HashMap<u64, Linked>, Error> {
    let nodes = data
        .pointer("/project/workItems/nodes")
        .and_then(Value::as_array)
        .ok_or_else(|| {
            Error::unreadable(
                TRACKER,
                "the project is not on the server, or this token cannot see it",
            )
        })?;
    let mut out = HashMap::new();
    for n in nodes {
        let item = brief(n)?;
        let links = n["widgets"]
            .as_array()
            .into_iter()
            .flatten()
            .find_map(|w| w.get("linkedItems"))
            .cloned()
            .unwrap_or(json!({ "nodes": [] }));
        if links
            .pointer("/pageInfo/hasNextPage")
            .and_then(Value::as_bool)
            == Some(true)
        {
            return Err(Error::unreadable(
                TRACKER,
                format!(
                    "#{} has more than 100 links; draw it from a snapshot instead",
                    item.iid
                ),
            ));
        }
        let linked = links["nodes"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|x| brief(&x["workItem"]))
            .collect::<Result<_, _>>()?;
        out.insert(item.iid, Linked { item, linked });
    }
    Ok(out)
}

/// One page of an item's comments, system notes left out, and the cursor of the next page.
pub(super) struct CommentPage {
    pub(super) comments: Vec<Comment>,
    pub(super) next: Option<String>,
}

/// The page of comments in a work item node; `None` when the node has no comments widget.
pub(super) fn parse_comments(node: &Value) -> Result<Option<CommentPage>, Error> {
    let Some(notes) = node["widgets"]
        .as_array()
        .into_iter()
        .flatten()
        .find_map(|w| w.get("notes"))
    else {
        return Ok(None);
    };
    let bad = |n: &Value| {
        Error::malformed(
            ANSWER,
            format!("a comment without createdAt/body/internal: {n}"),
        )
    };
    let mut comments = Vec::new();
    for n in notes["nodes"].as_array().into_iter().flatten() {
        if n["system"].as_bool() == Some(true) {
            continue;
        }
        comments.push(Comment {
            author: n
                .pointer("/author/username")
                .and_then(Value::as_str)
                .map(String::from),
            created_at: n["createdAt"].as_str().ok_or_else(|| bad(n))?.into(),
            body: n["body"].as_str().ok_or_else(|| bad(n))?.into(),
            internal: n["internal"].as_bool().ok_or_else(|| bad(n))?,
            body_html: n["bodyHtml"].as_str().map(String::from),
        });
    }
    let next = next_cursor(notes, "comments")?;
    Ok(Some(CommentPage { comments, next }))
}

fn next_cursor(connection: &Value, what: &str) -> Result<Option<String>, Error> {
    let more = connection
        .pointer("/pageInfo/hasNextPage")
        .and_then(Value::as_bool)
        == Some(true);
    match connection
        .pointer("/pageInfo/endCursor")
        .and_then(Value::as_str)
    {
        Some(cursor) if more => Ok(Some(cursor.to_string())),
        None if more => Err(Error::malformed(
            ANSWER,
            format!("a page of {what} says there is more but gives no cursor"),
        )),
        _ => Ok(None),
    }
}

pub(super) fn nodes_of(data: &Value) -> &[Value] {
    data.pointer("/project/workItems/nodes")
        .and_then(Value::as_array)
        .map(Vec::as_slice)
        .unwrap_or_default()
}

/// The items of a page with their type, labels and link ends, and the cursor of the next page.
pub(super) fn parse_page(data: &Value) -> Result<(Vec<Item>, Option<String>), Error> {
    let wi = data.pointer("/project/workItems").ok_or_else(|| {
        Error::unreadable(
            TRACKER,
            "the project is not on the server, or this token cannot see it",
        )
    })?;
    let mut items = Vec::new();
    for n in wi["nodes"].as_array().into_iter().flatten() {
        let mut item = brief(n)?;
        item.kind = n
            .pointer("/workItemType/name")
            .and_then(Value::as_str)
            .unwrap_or("Issue")
            .to_lowercase();
        let widgets: Vec<&Value> = n["widgets"].as_array().into_iter().flatten().collect();
        let links = widgets.iter().find_map(|w| w.get("linkedItems"));
        if links
            .and_then(|l| l.pointer("/pageInfo/hasNextPage"))
            .and_then(Value::as_bool)
            == Some(true)
        {
            return Err(Error::unreadable(
                TRACKER,
                format!(
                    "#{} has more than 100 links; check cannot see them all",
                    item.iid
                ),
            ));
        }
        item.links = Some(
            links
                .and_then(|l| l["nodes"].as_array())
                .into_iter()
                .flatten()
                .filter_map(|x| {
                    x.pointer("/workItem/iid")
                        .and_then(Value::as_str)?
                        .parse()
                        .ok()
                })
                .collect(),
        );
        items.push(item);
    }
    let next = next_cursor(wi, "work items")?;
    Ok((items, next))
}

fn brief(n: &Value) -> Result<Item, Error> {
    let bad = || Error::malformed(ANSWER, format!("a work item without iid/title/state: {n}"));
    let iid = n["iid"]
        .as_str()
        .and_then(|s| s.parse().ok())
        .ok_or_else(bad)?;
    let title = n["title"].as_str().ok_or_else(bad)?;
    let state = match n["state"].as_str() {
        Some("OPEN") => State::Open,
        Some("CLOSED") => State::Closed,
        _ => return Err(bad()),
    };
    let widgets: Vec<&Value> = n["widgets"].as_array().into_iter().flatten().collect();
    let desc = widgets
        .iter()
        .find_map(|w| w.get("description").and_then(Value::as_str))
        .unwrap_or("");
    let mut item = Item::new(iid, state, title, desc);
    item.desc_html = widgets
        .iter()
        .find_map(|w| w.get("descriptionHtml").and_then(Value::as_str))
        .map(String::from);
    item.url = n["webUrl"].as_str().map(String::from);
    item.closed_at = n["closedAt"].as_str().map(String::from);
    let labels: Vec<&Value> = widgets.iter().filter_map(|w| w.get("labels")).collect();
    if labels
        .iter()
        .any(|l| l.pointer("/pageInfo/hasNextPage").and_then(Value::as_bool) == Some(true))
    {
        return Err(Error::unreadable(
            TRACKER,
            format!("#{iid} has more than 100 labels; gltree cannot read them all"),
        ));
    }
    item.labels = labels
        .iter()
        .filter_map(|l| l["nodes"].as_array())
        .flatten()
        .filter_map(|l| l["title"].as_str().map(String::from))
        .collect();
    Ok(item)
}

#[cfg(test)]
mod tests {
    use super::super::fixtures::*;
    use super::*;
    #[test]
    fn a_page_gives_type_labels_and_link_ends_and_the_next_cursor() {
        let node = json!({
            "iid": "7", "title": "t7", "state": "OPEN", "workItemType": { "name": "Task" },
            "widgets": [
                { "description": "Parent: #3" },
                { "labels": { "nodes": [{ "title": "SPEC" }, { "title": "bug" }] } },
                { "linkedItems": { "pageInfo": { "hasNextPage": false }, "nodes": [{ "workItem": { "iid": "3" } }] } }
            ]
        });
        let data = json!({ "project": { "workItems": {
            "pageInfo": { "hasNextPage": true, "endCursor": "abc" }, "nodes": [node] } } });
        let (items, next) = parse_page(&data).unwrap();
        assert_eq!(next.as_deref(), Some("abc"));
        let it = &items[0];
        assert_eq!((it.kind.as_str(), it.desc.as_str()), ("task", "Parent: #3"));
        assert_eq!(
            (it.labels.clone(), it.links.clone()),
            (vec!["SPEC".to_string(), "bug".to_string()], Some(vec![3]))
        );
    }

    #[test]
    fn the_last_page_has_no_cursor_and_an_item_without_links_records_none_linked() {
        let data = json!({ "project": { "workItems": {
            "pageInfo": { "hasNextPage": false, "endCursor": "zzz" },
            "nodes": [{ "iid": "1", "title": "t1", "state": "CLOSED", "workItemType": { "name": "Issue" },
                        "closedAt": "2026-10-21T03:34:56Z", "webUrl": "https://gitlab.example.com/team/app/-/issues/1",
                        "widgets": [{ "description": "" }] }] } } });
        let (items, next) = parse_page(&data).unwrap();
        assert_eq!(next, None);
        assert_eq!(
            (items[0].kind.as_str(), items[0].links.clone()),
            ("issue", Some(vec![]))
        );
        assert_eq!(items[0].closed_at.as_deref(), Some("2026-10-21T03:34:56Z"));
        assert_eq!(
            items[0].url.as_deref(),
            Some("https://gitlab.example.com/team/app/-/issues/1")
        );
    }

    #[test]
    fn an_open_item_has_no_closed_at() {
        let data = json!({ "project": { "workItems": { "pageInfo": { "hasNextPage": false }, "nodes": [{
            "iid": "2", "title": "t2", "state": "OPEN", "closedAt": null, "workItemType": { "name": "Issue" },
            "widgets": [] }] } } });
        assert_eq!(parse_page(&data).unwrap().0[0].closed_at, None);
    }

    #[test]
    fn a_page_with_more_links_than_one_page_is_an_error() {
        let data = json!({ "project": { "workItems": { "pageInfo": { "hasNextPage": false }, "nodes": [{
            "iid": "1", "title": "t1", "state": "OPEN", "workItemType": { "name": "Issue" },
            "widgets": [{ "linkedItems": { "pageInfo": { "hasNextPage": true }, "nodes": [] } }] }] } } });
        assert!(parse_page(&data).is_err());
    }

    fn assert_more_without_a_cursor_is_malformed(page_info: Value) {
        match parse_page(&page_info_answer(page_info)) {
            Err(Error::Malformed { what, why }) => {
                assert_eq!(what, ANSWER);
                assert_eq!(
                    why,
                    "a page of work items says there is more but gives no cursor"
                );
            }
            other => panic!("expected Malformed, got {other:?}"),
        }
    }

    #[test]
    fn a_next_page_of_items_with_no_cursor_is_an_error_not_a_short_list() {
        assert_more_without_a_cursor_is_malformed(json!({ "hasNextPage": true }));
    }

    #[test]
    fn a_next_page_of_items_with_a_null_cursor_is_an_error_not_a_short_list() {
        assert_more_without_a_cursor_is_malformed(
            json!({ "hasNextPage": true, "endCursor": null }),
        );
    }

    #[test]
    fn the_last_page_of_items_without_a_cursor_ends_the_read() {
        let (items, next) = parse_page(&page_info_answer(json!({ "hasNextPage": false }))).unwrap();
        assert_eq!((items.len(), next), (1, None));
    }

    #[test]
    fn a_work_item_without_a_title_is_reported_as_the_servers_answer() {
        let e = brief(&json!({ "iid": "1", "state": "OPEN" }))
            .unwrap_err()
            .to_string();
        assert!(e.starts_with("the server's answer is malformed: "), "{e}");
        assert!(!e.contains("snapshot"), "{e}");
    }

    #[test]
    fn a_level_item_with_more_labels_than_one_page_is_an_error_naming_it() {
        let mut top = wi(3, "OPEN", "", Some((vec![], false)));
        top["widgets"]
            .as_array_mut()
            .unwrap()
            .push(labels_widget(&["SPEC"], true));
        names_too_many_labels(parse_level(&level_answer(vec![top])), 3);
    }

    #[test]
    fn a_linked_item_with_more_labels_than_one_page_is_an_error_naming_it() {
        let mut child = wi(5, "OPEN", "", None);
        child["widgets"]
            .as_array_mut()
            .unwrap()
            .push(labels_widget(&["bug"], true));
        let mut top = wi(3, "OPEN", "", None);
        top["widgets"]
            .as_array_mut()
            .unwrap()
            .push(json!({ "linkedItems": {
            "pageInfo": { "hasNextPage": false }, "nodes": [{ "workItem": child }] } }));
        names_too_many_labels(parse_level(&level_answer(vec![top])), 5);
    }

    #[test]
    fn a_level_answer_gives_the_url_and_labels_of_each_item_and_each_linked_item() {
        let dressed = |iid: u64, labels: &[&str]| {
            let mut v = wi(iid, "OPEN", "", None);
            v["webUrl"] = json!(format!(
                "https://gitlab.example.com/team/app/-/issues/{iid}"
            ));
            v["widgets"]
                .as_array_mut()
                .unwrap()
                .push(json!({ "labels": { "nodes":
                labels.iter().map(|l| json!({ "title": l })).collect::<Vec<_>>() } }));
            v
        };
        let mut top = dressed(3, &["SPEC"]);
        top["widgets"].as_array_mut().unwrap().push(json!({ "linkedItems": {
            "pageInfo": { "hasNextPage": false }, "nodes": [{ "workItem": dressed(5, &["bug", "ui"]) }] } }));
        let got = parse_level(&level_answer(vec![top])).unwrap();
        let l = &got[&3];
        assert_eq!(
            (l.item.url.as_deref(), l.item.labels.clone()),
            (
                Some("https://gitlab.example.com/team/app/-/issues/3"),
                vec!["SPEC".to_string()]
            )
        );
        assert_eq!(
            (l.linked[0].url.as_deref(), l.linked[0].labels.clone()),
            (
                Some("https://gitlab.example.com/team/app/-/issues/5"),
                vec!["bug".to_string(), "ui".to_string()]
            )
        );
    }

    #[test]
    fn a_level_answer_gives_when_each_item_and_each_linked_item_closed() {
        let closed = |iid: u64, at: Option<&str>| {
            let mut v = wi(iid, if at.is_some() { "CLOSED" } else { "OPEN" }, "", None);
            v["closedAt"] = json!(at);
            v
        };
        let mut top = closed(3, Some("2026-10-21T03:34:56Z"));
        top["widgets"].as_array_mut().unwrap().push(json!({ "linkedItems": {
            "pageInfo": { "hasNextPage": false },
            "nodes": [{ "workItem": closed(5, Some("2026-11-02T10:00:00Z")) }, { "workItem": closed(6, None) }] } }));
        let got = parse_level(&level_answer(vec![top])).unwrap();
        let l = &got[&3];
        assert_eq!(l.item.closed_at.as_deref(), Some("2026-10-21T03:34:56Z"));
        assert_eq!(
            (
                l.linked[0].closed_at.as_deref(),
                l.linked[1].closed_at.as_deref()
            ),
            (Some("2026-11-02T10:00:00Z"), None)
        );
    }

    #[test]
    fn a_level_answer_gives_each_item_with_its_linked_items_and_bodies() {
        let child = json!({ "workItem": wi(5, "CLOSED", "Parent: #3\n\nx", None) });
        let got = parse_level(&level_answer(vec![wi(
            3,
            "OPEN",
            "",
            Some((vec![child], false)),
        )]))
        .unwrap();
        let l = &got[&3];
        assert_eq!((l.item.iid, l.item.state), (3, State::Open));
        assert_eq!(
            l.linked,
            vec![Item::new(5, State::Closed, "t5", "Parent: #3\n\nx")]
        );
    }

    #[test]
    fn more_links_than_one_page_is_an_error_not_a_short_tree() {
        let r = parse_level(&level_answer(vec![wi(3, "OPEN", "", Some((vec![], true)))]));
        assert!(matches!(r, Err(Error::Source { why, .. }) if why.contains("#3")));
    }

    #[test]
    fn an_unknown_project_is_reported() {
        assert!(matches!(
            parse_level(&json!({ "project": null })),
            Err(Error::Source { .. })
        ));
    }

    #[test]
    fn a_create_answer_gives_the_number_and_url_or_the_refusal() {
        let ok = br#"{"iid": 42, "web_url": "https://gitlab.example.com/team/app/-/issues/42"}"#;
        assert_eq!(created(201, ok).unwrap().iid, 42);
        assert!(
            matches!(created(403, br#"{"message":"403 Forbidden"}"#), Err(Error::Server(m)) if m.starts_with("HTTP 403"))
        );
        // a refusal is told by its status, whatever the body carries
        let refused_with_iid = br#"{"iid": 5, "message": "title is too long"}"#;
        assert!(
            matches!(created(400, refused_with_iid), Err(Error::Server(m)) if m.starts_with("HTTP 400"))
        );
        assert!(created(201, b"{}").is_err());
    }

    #[test]
    fn the_link_to_an_item_is_found_by_its_number() {
        let body = br#"[{"iid": 7, "issue_link_id": 31}, {"iid": 9, "issue_link_id": 32}]"#;
        assert_eq!(link_id(200, body, 9).unwrap(), Some(32));
        assert_eq!(link_id(200, body, 8).unwrap(), None);
        assert!(link_id(404, b"{}", 9).is_err());
    }

    #[test]
    fn a_link_that_already_exists_is_success() {
        assert!(linked(201, b"{}").is_ok());
        assert!(linked(409, br#"{"message":"Issue(s) already assigned"}"#).is_ok());
        assert!(matches!(linked(422, b"{}"), Err(Error::Server(m)) if m.contains("422")));
    }

    #[test]
    fn an_answer_gltree_cannot_read_is_malformed_not_a_refusal() {
        let unreadable = [
            link_id(200, b"<html>", 9).map(|_| ()),
            created(201, b"{}").map(|_| ()),
            answer(200, b"<html>").map(|_| ()),
            answer(200, b"{}").map(|_| ()),
            answer(200, br#"{"data":null}"#).map(|_| ()),
        ];
        for got in unreadable {
            let m = got.unwrap_err().to_string();
            assert!(m.starts_with("the server's answer is malformed: "), "{m}");
            assert!(!m.contains("refused"), "{m}");
        }
        let m = answer(502, b"<html>").unwrap_err().to_string();
        assert!(m.starts_with("the server refused: HTTP 502"), "{m}");
    }

    #[test]
    fn graphql_errors_and_refusals_are_server_errors() {
        let complexity = br#"{"errors":[{"message":"Query has complexity of 577, which exceeds max complexity of 250"}]}"#;
        assert!(
            matches!(answer(200, complexity), Err(Error::Server(m)) if m.contains("complexity"))
        );
        assert!(
            matches!(answer(401, br#"{"message":"401 Unauthorized"}"#), Err(Error::Server(m)) if m.contains("401"))
        );
        assert!(matches!(answer(429, b"Retry later"), Err(Error::Server(m)) if m.contains("429")));
        assert_eq!(
            answer(200, br#"{"data":{"x":1}}"#).unwrap(),
            json!({ "x": 1 })
        );
    }
}
