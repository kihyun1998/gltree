# Migrating a tracker

## What it is
`gltree migrate`: a tracker written in the first-line format turned into headers, every derived list
filled and every missing link planned, as a dry run, a saved snapshot, or written to the server.

## Governing decisions
- [ADR-0004](../adr/0004-references-live-in-a-toml-header.md) — gltree reads the header only; a
  first-line tracker is turned into headers by `migrate`, which alone still reads the old lines.

## Design model
- **The old head** (`read_head`): from the top of a description, or of the body under a header that
  `parse` takes and that holds `children` and `blocks` alone (what `sync N` or `new --parent N` writes
  over an old head; maintainer, #22, 2026-12-23), every head line, blank lines between them
  allowed, up to the first line that is not one. A head line (`read_line`, split at `: `) is
  `Parent: #N` with nothing after one number; a from word, a related word, `Blocked by` or
  `Depends on` whose value opens with a number; or a line whose key, lowercased with spaces as `_`, is
  a declared extra key, taken whole as its string. A key line whose value does not open with a number
  (`Blocked by: none — #4 landed`) ends the head and stays in the body.
- **Every `#N` in such a value is a reference** (`numbers`, #22), whatever stands between them, except
  one inside parentheses, which is part of the reason (`in_parentheses`; maintainer, #22, 2026-12-23):
  `#4 (split from #7), #5` is 4 and 5. A parenthesis that never closes holds nothing back.
  `next_number` also passes over what cannot be an issue here: a `#` after an ASCII
  letter or digit (`group/app#7`, another project's issue) or `&` (`&#39;`), digits an ASCII letter
  follows (`#00ff00`), and `#0`.
- **A key that holds one number and is given two is a person's decision** (`OldHead::Undecided`,
  `Plan::undecided`; maintainer, #22, 2026-12-23): `Parent` or `From` naming two different numbers, on
  one line or on two lines of the key. The plan lists the item with those lines, `--apply` and `--out`
  leave its whole description as it was, derived lists included, and a later run moves it once a person
  has edited it, also where `sync` or `new --parent` put a header of `children` and `blocks` over it
  meanwhile. gltree picks neither number.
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
- **Whether a `Parent` line is a head line does not follow from its note** (`numbers_alone`):
  `Parent: #4.` has no reason and still ends the head, as before #23.
- **The body** is everything after the last head line, leading blank lines dropped; the header adds one
  blank line back; the rest is byte for byte.
- **The plan** (`plan`): heads turned into headers over a copy, every derived list filled from that copy
  (`derived::expected` / `rebuilt`), then each reference the old tracker lacks a link for, each pair
  once — only where the old item recorded links. Only items whose description changes or that need a
  decision are listed, so a migrated tracker plans nothing.
- **Modes**: `--snapshot` plans from a file; `--out` saves the tracker as it would read afterwards
  (`applied`) for `check --snapshot`; `--apply` (repo config needed) writes every description, then
  every link, and a failure says how far it got — a rerun picks up, since written items plan nothing.
- **Words are options, not config**: once a tracker is migrated nothing reads them again; `From` and
  `Related` are always known. `check`'s `old-header` reads the old format with its own reader and the
  repo config's `old_head_keys`: it is the detector, this is the mover, and a line this reader refuses
  (`Parent: #4 (a reason)`) is one `check` reports for a person to move
  ([checking-the-tracker](checking-the-tracker.md); reading, 2026-11-19).
- Measured: dry runs on each consumer's snapshot — one migrated to a clean `check`; the other left only
  links between related issues that no head line names (commit 11bddfb, 2026-10-22).

## Code
- `src/core/migrate.rs — Words, Change, Undecided, Plan, in_parentheses, next_number, numbers, numbers_alone, SEPARATORS, JOINERS, QUOTES, stands_apart, after_mark, before_mark, without_separators, inside_parentheses, reason, note, Line, read_line, Lines, OldHead, read_head, plan, applied, apply, counts, render, to_json, JSON_VERSION`
- `src/cli/commands.rs — Command::Migrate`; `src/cli/dispatch.rs — run_in_clone`

## Reference behaviour
**None.**

## Cross-cutting invariants
- [Every reference has a link](every-reference-has-a-link.md) — the plan adds the links references lack.
- [Not recorded is not none](not-recorded-is-not-none.md) — no link is planned for an item whose links were not recorded.
- [An error names what it read](an-error-names-what-it-read.md) — a header `plan` cannot write names the item's description.

## Blast radius
- [holding-references-in-the-header](holding-references-in-the-header.md) — a migrated description that `parse` refuses keeps its new header but gets no derived lists, silently (`plan`'s `let Ok(split) … else`).
- [keeping-the-derived-lists](keeping-the-derived-lists.md) — the plan's lists are `rebuilt`; a `sync` of an item left for a decision puts a header over its old head, which `read_head` reads under only where it holds `children` and `blocks` alone.
- [checking-the-tracker](checking-the-tracker.md) — `old-header` and `stray-link` are what a migration leaves for a person.
- [keeping-a-snapshot](keeping-a-snapshot.md) — `--out` writes through `replace_file`.
- [the-command-line-contract](the-command-line-contract.md) — the dry run's text and `--json` (version 2) are output; a new kind of planned item changes the shape.

## Known holes / open
- An item left for a decision is lost to `migrate` where the header `sync N` writes over its old head
  also holds a `related` mirror: a person writes `related` too, so `read_head` leaves that item alone
  and it is neither listed nor moved, edited or not. `check` still reports it as `old-header` where
  `old_head` knows the line (run, 2026-12-23).
- An item's own number outside parentheses (#7 with `Blocked by: #4, #7`) becomes a reference to
  itself: `check` reports `header` and `blocker-cycle`, and the plan links the item to itself (run,
  2026-12-23).
- `check --snapshot` on the `--out` file does not report every item left for a decision: a word after
  the first number reads as prose to `old_head`, so `From: #1 and #2` passes (run, 2026-12-23). The dry
  run lists it.
- A link between related items with no related line in either head is not explained; `check` reports it as `stray-link` and the consumer decides each one.
- A head line in the middle of a body is not read, and `check` does not report it either.
