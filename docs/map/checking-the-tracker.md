# Checking the tracker

## What it is
`gltree check`: every way a tracker breaks the convention, read from the whole tracker (server or
snapshot), one finding per break, in a fixed order; exit 1 when there is any.

## Governing decisions
- [ADR-0004](../adr/0004-references-live-in-a-toml-header.md) — what is in form, and every link
  explained by a reference.
- [ADR-0001](../adr/0001-the-child-records-its-parent-and-links-are-the-way-down.md) — a `parent`
  without its link is invisible to a tree walk, so it is reported.
- [ADR-0002](../adr/0002-gltree-owns-the-tree-convention.md) — gltree is the convention's one
  implementation; state rules are the repo's.

## Design model
- **Order.** Items by number; per item: `header`, `old-header`, `task`, `missing-parent`,
  `missing-reference`, `unlinked` (the parent's, then the others' in `refs_of` order: `from`, `related`,
  `blocked_by`), `stray-link`, `derived`, `blocker-cycle`, `cycle`, `no-version`, then the state policy's finding.
  Text `{kind:<26} #N  detail`, then `N anomalies`. Source: `check_with`, `render`.
- **`header`** is `header::parse`'s refusal, word for word, plus a reference key naming the item
  itself (`Header::naming`). The detail is the reason, so one finding names one fix. A header `check`
  refuses is not judged for `derived`.
- **References are read loosely** (`refs_of`, and `parent_of` through the scheme): a value in form
  counts even beside a key `check` refuses, so one stray key does not also detach a subtree or turn
  every link stray. A first line `Parent: #N` is no parent (test `an_old_first_line_makes_no_parent`).
- **`old-header`** reports a body still opening with a head line, by the one rule `migrate` reads one
  with ([migrating-a-tracker](migrating-a-tracker.md), `migrate::old_head`; maintainer, #68,
  2026-12-23): exactly the lines `migrate` moves or lists as needing a decision, a declared extra key's
  included. The words are the format's own and the repo config's `old_head_keys`. The body is judged
  under any header, one `migrate` reads no old head under included, so a person moves that line by
  hand. Test: `check_reports_exactly_the_old_head_lines_migrate_moves_or_lists` runs both commands over
  the same lines.
