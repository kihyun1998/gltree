use super::LEVEL_BATCH;
use super::answer::{ANSWER, CommentPage, nodes_of, parse_comments, parse_level, parse_page};
use super::query::{
    Html, comments_query, item_query, level_query, page_query, page_query_with_comments,
};
use crate::core::item::{Comment, Item};
use crate::tracker::{Error, Linked};
use serde_json::Value;
use std::collections::HashMap;

/// All of an item's comments, oldest first, from its node and the pages after it; `None` when
/// the node has no comments widget.
pub(super) fn all_comments(
    project: &str,
    iid: u64,
    node: &Value,
    html: Html,
    ask: &mut impl FnMut(&str) -> Result<Value, Error>,
) -> Result<Option<Vec<Comment>>, Error> {
    let Some(CommentPage {
        mut comments,
        mut next,
    }) = parse_comments(node)?
    else {
        return Ok(None);
    };
    while let Some(cursor) = next {
        let data = ask(&comments_query(project, iid, &cursor, html))?;
        let node = data
            .pointer("/project/workItems/nodes/0")
            .ok_or(Error::NotFound(iid))?;
        let page = parse_comments(node)?.ok_or_else(|| {
            Error::malformed(
                ANSWER,
                format!("a further page of #{iid}'s comments without them"),
            )
        })?;
        comments.extend(page.comments);
        next = page.next;
    }
    comments.sort_by(|a, b| a.created_at.cmp(&b.created_at));
    Ok(Some(comments))
}

/// Every item with every comment, through `ask`, which answers a GraphQL query with its `data`.
pub(super) fn read_items_with_comments(
    project: &str,
    ask: &mut impl FnMut(&str) -> Result<Value, Error>,
) -> Result<Vec<Item>, Error> {
    let (mut items, mut after) = (Vec::new(), None);
    loop {
        let data = ask(&page_query_with_comments(project, after.as_deref()))?;
        let (page, next) = parse_page(&data)?;
        for (mut item, node) in page.into_iter().zip(nodes_of(&data)) {
            item.comments = all_comments(project, item.iid, node, Html::Without, ask)?;
            items.push(item);
        }
        match next {
            Some(cursor) => after = Some(cursor),
            None => return Ok(items),
        }
    }
}

pub(super) fn read_items(
    project: &str,
    ask: &mut impl FnMut(&str) -> Result<Value, Error>,
) -> Result<Vec<Item>, Error> {
    let (mut items, mut after) = (Vec::new(), None);
    loop {
        let (page, next) = parse_page(&ask(&page_query(project, after.as_deref()))?)?;
        items.extend(page);
        match next {
            Some(cursor) => after = Some(cursor),
            None => return Ok(items),
        }
    }
}

pub(super) fn read_level(
    project: &str,
    iids: &[u64],
    ask: &mut impl FnMut(&str) -> Result<Value, Error>,
) -> Result<HashMap<u64, Linked>, Error> {
    let mut out = HashMap::new();
    for chunk in iids.chunks(LEVEL_BATCH) {
        out.extend(parse_level(&ask(&level_query(project, chunk))?)?);
    }
    Ok(out)
}

pub(super) fn read_item(
    project: &str,
    iid: u64,
    html: Html,
    ask: &mut impl FnMut(&str) -> Result<Value, Error>,
) -> Result<Item, Error> {
    let data = ask(&item_query(project, iid, html))?;
    let (page, _) = parse_page(&data)?;
    let mut item = page.into_iter().next().ok_or(Error::NotFound(iid))?;
    let node = nodes_of(&data).first().ok_or(Error::NotFound(iid))?;
    item.links = None;
    item.comments = all_comments(project, iid, node, html, ask)?;
    Ok(item)
}

