const STYLE: &str = include_str!("../page/style.css");

const FOCUS_RULE: &str = ":focus-visible";

const RING_INSIDE: &[(&str, &str)] = &[
    (
        ".gh:focus-visible",
        "a version group header stuck at the top of the list loses the ring's top side to the list's scroll edge",
    ),
    (
        ".li:focus-visible",
        "a row scrolled against its stuck group header, or brought to the list's bottom edge, loses the ring's side there to the header or the scroll edge",
    ),
];

const MAY_OUTLINE: &[(&str, &str)] = &[
    (
        ".res[aria-selected=true]",
        "a search result never takes focus: focus stays in the search box, which points at it with aria-activedescendant",
    ),
    (
        ".list .hl",
        "the selected row's highlight is a span drawn behind the rows; the row takes focus, the highlight never does",
    ),
    (
        ".switch i",
        "the switch's track is an <i> inside the switch; the switch takes focus, its track never does",
    ),
    (
        ".pg",
        "a progress bar is a span inside a row, a hero number or a menu entry, which take focus; the bar never does",
    ),
];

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
fn an_outline_never_replaces_a_focus_ring() {
    let css = without_comments(STYLE);
    let rules = selector_rules(&css);
    assert!(
        sets_a_ring(&rules),
        "style.css has no {FOCUS_RULE} rule that sets an outline, so the page draws no focus ring of its own"
    );
    let unguarded = unguarded(&rules);
    assert!(
        unguarded.is_empty(),
        "style.css sets an outline that replaces or removes the focus ring of an element that \
         takes focus: {}. Only {FOCUS_RULE} draws the ring: it may set outline (a drawn one), \
         outline-color and outline-offset; a RING_INSIDE selector only outline-offset. Guard any \
         other rule with :not(:focus-visible), as .hit does, or, for an element that never takes \
         focus, list it in MAY_OUTLINE with its reason (#60; docs/map/serving-the-viewer.md, \
         \"The focus ring\").",
        unguarded.join(", ")
    );
}

#[test]
fn each_focus_guard_form_is_read() {
    let css = without_comments(
        ":focus-visible{outline:2px solid}@media (forced-colors:active){:focus-visible{outline-color:red}}\
         .gh:focus-visible,.y:focus-visible{outline-offset:-2px}\
         .a{outline:1px}.b:not(:focus-visible){outline:1px}.c:NOT( :focus-visible ){outline:0}.g:not(:hover){outline:1px}\
         .l:not(:focus){outline:1px}.m:not( :focus-within ){outline:1px}\
         .d:not(:focus-visible) .e{outline:1px}.f:focus-visible{outline:0}.x :focus-visible{outline:0}\
         .h,.i:not(:focus-visible){outline-offset:1px}.res[aria-selected=true]{outline:1px}\
         .j{all:unset}.k{border:1px}",
    );
    assert_eq!(
        unguarded(&selector_rules(&css)),
        [
            ".y:focus-visible",
            ".a",
            ".g:not(:hover)",
            ".d:not(:focus-visible) .e",
            ".f:focus-visible",
            ".x :focus-visible",
            ".h",
            ".j"
        ]
    );
}

#[test]
fn each_focus_rule_form_is_read() {
    let css = without_comments(
        ":focus-visible{outline:2px solid red;outline-offset:2px}:focus-visible{outline-color:red}\
         :focus-visible{outline:auto}:focus-visible{OUTLINE:1px DOTTED}\
         :focus-visible{outline:none}:focus-visible{outline:2px none}:focus-visible{outline:0 solid}\
         :focus-visible{outline:0px solid}:focus-visible{outline-style:none}:focus-visible{outline-width:0}\
         :focus-visible{all:unset}.gh:focus-visible{outline-offset:-2px}.li:focus-visible{outline:0}\
         .gh:focus-visible{outline-color:red}",
    );
    assert!(sets_a_ring(&selector_rules(&css)));
    assert!(!sets_a_ring(&selector_rules(
        ":focus-visible{outline-offset:2px}:focus-visible{outline-color:red}.x:focus-visible{outline:1px solid}"
    )));
    assert_eq!(
        unguarded(&selector_rules(&css)),
        [
            ":focus-visible",
            ":focus-visible",
            ":focus-visible",
            ":focus-visible",
            ":focus-visible",
            ":focus-visible",
            ":focus-visible",
            ".li:focus-visible",
            ".gh:focus-visible"
        ]
    );
}

#[test]
fn each_chosen_marker_form_is_read() {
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
         .u.on:not( :focus-visible ){outline:0}.v.on:not(:focus){outline:0}\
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

fn unguarded<'a>(rules: &[(&'a str, &str)]) -> Vec<&'a str> {
    rules
        .iter()
        .copied()
        .filter(|&(selector, block)| {
            if selector == FOCUS_RULE {
                !outline_declarations(block).all(|(property, value)| {
                    property == "outline-color"
                        || property == "outline-offset"
                        || property == "outline" && draws(&value)
                })
            } else if RING_INSIDE.iter().any(|(inside, _)| *inside == selector) {
                !outline_declarations(block).all(|(property, _)| property == "outline-offset")
            } else {
                !outlined(&[(selector, block)]).is_empty() && !guarded(subject(selector))
            }
        })
        .map(|(selector, _)| selector)
        .collect()
}

fn guarded(subject: &str) -> bool {
    let subject: String = subject
        .chars()
        .filter(|c| !c.is_whitespace())
        .collect::<String>()
        .to_ascii_lowercase();
    [
        ":not(:focus)",
        ":not(:focus-visible)",
        ":not(:focus-within)",
    ]
    .iter()
    .any(|guard| subject.contains(guard))
}

fn sets_a_ring(rules: &[(&str, &str)]) -> bool {
    rules.iter().any(|&(selector, block)| {
        selector == FOCUS_RULE
            && outline_declarations(block).any(|(property, _)| property == "outline")
    })
}

fn outline_declarations(block: &str) -> impl Iterator<Item = (String, String)> + '_ {
    block.split(';').filter_map(|declaration| {
        let (property, value) = declaration.split_once(':')?;
        let property = property.trim().to_ascii_lowercase();
        (property.starts_with("outline") || property == "all")
            .then(|| (property, value.trim().to_ascii_lowercase()))
    })
}

fn draws(outline: &str) -> bool {
    let words: Vec<&str> = outline.split_whitespace().collect();
    words.iter().any(|word| {
        [
            "auto", "solid", "dotted", "dashed", "double", "groove", "ridge", "inset", "outset",
        ]
        .contains(word)
    }) && !words
        .iter()
        .any(|word| word.trim_end_matches("px").parse::<f64>() == Ok(0.0))
}

fn chosen_rules(css: &str) -> Vec<(&str, &str)> {
    selector_rules(css)
        .into_iter()
        .filter(|(selector, _)| chosen(subject(selector)))
        .collect()
}

fn selector_rules(css: &str) -> Vec<(&str, &str)> {
    rules(css)
        .into_iter()
        .flat_map(|(selectors, block)| selectors.split(',').map(move |s| (s.trim(), block)))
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
    if guarded(subject)
        || ["::", ":before", ":after"]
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