- **Links**: `unlinked` for every reference without its `relates_to` link, except the item's own
  number, whichever key names it: no link from an item to itself is ever expected, and `header`
  already reports that item (maintainer, #68, 2026-12-24). `stray-link` for a link no reference on
  either end explains, once per pair at the lower number. Both need the item's links to have been
  recorded: `links: None` reports nothing ([not recorded is not none](not-recorded-is-not-none.md)).
- **`derived`** is [keeping-the-derived-lists](keeping-the-derived-lists.md)' `changes`, one finding
  per list, naming the `gltree sync N` that fixes it. `related` is judged as the union of both ends,
  so only a missing mirror is reported.
- **`no-version`** (#65): where the repo config's version axis (the badge with `version = true`,
  [reading-the-repo-config](reading-the-repo-config.md)) is set, a root carrying no label that
  starts with its prefix. A child takes its root's version, so it is not judged. An open root is always
  judged. A closed one is judged from the *versioned since* moment on, unless it carries a label the
  axis lists as `dropped` (#69, maintainer, 2026-12-24):
  - *Versioned since* is the earliest `closed_at` among the closed roots with a version, worked out on
    every run and set by no config key; no such root closed, no closed root judged. Without the bound,
    `check` would report every root closed before the repo had target versions: 560 and 123 on two
    real trackers, against 1 and 0 with it (8 and 25 where `dropped` is not set; measured
    2026-12-24). Without `dropped`, a root closed as not done is reported, which is the sign to set it.
  - It moves back when a version label is put on a root closed long ago, and the roots closed since
    then may be reported at once (accepted, maintainer, 2026-12-28).
  - A closed root with no `closed_at` is not judged, and sets no moment
    ([not recorded is not none](not-recorded-is-not-none.md)).
  - `closed_at` is compared as text. One server writes every time in one zone (`value.iso8601` in
    GitLab's `app/graphql/types/time_type.rb`; the zone is `gitlab.time_zone`,
    `config/initializers/time_zone.rb`; read 2026-12-28), so text order is time order, but for the
    hour a daylight saving change repeats where that zone has one.
  - `serve`'s "No version" group keeps every closed root with no version, whenever it closed.

  Source: `check_with`'s `version_axis` and `versioned_since`; `versions::VersionAxis` holds the
  tests for a target version and for a dropped root, which `serve`'s groups use too.
- **Cycles**: `blocker-cycle` when following `blocked_by` comes back to the item; `cycle` when
  following parents up does, so an item under a loop is reported with the loop's members.
- **The full read** is paged GraphQL, 100 items a page, with type, labels and link ends; an item
  whose links overflow one page fails the read, since `unlinked` needs every link, and so does one
  whose labels overflow one page
  ([reading-the-server](reading-the-server.md), `parse_page`).
- **Tests**: `tests/golden/check.txt` against `tests/fixtures/tracker.json` (`tests/cli/check.rs`), run in a
  clone whose `.gltree.toml` declares `marker` (`clone_declaring_extra_marker`): fixture #5 holds
  `[extra] marker`, so from the repository root, which has no config, `check` adds a `header`
  finding for it (#26). The
  golden was first printed by the consumers' Python tool, since deleted; a deliberate output change
  is now reviewed and the golden rewritten from gltree's own output (maintainer, 2026-11-19). In the
  unit tests of `src/core/check.rs`, `complete` fills every readable header's derived lists, so a test
  of another rule that goes through it is not also a test of `derived`.

## Code
- `src/core/check.rs — Finding, check, check_with, render, to_json, JSON_VERSION`; `src/core/versions.rs — VersionAxis`
- `src/cli/commands.rs — Command::Check`; `src/cli/dispatch.rs — run_in_clone`
- `tests/cli/check.rs — check_matches_its_golden_and_exits_1, check_json_lists_each_finding`; `tests/golden/check.txt`; `tests/fixtures/tracker.json`

## Reference behaviour
- The consumers' Python tree tool: the kinds, order and text of the first-line era's findings were
  matched to it, live, before it was deleted ([ADR-0002](../adr/0002-gltree-owns-the-tree-convention.md);
  commit 6be32e0, 2026-10-22). It is no longer a reference: nothing is left to compare against.

## Cross-cutting invariants
- [A paged read is whole or fails](a-paged-read-is-whole-or-fails.md) — every link of every item, or the read fails.
- [Every reference has a link](every-reference-has-a-link.md) — `unlinked` and `stray-link` are its check.
- [Not recorded is not none](not-recorded-is-not-none.md) — `links: None` silences the link findings, and `closed_at: None` leaves a closed root out of `no-version`.

## Blast radius
- [the-command-line-contract](the-command-line-contract.md) — kind names, the text line and exit 1 are read by callers; `--json` is versioned.
- [migrating-a-tracker](migrating-a-tracker.md) — `old-header` is its line rule; a migration is judged by `check --snapshot` on its `--out` file; `old-header` is what it leaves for a person.
- [judging-an-items-state](judging-an-items-state.md) — the policy gets `check`'s `Family`; a change to how roots, children or descendants are built changes every state finding.

## Known holes / open
- A full read takes about 45 s for a few thousand items: pages are fetched one after another, each waiting for the previous cursor (commit 6be32e0, 2026-10-22).
- A tracker written to while it is read gives a torn picture: a child created a moment before its link reads as `unlinked` on one pass and clean on the next (commit 6be32e0, 2026-10-22).
- `old-header` knows only listed keys: an old word reports only once it is in `old_head_keys`; a head below a heading is not judged.
