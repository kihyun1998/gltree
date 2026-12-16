const STYLE: &str = include_str!("../page/style.css");

const MAY_OUTLINE: &[(&str, &str)] = &[(
    ".res[aria-selected=true]",
    "a search result never takes focus: focus stays in the search box, which points at it with aria-activedescendant",
)];

#[test]
fn a_chosen_control_is_drawn_without_an_outline() {
    let css = without_comments(STYLE);
    let chosen = chosen_rules(&css);
    assert!(
        !chosen.is_empty(),
        "no rule in style.css selects a chosen state, so this check reads nothing"
    );
    let outlined = outlined(&chosen);
    assert!(
        outlined.is_empty(),
        "style.css draws a chosen control with an outline, which replaces its focus ring: {}. \
         Draw the chosen state with a border (under forced colours) or an inset box-shadow, \
         as .kpi button[aria-pressed=true] does (#53; docs/map/serving-the-viewer.md, \
         \"Chosen controls and marks under forced colours\"). A chosen element that never \
         takes focus goes in MAY_OUTLINE with its reason.",
        outlined.join(", ")
    );
}

#[test]
fn every_chosen_marker_the_page_uses_is_read() {
    let css = without_comments(
        "@charset \"utf-8\";@import url(x.css);.k[aria-pressed=true]{outline:0}\
         /* { */@media (forced-colors: active){.a[aria-pressed=true]{color:red;outline:0}}\
         .b[aria-checked=\"true\"]{outline-color:red}.x,.c[aria-selected=true]{outline:1px}\
         .d[aria-current=page]{outline-offset:1px}.e.on{outline:1px}.on .f{outline:1px}\
         .one{outline:1px}.g[aria-pressed=true]{border:1px}\
         .res[aria-selected=true]{outline:1px}\
         .h[aria-pressed = true]{outline:0}.i[aria-pressed=true i]{outline:0}\
         .j[aria-checked=true]{OUTLINE:0}.l[aria-selected=true]{all:unset}\
         .m[aria-pressed=true]:focus-visible{outline:0}.n.on:not(:focus-visible){outline:0}\
         .o.on::after{outline:0}.r.on::marker{outline:0}.s.on:after{outline:0}.t.on:before{outline:0}.p[aria-current=false]{outline:0}\
         .q:not([aria-pressed=true]){outline:0}",
    );
    assert_eq!(
        outlined(&chosen_rules(&css)),
        [
            ".k[aria-pressed=true]",
            ".a[aria-pressed=true]",
            ".b[aria-checked=\"true\"]",
            ".c[aria-selected=true]",
            ".d[aria-current=page]",
            ".e.on",
            ".h[aria-pressed = true]",
            ".i[aria-pressed=true i]",
            ".j[aria-checked=true]",
            ".l[aria-selected=true]",
        ]
    );
}

fn outlined<'a>(rules: &[(&'a str, &str)]) -> Vec<&'a str> {
    rules
        .iter()
        .copied()
        .filter(|(selector, _)| !MAY_OUTLINE.iter().any(|(may, _)| may == selector))
        .filter(|(_, block)| {
            block.split(';').any(|declaration| {
                declaration.split(':').next().is_some_and(|property| {
                    let property = property.trim().to_ascii_lowercase();
                    property.starts_with("outline") || property == "all"
                })
            })
        })
        .map(|(selector, _)| selector)
        .collect()
}

fn chosen_rules(css: &str) -> Vec<(&str, &str)> {
    rules(css)
        .into_iter()
        .flat_map(|(selectors, block)| selectors.split(',').map(move |s| (s.trim(), block)))
        .filter(|(selector, _)| chosen(subject(selector)))
        .collect()
}

fn rules(css: &str) -> Vec<(&str, &str)> {
    let mut found = Vec::new();
    let mut start = 0;
    while let Some(at) = css[start..].find(['{', '}']).map(|at| start + at) {
        let prelude = css[start..at].rsplit(';').next().unwrap_or("").trim();
        start = at + 1;
        if css[at..].starts_with('}') || prelude.starts_with('@') {
            continue;
        }
        let close = at + css[at..].find('}').expect("style.css closes every rule");
        let block = &css[at + 1..close];
        assert!(
            !block.contains('{'),
            "style.css nests a rule inside {prelude}: teach this check to read nested rules"
        );
        found.push((prelude, block));
        start = close + 1;
    }
    found
}

fn subject(selector: &str) -> &str {
    let mut depth = 0;
    let mut from = 0;
    for (i, c) in selector.char_indices() {
        match c {
            '(' | '[' => depth += 1,
            ')' | ']' => depth -= 1,
            '>' | '+' | '~' if depth == 0 => from = i + 1,
            c if c.is_whitespace() && depth == 0 => from = i + 1,
            _ => {}
        }
    }
    &selector[from..]
}

fn chosen(subject: &str) -> bool {
    let lower = subject.to_ascii_lowercase();
    if [":not(:focus", "::", ":before", ":after"]
        .iter()
        .any(|pseudo| lower.contains(pseudo))
    {
        return false;
    }
    let top = outside_parentheses(subject);
    if top.to_ascii_lowercase().contains(":focus") {
        return false;
    }
    top.split('[')
        .skip(1)
        .filter_map(|attribute| attribute.split(']').next())
        .any(chosen_attribute)
        || top.match_indices(".on").any(|(i, _)| {
            !top[i + 3..].starts_with(|c: char| c.is_alphanumeric() || c == '-' || c == '_')
        })
}

fn outside_parentheses(subject: &str) -> String {
    let mut depth = 0;
    subject
        .chars()
        .filter(|&c| {
            match c {
                '(' => depth += 1,
                ')' => depth -= 1,
                _ => return depth == 0,
            }
            false
        })
        .collect()
}

fn chosen_attribute(attribute: &str) -> bool {
    let attribute = attribute.to_ascii_lowercase();
    let (name, value) = match attribute.split_once('=') {
        Some((name, value)) => (
            name.trim(),
            value
                .split_whitespace()
                .next()
                .unwrap_or("")
                .trim_matches(['"', '\'']),
        ),
        None => (attribute.trim(), ""),
    };
    match name {
        "aria-pressed" | "aria-checked" | "aria-selected" => value == "true",
        "aria-current" => value != "false",
        _ => false,
    }
}

fn without_comments(css: &str) -> String {
    let mut out = String::new();
    let mut rest = css;
    while let Some(open) = rest.find("/*") {
        out.push_str(&rest[..open]);
        rest = rest[open + 2..]
            .find("*/")
            .map_or("", |close| &rest[open + 2 + close + 2..]);
    }
    out.push_str(rest);
    out
}