#[cfg(test)]
mod tests {
    use super::super::fixtures::*;
    use super::super::query::{level_query, page_query};
    use super::*;
    use serde_json::json;
    #[test]
    fn a_snapshot_read_follows_an_items_comments_past_one_page() {
        let at = |d: u32| format!("2026-01-0{d}T00:00:00Z");
        let asked = Default::default();
        let mut ask = scripted(
            vec![
                page(
                    vec![
                        full_node(
                            1,
                            vec![notes_widget(
                                vec![note("a", &at(1), false, false)],
                                Some("c1"),
                            )],
                        ),
                        full_node(2, vec![notes_widget(vec![], None)]),
                    ],
                    Some("p2"),
                ),
                page(
                    vec![full_node(
                        1,
                        vec![notes_widget(
                            vec![note("b", &at(2), false, false)],
                            Some("c2"),
                        )],
                    )],
                    None,
                ),
                page(
                    vec![full_node(
                        1,
                        vec![notes_widget(vec![note("c", &at(3), false, false)], None)],
                    )],
                    None,
                ),
                page(
                    vec![full_node(
                        3,
                        vec![notes_widget(vec![note("d", &at(4), false, false)], None)],
                    )],
                    None,
                ),
            ],
            &asked,
        );
        let items = read_items_with_comments("team/app", &mut ask).unwrap();
        assert_eq!(items.iter().map(|i| i.iid).collect::<Vec<_>>(), [1, 2, 3]);
        assert_eq!(bodies(&items[0]), ["a", "b", "c"]);
        assert_eq!(items[1].comments, Some(vec![]));
        assert_eq!(bodies(&items[2]), ["d"]);
        let asked = asked.borrow();
        assert_eq!(asked.len(), 4, "{asked:?}");
        assert!(
            asked[1].contains(r#"iids:["1"]"#) && asked[1].contains(r#"after:"c1""#),
            "{}",
            asked[1]
        );
        assert!(asked[2].contains(r#"after:"c2""#), "{}", asked[2]);
        assert!(
            asked[3].contains(r#"workItems(first:100,after:"p2")"#),
            "{}",
            asked[3]
        );
    }

    #[test]
    fn comments_leave_out_system_notes_and_read_oldest_first() {
        let asked = Default::default();
        let mut ask = scripted(
            vec![page(
                vec![full_node(
                    1,
                    vec![notes_widget(
                        vec![
                            note("newer", "2026-01-03T00:00:00Z", false, true),
                            note("changed the label", "2026-01-02T00:00:00Z", true, false),
                            note("older", "2026-01-01T00:00:00Z", false, false),
                        ],
                        None,
                    )],
                )],
                None,
            )],
            &asked,
        );
        let item = read_item("team/app", 1, Html::Without, &mut ask).unwrap();
        assert_eq!(bodies(&item), ["older", "newer"]);
        let comments = item.comments.unwrap();
        assert_eq!((comments[0].internal, comments[1].internal), (false, true));
        assert_eq!(comments[0].author.as_deref(), Some("mina"));
    }

    #[test]
    fn a_comment_whose_author_is_absent_still_reads() {
        let asked = Default::default();
        let mut ask = scripted(
            vec![page(
                vec![full_node(
                    1,
                    vec![notes_widget(
                        vec![json!({ "system": false, "internal": false,
                            "createdAt": "2026-01-01T00:00:00Z", "body": "x", "author": null })],
                        None,
                    )],
                )],
                None,
            )],
            &asked,
        );
        let item = read_item("team/app", 1, Html::Without, &mut ask).unwrap();
        assert_eq!(item.comments.unwrap()[0].author, None);
    }

    #[test]
    fn one_item_read_from_the_server_carries_its_labels_and_follows_its_comments() {
        let asked = Default::default();
        let mut ask = scripted(
            vec![
                page(
                    vec![full_node(
                        5,
                        vec![
                            json!({ "labels": { "nodes": [{ "title": "SPEC" }] } }),
                            notes_widget(
                                vec![note("a", "2026-01-01T00:00:00Z", false, false)],
                                Some("c1"),
                            ),
                        ],
                    )],
                    None,
                ),
                page(
                    vec![full_node(
                        5,
                        vec![notes_widget(
                            vec![note("b", "2026-01-02T00:00:00Z", false, false)],
                            None,
                        )],
                    )],
                    None,
                ),
            ],
            &asked,
        );
        let item = read_item("team/app", 5, Html::Without, &mut ask).unwrap();
        assert_eq!(item.labels, ["SPEC"]);
        assert_eq!(bodies(&item), ["a", "b"]);
        assert!(asked.borrow()[0].contains(r#"iids:["5"]"#));
    }

    #[test]
    fn one_item_the_server_does_not_hold_is_not_found() {
        let asked = Default::default();
        let mut ask = scripted(vec![page(vec![], None)], &asked);
        assert!(matches!(
            read_item("team/app", 42, Html::Without, &mut ask),
            Err(Error::NotFound(42))
        ));
    }

    #[test]
    fn a_rendered_read_carries_the_html_of_the_body_and_of_every_comment_page() {
        let asked = Default::default();
        let html_note = |body: &str, html: &str, at: &str| {
            json!({ "system": false, "internal": false, "createdAt": at, "body": body,
                    "bodyHtml": html, "author": { "username": "mina" } })
        };
        let mut ask = scripted(
            vec![
                page(
                    vec![full_node(
                        5,
                        vec![
                            json!({ "description": "**hi**", "descriptionHtml": "<p><strong>hi</strong></p>" }),
                            notes_widget(
                                vec![html_note("a", "<p>a</p>", "2026-01-01T00:00:00Z")],
                                Some("c1"),
                            ),
                        ],
                    )],
                    None,
                ),
                page(
                    vec![full_node(
                        5,
                        vec![notes_widget(
                            vec![html_note("b", "<p>b</p>", "2026-01-02T00:00:00Z")],
                            None,
                        )],
                    )],
                    None,
                ),
            ],
            &asked,
        );
        let item = read_item("team/app", 5, Html::With, &mut ask).unwrap();
        assert_eq!(
            (item.desc.as_str(), item.desc_html.as_deref()),
            ("**hi**", Some("<p><strong>hi</strong></p>"))
        );
        let comments = item.comments.unwrap();
        let html: Vec<_> = comments.iter().map(|c| c.body_html.as_deref()).collect();
        assert_eq!(html, [Some("<p>a</p>"), Some("<p>b</p>")]);
        let asked = asked.borrow();
        assert_eq!(asked.len(), 2);
        assert!(
            asked[0].contains("description descriptionHtml") && asked[0].contains("bodyHtml"),
            "{}",
            asked[0]
        );
        assert!(asked[1].contains("bodyHtml"), "{}", asked[1]);
        for q in asked.iter() {
            assert_eq!(q.matches('{').count(), q.matches('}').count(), "{q}");
        }
    }

    #[test]
    fn every_other_read_asks_for_no_html_and_an_item_without_it_carries_none() {
        for q in [
            level_query("team/app", &[3]),
            page_query("team/app", None),
            page_query_with_comments("team/app", None),
            item_query("team/app", 5, Html::Without),
            comments_query("team/app", 5, "c", Html::Without),
        ] {
            assert!(!q.contains("Html"), "{q}");
        }
        let asked = Default::default();
        let mut ask = scripted(
            vec![page(
                vec![full_node(
                    5,
                    vec![notes_widget(
                        vec![note("a", "2026-01-01T00:00:00Z", false, false)],
                        None,
                    )],
                )],
                None,
            )],
            &asked,
        );
        let item = read_item("team/app", 5, Html::With, &mut ask).unwrap();
        assert_eq!(item.desc_html, None);
        assert_eq!(item.comments.unwrap()[0].body_html, None);
    }

    #[test]
    fn a_failed_comment_page_fails_the_whole_read() {
        let mut calls = 0;
        let mut ask = |_: &str| {
            calls += 1;
            if calls == 1 {
                Ok(page(
                    vec![full_node(1, vec![notes_widget(vec![], Some("c1"))])],
                    None,
                ))
            } else {
                Err(Error::Server("HTTP 500".into()))
            }
        };
        assert!(matches!(
            read_items_with_comments("team/app", &mut ask),
            Err(Error::Server(_))
        ));
    }

    #[test]
    fn a_next_page_without_a_cursor_is_an_error_not_a_short_list() {
        let asked = Default::default();
        let widget = json!({ "notes": { "pageInfo": { "hasNextPage": true, "endCursor": null }, "nodes": [] } });
        let mut ask = scripted(vec![page(vec![full_node(1, vec![widget])], None)], &asked);
        assert!(matches!(
            read_items_with_comments("team/app", &mut ask),
            Err(Error::Malformed { .. })
        ));
    }

    #[test]
    fn a_further_page_without_the_comments_is_an_error_not_a_short_list() {
        let asked = Default::default();
        let mut ask = scripted(
            vec![
                page(
                    vec![full_node(1, vec![notes_widget(vec![], Some("c1"))])],
                    None,
                ),
                page(vec![full_node(1, vec![])], None),
            ],
            &asked,
        );
        assert!(matches!(
            read_items_with_comments("team/app", &mut ask),
            Err(Error::Malformed { .. })
        ));
    }

    #[test]
    fn an_item_without_the_comments_widget_has_comments_not_recorded() {
        let asked = Default::default();
        let mut ask = scripted(vec![page(vec![full_node(1, vec![])], None)], &asked);
        let items = read_items_with_comments("team/app", &mut ask).unwrap();
        assert_eq!(items[0].comments, None);
    }

    #[test]
    fn a_comment_that_does_not_say_whether_it_is_internal_is_an_error() {
        let asked = Default::default();
        let mut ask = scripted(
            vec![page(
                vec![full_node(
                    1,
                    vec![notes_widget(
                        vec![
                            json!({ "system": false, "createdAt": "2026-01-01T00:00:00Z", "body": "x" }),
                        ],
                        None,
                    )],
                )],
                None,
            )],
            &asked,
        );
        assert!(matches!(
            read_item("team/app", 1, Html::Without, &mut ask),
            Err(Error::Malformed { .. })
        ));
    }

    #[test]
    fn one_item_read_from_the_server_does_not_ask_for_its_links() {
        assert!(!item_query("team/app", 5, Html::Without).contains("linkedItems"));
        assert!(page_query_with_comments("team/app", None).contains("linkedItems"));
        assert!(page_query("team/app", None).contains("linkedItems"));
        let asked = Default::default();
        let mut ask = scripted(
            vec![page(
                vec![full_node(5, vec![notes_widget(vec![], None)])],
                None,
            )],
            &asked,
        );
        let item = read_item("team/app", 5, Html::Without, &mut ask).unwrap();
        assert_eq!(item.links, None);
    }

    #[test]
    fn a_page_item_with_more_labels_than_one_page_is_an_error_naming_it() {
        let asked = Default::default();
        let mut ask = scripted(
            vec![page(
                vec![
                    full_node(1, vec![labels_widget(&["SPEC"], false)]),
                    full_node(2, vec![labels_widget(&["bug"], true)]),
                ],
                None,
            )],
            &asked,
        );
        names_too_many_labels(read_items_with_comments("team/app", &mut ask), 2);
        let (items, _) = parse_page(&page(
            vec![full_node(1, vec![labels_widget(&["SPEC", "bug"], false)])],
            None,
        ))
        .unwrap();
        assert_eq!(items[0].labels, ["SPEC", "bug"]);
    }

    #[test]
    fn one_item_with_more_labels_than_one_page_is_an_error_naming_it() {
        let asked = Default::default();
        let mut ask = scripted(
            vec![page(
                vec![full_node(
                    5,
                    vec![labels_widget(&["SPEC"], true), notes_widget(vec![], None)],
                )],
                None,
            )],
            &asked,
        );
        names_too_many_labels(read_item("team/app", 5, Html::Without, &mut ask), 5);
    }
}
