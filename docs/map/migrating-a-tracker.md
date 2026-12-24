# Migrating a tracker

## What it is
`gltree migrate`: a tracker written in the first-line format turned into headers, every derived list
filled and every missing link planned, as a dry run, a saved snapshot, or written to the server.

## Governing decisions
- [ADR-0004](../adr/0004-references-live-in-a-toml-header.md) — gltree reads the header only; a
  first-line tracker is turned into headers by `migrate`, which alone still reads the old lines.

## Design model
- **The old head** (`read_head`): from the top of a description, or of the body under a header that
  `parse` takes and that holds derived lists alone (what `sync N` or `new --parent N` writes
  over an old head; maintainer, #22, 2026-12-23), every head line, blank lines between them
  allowed, up to the first line that is not one.
- **One rule for a head line** (`read_line`, split at `: `; maintainer, #68, 2026-12-23): `Parent`, a
  from word, a related word, `Blocked by` or `Depends on` whose value opens with a number, or a line
  whose key, lowercased with spaces as `_`, is a declared extra key, taken whole as its string.
  `check`'s `old-header` reads a body's first line by the same function (`old_head`), so it reports
  exactly the lines this moves or lists, prose such as `From: #1 is quoted here` included. Only the
  words differ: `check` takes them from the repo config's `old_head_keys`
  (`Words::of_old_head_keys`), `migrate` from its options, since once a tracker is migrated nothing
  else reads them. `From` and `Related` are always known. The keys are a list, not a shape: a first cut
  that judged by shape also flagged a prose line (`Covers gaps: #2 (…) + #3 (…)`)
  (commit 49a434f, 2026-10-22).
- **A `Parent` that reads on is a sentence** (`of_a_reason`): with one number and then a letter, a
  digit, a `+` or a quotation mark (`Parent: #1 is quoted here`, `Parent: #1's state`), it is no head
  line; any other mark after the number starts a reason. No other key has this rule. A key line whose value does not open with a number
  (`Blocked by: none — #4 landed`) ends the head and stays in the body.
- **Every `#N` in such a value is a reference** (`numbers`, #22), whatever stands between them, except
  one inside parentheses, which is part of the reason (`in_parentheses`; maintainer, #22, 2026-12-23):
  `#4 (split from #7), #5` is 4 and 5. A parenthesis that never closes holds nothing back.
  `next_number` also passes over what cannot be an issue here: a `#` after an ASCII
  letter or digit (`group/app#7`, another project's issue) or `&` (`&#39;`), digits an ASCII letter
  follows (`#00ff00`), and `#0`.
- **`related` is a derived list where every number in it is mirrored** (`read_heads`; maintainer, #68,
  2026-12-24): that item's own header names this one under `related`, or this run writes that mirror.
  It cannot be written where the number is not on the tracker, or that item's header is out of form,
  or that item is itself left for a decision; there the header is a person's, and so is one with a note
  or any other key, and the old head under it is not read. Counting only the mirrors already there
  would let a second run plan a change: the first leaves the head and writes the mirror the second then
  counts (run, 2026-12-24). Nothing is lost by reading: the header's numbers stay and the old
  line's join them.
- **Whether an item is left for a decision can hang on another's being left**, since a head is read only
  where each mirror its header waits for will be written (`read_heads`, `undecided_among`). Every
  description is read once; then the items whose head asks for a decision are settled in turn: one
  that waits for no other is listed, and one that waits for a listed item is left, its mirrors written.
- **Items left for a decision whose `related` lists form a ring are all listed** (`on_a_ring`;
  maintainer, #68, 2026-12-24), and what points at them from outside a ring is left where it is. No
  answer keeps the mirror rule for every item of such a ring: each is listed only if the next is not.
  Listing them leaves their descriptions as they are, so a second run reads the same ring and plans
  nothing. Left unlisted, they would get their mirrors from the first run, and the second would list
  them and move the head of an item that names one (run, 2026-12-24). Where one item of the ring also
  waits for a listed item outside any ring, that item is left and there is no ring. On 20,000 made-up
  trackers no second run planned a change (2026-12-24).
- **What a person decides** (`Why`, `for_a_person`, `OldHead::Undecided`, `Plan::undecided`):
  `Parent` or `From` naming two different numbers, on one line or on two lines of the key
  (maintainer, #22, 2026-12-23), a `Parent` with a reason, and a line of any key whose numbers
  include the item's own (maintainer, #68, 2026-12-23). The plan lists the item with those lines, `--apply` and `--out` leave its whole
  description as it was, derived lists included, and a later run moves it once a person has edited it,
  also where `sync` or `new --parent` put a header of derived lists over it meanwhile. What its header
  names still gets its mirrors and links. gltree picks no number.
- **A note is the reason alone** (`note`, `reason`; maintainer, #23, 2026-12-23), the shape an item made
  with `gltree new` has. At either end of the text after a number, every mark that stands apart is
  dropped, whatever it is (`#4. a`, `#4 → a`; `stands_apart`): what a space or the text's edge bounds,
  with no letter, digit, parenthesis, quotation mark or `+` in it. A mark joined to the reason stays (`/api`,
  `.gitignore`, `-1`, `--flag`, a backtick, `[`), except `,`, `·`, `;`, `:`, `—` and `–`, which always go
  (`:smile: a` gives `smile: a`), and `-`, `/` and `.` where no letter or digit follows them, or
  precedes them at the end (`(a)/#5`, `#4.(a)`). The full stops at the reason's end and the parentheses
  around the whole of it go too. A word or a `+` between two numbers stays, since it may be the
  reason's own: `#4 and #5` gives `and`, `#4 (a) and #5 (b)` gives `#4: (a) and; #5: b`. One reason on a line is the note as it is; several
  each follow their number (`#4: a; #5: b`); none gives no note. Two lines of one key join lists and notes
  with `; `. A `from` equal to the `parent` keeps the parent and moves its note there.
- `Parent: #4.` has no reason, so it moves with no note, as `Blocked by: #4.` does (#68).
- **The body** is everything after the last head line, leading blank lines dropped; the header adds one
  blank line back; the rest is byte for byte.
- **The plan** (`plan`): heads turned into headers over a copy, every derived list filled from that copy
  (`derived::expected_in` / `rebuilt`), then each reference the old tracker lacks a link for, each pair
  once — only where the old item recorded links, and never from an item to itself, also where its own
  header names it (maintainer, #68, 2026-12-24); `check` reports that header. Only items whose
  description changes or that need a decision are listed, so a migrated tracker plans nothing.
- **Modes**: `--snapshot` plans from a file; `--out` saves the tracker as it would read afterwards
  (`applied`) for `check --snapshot`; `--apply` (repo config needed) writes every description, then
  every link, and a failure says how far it got — a rerun picks up, since written items plan nothing.
- Measured: dry runs on each consumer's snapshot — one migrated to a clean `check`; the other left only
  links between related issues that no head line names (commit 11bddfb, 2026-10-22).

## Code
- `src/core/migrate.rs — Words, Words::of_old_head_keys, Change, Why, Undecided, Plan, in_parentheses, next_number, numbers, SEPARATORS, JOINERS, QUOTES, of_a_reason, stands_apart, after_mark, before_mark, without_separators, inside_parentheses, reason, note, Line, read_line, old_head, Lines, OldHead, HeadLine, for_a_person, read_head, WaitsOn, on_a_ring, undecided_among, read_heads, plan, applied, apply, counts, render, to_json, JSON_VERSION`
- `src/cli/commands.rs — Command::Migrate`; `src/cli/dispatch.rs — run_in_clone`

## Reference behaviour
**None.**

## Cross-cutting invariants
- [Every reference has a link](every-reference-has-a-link.md) — the plan adds the links references lack.
- [Not recorded is not none](not-recorded-is-not-none.md) — no link is planned for an item whose links were not recorded.
- [An error names what it read](an-error-names-what-it-read.md) — a header `plan` cannot write names the item's description.

## Blast radius
- [holding-references-in-the-header](holding-references-in-the-header.md) — a migrated description that `parse` refuses keeps its new header but gets no derived lists, silently (`plan`'s `let Ok(split) … else`).
- [keeping-the-derived-lists](keeping-the-derived-lists.md) — the plan's lists are `rebuilt`; a `sync` of an item left for a decision puts a header over its old head, which `read_head` reads under only where it holds derived lists alone.
- [checking-the-tracker](checking-the-tracker.md) — `old-header` and `stray-link` are what a migration leaves for a person; a change to `read_line` changes what `old-header` reports.
- [keeping-a-snapshot](keeping-a-snapshot.md) — `--out` writes through `replace_file`.
- [the-command-line-contract](the-command-line-contract.md) — the dry run's text and `--json` (version 2) are output; a new kind of planned item changes the shape.

## Known holes / open
- An old head under a header that is a person's is neither moved nor listed; `check` reports it as
  `old-header`, and a person moves the line into the header.
- A link between related items with no related line in either head is not explained; `check` reports it as `stray-link` and the consumer decides each one.
- A head line in the middle of a body is not read, and `check` does not report it either.
