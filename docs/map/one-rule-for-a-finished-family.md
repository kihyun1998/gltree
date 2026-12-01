# One rule for a finished family

## The fact
A family is finished when its root is closed and its `closed` equals its `total`: every item drawn
under it is closed. `gltree tree` with no number leaves such a family out, and `serve`'s page lists
it under Finished and every other root under To do (#51); both must use this one rule.

## Why it is cross-cutting
The rule lives twice and the two do not call each other: `tree::with_open_work` in Rust, and
`isFinished` in `src/serve/page/script/common.js`, which filters the kept full read in the browser without asking the
server again (issue #27: the page applies the rule itself). Nothing tests that they agree; a change
to one leaves the page and `tree` disagreeing about which families are done, with no test failing.

## Territories it holds in
- [drawing-a-tree](drawing-a-tree.md) — `with_open_work`, called by `Command::Tree` without a number.
- [serving-the-viewer](serving-the-viewer.md) — `isFinished` in the page, read by `matchesState` for the state buttons and their counts (a state button counts every root of every kind), by `landOn` to switch a go-to's state, by `subFamilies` to list a sub-family in its root's state (a finished one under a root with work left in no view), and by `branchRows` to fold a parent's done children.

## What a violation looks like
A family `gltree tree` prints shows up as finished on the page, or the page's default view lists a
family `gltree tree` leaves out.

## Discovery history
- #25 (commit a5d21d9): the rule written for `tree`.
- #27 (2026-11-19): the page copies it.

## Where it will recur
Any other reader of `tree --all --json` that picks the families with open work — a script, another
page — carries a third copy. Reading `closed`, `total` and `state` of the root is the whole rule.
