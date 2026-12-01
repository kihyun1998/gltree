use super::LEVEL_BATCH;
use serde_json::Value;

pub(super) fn level_query(project: &str, iids: &[u64]) -> String {
    let iids = iids
        .iter()
        .map(|n| format!("\"{n}\""))
        .collect::<Vec<_>>()
        .join(",");
    format!(
        "query{{project(fullPath:{project}){{workItems(iids:[{iids}],first:{LEVEL_BATCH}){{nodes{{iid title state closedAt webUrl widgets{{\
         ... on WorkItemWidgetDescription{{description}} \
         {LABELS_FRAGMENT} \
         ... on WorkItemWidgetLinkedItems{{linkedItems(first:100){{pageInfo{{hasNextPage}} nodes{{workItem{{\
         iid title state closedAt webUrl widgets{{... on WorkItemWidgetDescription{{description}} \
         {LABELS_FRAGMENT}}}}}}}}}}}}}}}}}}}}}",
        project = Value::String(project.into())
    )
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Html {
    Without,
    With,
}

impl Html {
    fn field(self, name: &str) -> String {
        match self {
            Html::Without => name.into(),
            Html::With => format!("{name} {name}Html"),
        }
    }
}

/// The fields of an item, with `widgets` extended by `extra`.
fn item_fields(extra: &str, html: Html) -> String {
    let desc = html.field("description");
    format!(
        "iid title state closedAt webUrl workItemType{{name}} widgets{{         ... on WorkItemWidgetDescription{{{desc}}}          {LABELS_FRAGMENT}{extra}}}"
    )
}

const LABELS_FRAGMENT: &str =
    "... on WorkItemWidgetLabels{labels(first:100){pageInfo{hasNextPage} nodes{title}}}";

const LINKS_FRAGMENT: &str = "          ... on WorkItemWidgetLinkedItems{linkedItems(first:100){pageInfo{hasNextPage} nodes{workItem{iid}}}}";

/// `,after:"cursor"` for a connection's arguments, or nothing on its first page.
fn after_arg(after: Option<&str>) -> String {
    after
        .map(|a| format!(",after:{}", Value::String(a.into())))
        .unwrap_or_default()
}

/// One page of an item's comments, after `after` (a cursor from the previous page).
fn notes_fragment(after: Option<&str>, html: Html) -> String {
    let after = after_arg(after);
    let body = html.field("body");
    format!(
        " ... on WorkItemWidgetNotes{{notes(first:100,filter:ONLY_COMMENTS{after}){{pageInfo{{hasNextPage endCursor}} nodes{{system internal createdAt {body} author{{username}}}}}}}}"
    )
}

fn page_query_with(project: &str, after: Option<&str>, extra: &str) -> String {
    let after = after_arg(after);
    format!(
        "query{{project(fullPath:{project}){{workItems(first:100{after}){{pageInfo{{hasNextPage endCursor}}          nodes{{{fields}}}}}}}}}",
        project = Value::String(project.into()),
        fields = item_fields(&format!("{LINKS_FRAGMENT}{extra}"), Html::Without),
    )
}

/// One page of every work item, after `after` (a cursor from the previous page).
pub(super) fn page_query(project: &str, after: Option<&str>) -> String {
    page_query_with(project, after, "")
}

/// One page of every work item with the first page of each one's comments.
pub(super) fn page_query_with_comments(project: &str, after: Option<&str>) -> String {
    page_query_with(project, after, &notes_fragment(None, Html::Without))
}

pub(super) fn item_query(project: &str, iid: u64, html: Html) -> String {
    format!(
        "query{{project(fullPath:{project}){{workItems(iids:[\"{iid}\"],first:1){{nodes{{{fields}}}}}}}}}",
        project = Value::String(project.into()),
        fields = item_fields(&notes_fragment(None, html), html),
    )
}

pub(super) fn comments_query(project: &str, iid: u64, after: &str, html: Html) -> String {
    format!(
        "query{{project(fullPath:{project}){{workItems(iids:[\"{iid}\"],first:1){{nodes{{widgets{{{notes}}}}}}}}}}}",
        project = Value::String(project.into()),
        notes = notes_fragment(Some(after), html),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_page_query_carries_the_cursor_only_after_the_first_page() {
        assert!(!page_query("team/app", None).contains("after:"));
        let q = page_query("team/app", Some("ab\"c"));
        assert!(q.contains(r#"after:"ab\"c""#), "{q}");
        assert_eq!(q.matches('{').count(), q.matches('}').count(), "{q}");
    }

    #[test]
    fn only_the_comment_reads_ask_for_comments() {
        for q in [
            page_query("team/app", None),
            page_query("team/app", Some("c")),
            level_query("team/app", &[3]),
        ] {
            assert!(!q.contains("Notes") && !q.contains("notes("), "{q}");
        }
        for q in [
            page_query_with_comments("team/app", None),
            item_query("team/app", 5, Html::Without),
            comments_query("team/app", 5, "ab\"c", Html::Without),
        ] {
            assert!(q.contains("notes(first:100,filter:ONLY_COMMENTS"), "{q}");
            assert_eq!(q.matches('{').count(), q.matches('}').count(), "{q}");
        }
    }

    #[test]
    fn the_query_names_the_project_and_writes_the_item_numbers_in() {
        let q = level_query("team/app", &[3, 12]);
        assert!(q.contains(r#"project(fullPath:"team/app")"#), "{q}");
        assert!(q.contains(r#"workItems(iids:["3","12"],first:100)"#), "{q}");
        assert!(
            q.contains("linkedItems(first:100){pageInfo{hasNextPage}"),
            "{q}"
        );
        assert_eq!(q.matches('{').count(), q.matches('}').count(), "{q}");
    }

    #[test]
    fn the_level_query_asks_the_url_and_labels_of_each_item_and_each_linked_item() {
        let q = level_query("team/app", &[3]);
        let (own, linked) = q.split_once("linkedItems").unwrap();
        for part in [own, linked] {
            assert!(part.contains("webUrl"), "{part}");
            assert!(
                part.contains(
                    "... on WorkItemWidgetLabels{labels(first:100){pageInfo{hasNextPage} nodes{title}}}"
                ),
                "{part}"
            );
        }
    }

    #[test]
    fn every_read_of_labels_asks_one_page_of_100_and_whether_there_is_more() {
        for q in [
            level_query("team/app", &[3]),
            page_query("team/app", None),
            page_query_with_comments("team/app", None),
            item_query("team/app", 5, Html::Without),
        ] {
            let asked = q.matches("labels").count();
            assert!(asked > 0, "{q}");
            assert_eq!(
                q.matches("labels(first:100){pageInfo{hasNextPage} nodes{title}}")
                    .count(),
                asked,
                "{q}"
            );
            assert_eq!(q.matches('{').count(), q.matches('}').count(), "{q}");
        }
    }

    #[test]
    fn the_level_query_asks_when_each_item_and_each_linked_item_closed() {
        let q = level_query("team/app", &[3]);
        let (own, linked) = q.split_once("linkedItems").unwrap();
        for part in [own, linked] {
            assert!(part.contains(" closedAt "), "{part}");
        }
    }
}
