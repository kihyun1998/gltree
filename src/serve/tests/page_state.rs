const SCRIPTS: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/src/serve/page/script");

const STATE_SCRIPT: &str = "state.js";

const ASSIGNMENTS: &[&str] = &[
    "=", "+=", "-=", "*=", "/=", "%=", "**=", "<<=", ">>=", ">>>=", "&=", "|=", "^=", "&&=", "||=",
    "??=",
];

const CHANGING_CALLS: &[&str] = &[
    "add",
    "clear",
    "copyWithin",
    "delete",
    "fill",
    "pop",
    "push",
    "reverse",
    "set",
    "shift",
    "sort",
    "splice",
    "unshift",
];

#[test]
fn only_the_state_script_writes_to_the_page_state() {
    let scripts = scripts();
    let state = scripts.iter().find(|(name, _)| name == STATE_SCRIPT);
    assert!(
        state.is_some_and(|(_, script)| !state_writes(script).is_empty()),
        "{STATE_SCRIPT} holds no write to the page state, so this check reads nothing"
    );
    let outside: Vec<String> = scripts
        .iter()
        .filter(|(name, _)| name != STATE_SCRIPT)
        .flat_map(|(name, script)| {
            state_writes(script)
                .into_iter()
                .map(move |(line, source)| format!("{name}:{line}: {source}"))
        })
        .collect();
    assert!(
        outside.is_empty(),
        "a script other than {STATE_SCRIPT} writes to the page state:\n{}\n\
         Call the function of {STATE_SCRIPT} that makes this change, or add one there named for \
         what the user did: a redraw bug is traced by reading that one file (#55; \
         docs/map/serving-the-viewer.md, \"The page state\").",
        outside.join("\n")
    );
}

#[test]
fn each_state_write_form_is_read() {
    let writes = "page.a = 1
page.a=-1
page.a.b = 1
page.a[b] = 1
page.a[b[0]].c = 1
page?.a[b] ??= 1
page.a += 1
page.a >>>= 1
page.a &&= 1
page.a++
page.a --
const t = ++page.a
--page.a
page.a.add(1)
page.a.b.delete(1)
if (!page.a.delete(k)) go()
page.a?.clear()
page.a.add?.(1)
page.a.set (1, 2)
[...page.a.sort()]
delete page.a[1]
Object.assign(page, { a: 1 })
Object.assign(page.a, { b: 1 })
f(page.a, page.b = 1)";
    let read: Vec<&str> = state_writes(writes).into_iter().map(|(_, l)| l).collect();
    assert_eq!(read, writes.lines().collect::<Vec<_>>());
    assert_eq!(state_writes("page.a\n  .b\n  = 1"), [(1, "page.a")]);

    let reads = "page.a == 1
page.a === 1
page.a !== 1
page.a <= 1
page.a >= 1
page.a >> 1
const a = page.a
const f = page => 1
page.a.has(1)
page.a[b].map(c)
page.a.filter(b).sort(c)
page.added(1)
page.a.set
webpage.a = 1
pages.a = 1
++pages.a
page_a = 1
other.page.a = 1
tab.setAttribute('aria-current', 'page')
seen.add(page.a)
Object.assign(old, page.a)
page.a + +b
page.a
++b";
    assert_eq!(state_writes(reads), []);
}

fn scripts() -> Vec<(String, String)> {
    std::fs::read_dir(SCRIPTS)
        .expect("the page's script folder is read")
        .map(|entry| {
            let path = entry.expect("a script's entry is read").path();
            let name = path.file_name().unwrap().to_string_lossy().into_owned();
            let script = std::fs::read_to_string(&path).expect("a script is read");
            (name, script)
        })
        .collect()
}

fn state_writes(script: &str) -> Vec<(usize, &str)> {
    script
        .match_indices("page")
        .filter(|&(at, name)| {
            let (before, after) = (&script[..at], &script[at + name.len()..]);
            let member = before.ends_with('.') && !before.ends_with("...");
            !member
                && !before.ends_with(in_a_name)
                && !after.starts_with(in_a_name)
                && writes(before, after)
        })
        .map(|(at, _)| {
            let start = script[..at].rfind('\n').map_or(0, |i| i + 1);
            let line = script[start..].lines().next().unwrap_or("").trim();
            (script[..at].matches('\n').count() + 1, line)
        })
        .collect()
}

fn writes(before: &str, after: &str) -> bool {
    let (last, rest) = access_path(after);
    let next = rest.trim_start();
    let assigned = ASSIGNMENTS.iter().any(|operator| {
        next.strip_prefix(operator)
            .is_some_and(|value| *operator != "=" || !value.starts_with(['=', '>']))
    });
    let same_line = rest.trim_start_matches([' ', '\t']);
    let stepped = same_line.starts_with("++") || same_line.starts_with("--");
    let changed = CHANGING_CALLS.contains(&last) && next.trim_start_matches("?.").starts_with('(');
    let before = before.trim_end();
    let targeted = ["++", "--", "delete", "Object.assign("]
        .iter()
        .any(|lead| before.ends_with(lead));
    assigned || stepped || changed || targeted
}

fn access_path(after: &str) -> (&str, &str) {
    let (mut last, mut rest) = ("", after);
    loop {
        let next = rest.trim_start();
        let member = next.strip_prefix("?.").or_else(|| next.strip_prefix('.'));
        let step = member.unwrap_or(next).trim_start();
        if step.starts_with('[') {
            (last, rest) = ("", past_brackets(step));
        } else if member.is_some() && step.starts_with(in_a_name) {
            let end = step.find(|c| !in_a_name(c)).unwrap_or(step.len());
            (last, rest) = step.split_at(end);
        } else {
            return (last, rest);
        }
    }
}

fn past_brackets(text: &str) -> &str {
    let mut depth = 0;
    for (i, c) in text.char_indices() {
        match c {
            '[' => depth += 1,
            ']' => depth -= 1,
            _ => {}
        }
        if depth == 0 {
            return &text[i + 1..];
        }
    }
    ""
}

fn in_a_name(c: char) -> bool {
    c.is_alphanumeric() || c == '_' || c == '$'
}
