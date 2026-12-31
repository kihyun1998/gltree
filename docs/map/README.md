# The territory map

<!-- grill-map build stamp: 8696d71 -->
<!-- grill-map synced at: b52eba1 (2026-11-06) -->

A linked note graph of what gltree does. It answers two questions before a change:

- **If I touch this, what else moves?** Open the territory that holds the code, then follow its
  `## Blast radius` and `## Cross-cutting invariants`.
- **What decision is this shape derived from?** Read the territory's `## Governing decisions`; a
  **None.** there is itself the answer — the shape rests on the reasons in `## Design model`.

## Territories
- [Reading the server](reading-the-server.md)
- [Holding references in the header](holding-references-in-the-header.md)
- [Keeping the derived lists](keeping-the-derived-lists.md)
- [Drawing a tree](drawing-a-tree.md)
- [Checking the tracker](checking-the-tracker.md)
- [Judging an item's state](judging-an-items-state.md)
- [Listing roots](listing-roots.md)
- [Writing the tree](writing-the-tree.md)
- [Migrating a tracker](migrating-a-tracker.md)
- [Keeping a snapshot](keeping-a-snapshot.md)
- [Showing an item](showing-an-item.md)
- [Serving the viewer](serving-the-viewer.md)
- [Reading the repo config](reading-the-repo-config.md)
- [The command-line contract](the-command-line-contract.md)
- [Shipping a release](shipping-a-release.md)
- [Updating gltree](updating-gltree.md)

## Invariants
- [Every reference has a link, and every link has a reference](every-reference-has-a-link.md)
- [A paged read is whole or fails](a-paged-read-is-whole-or-fails.md)
- [Not recorded is not none](not-recorded-is-not-none.md)
- [One rule for a finished family](one-rule-for-a-finished-family.md)
- [An error names what it read](an-error-names-what-it-read.md)
- [A test's folder goes with the test](a-tests-folder-goes-with-the-test.md)

## How to read it
- `## Blast radius` is a checklist: each edge names what goes wrong over there. An item with nothing to do is a correct outcome.
- Every claim carries its evidence (a symbol, a record, a commit) or its source and date — `(maintainer, 2026-11-19)`, `(commit 4cec8b2, 2026-11-06)`, `(reading, 2026-11-19)` for a judgement made from the code.
- Section headings are the same in every note; an empty one holds **None.**
- Symbols, never line numbers. A fact another file owns is linked, not copied.
- A note keeps measured values, outside constraints and the reasons behind design judgements; history stays in commits.

## What it cannot answer
Source files and issues are text inside notes, not nodes: the map does not list every caller of a
symbol, and an issue's state is GitHub's. The callers outside this repository are described in
[the command-line contract](the-command-line-contract.md) without their names.

## Scope
Everything under `src/`, `tests/`, `.github/` and the crate's manifests and licences. Out of scope:
`docs/agents/` (how agents work in this repo), `.claude/`, `target/`. A territory appears when
something in the repo commits to it — code, a decision record, or an open issue with a design; an
absent note means nothing does.

## The shape
The module tree shows the layers. A pure core (`src/core/`) — the item, the header and the relation
scheme, the derived lists, check, tree, roots, the target versions, the priorities, migrate, show and the writes — works on `Item` values
behind one port (`Tracker`, `src/tracker/`), with three adapters: the GitLab server with its login,
remote and macOS TLS (`src/adapters/gitlab/`: `query.rs` builds the queries, `answer.rs` reads the
answers, `read.rs` follows the pages, `mod.rs` makes the calls), a snapshot file
(`src/adapters/snapshot.rs`), and an in-memory fake for tests (`src/tracker/fake.rs`). The repo
config, the repo list and the serve page's settings are read beside them, in `src/adapters/`. `src/main.rs` hands the command
line to `src/cli/`: `commands.rs` defines each command with its help, `dispatch.rs` runs it, reading
the repo config once, `sources.rs` opens its tracker; `serve` reads the config of each repo it shows
(`src/cli/serve.rs`), and `update` reads GitHub's latest release and replaces the running binary
(`src/update.rs`). `src/serve/` serves a local page and a JSON API over the same core, for the clone
it runs in or for every repo registered in `~/.gltree/repos.toml` (`src/adapters/repos.rs`): `http.rs`
reads requests and writes answers, `app.rs` and `repo.rs` hold what it serves, `keeper.rs` is what it needs
of the home folder and the clones, `routes.rs` answers
each path, and `page/` is the page in markup, styles and a script by view. The CLI tests sit in
`tests/cli/`, one file per command area, with the stand-ins they share in `support.rs`. `tests/layers.rs`
holds the layers: nothing in `src/core/` or `src/tracker/` names an adapter. The largest gap:
callers outside the repository read its JSON and flags, and nothing in the repository checks those
fields against what they read.
