# gltree

The tree a GitLab tracker forms when every item is an Issue and each records its references in its own body.

## Language

### The tree

**Item**:
One GitLab Issue in a tracker that gltree reads.
_Avoid_: ticket, task, work item

**Header**:
The TOML block between `+++` lines that opens an item's description; the only record of the item's references (ADR-0004). An item with no references has none.
_Avoid_: front matter (the general term), metadata, Parent line

**Parent**:
The item a header's `parent` names: the item this one is part of.
_Avoid_: hierarchy parent

**Child**:
An item whose header names a given item as its `parent`. gltree draws no line between kinds of child.
_Avoid_: slice, follow-up, sub-issue, Task

**Root**:
An item with no `parent`.

**Origin**:
The item a header's `from` names: the item this one was found while working. An item is not part of its origin, and an origin's state does not depend on it (ADR-0003).
_Avoid_: source

**Find**:
An item with a `from`. With a `parent` it is part of that parent; without one it is a root.
_Avoid_: follow-up (consumers use it for both), spin-off

**Related item**:
An item a header lists under `related`: see also, with no bearing on state. gltree lists it on both ends.

**Blocker**:
An item a header lists under `blocked_by`: this one cannot start until it closes.

**Derived list**:
A header key gltree writes from the truth on the other end — `children` from `parent`, `blocks` from `blocked_by`, and the `related` mirror. A person never edits one.

**Descendant**:
A child, or a descendant of a child.

**Family**:
A root and every item `tree` draws under it. `gltree tree` with no number leaves out a family whose every item is closed. Not the `Family` a state policy receives in `check`, which is one item's place: whether it is a root, its children and its descendants.

**Single**:
A root with no children: a family of one item. `serve`'s kind buttons list singles apart from the families that have children.

**Sub-family**:
An item that is not a root and has children, with every item drawn under it. `serve` lists one under its root.
_Avoid_: subtree, mid-level item

**Link**:
A `relates_to` link between two items. It has no direction; every reference in a header has one, and every link is explained by a reference.
_Avoid_: relation

### Reading without the server

**Snapshot**:
A file holding a read-only copy of every item as of the moment it was taken: title, state, labels, body, links and comments. It can hold internal comments. Attachments stay links to the server.
_Avoid_: backup, export

**Comment**:
What a person wrote on an item, with its author and time. A system note, such as a label change, is not a comment.
_Avoid_: note

**Internal comment**:
A comment visible to project members only. A snapshot keeps it and marks it.
_Avoid_: confidential note

### Rules a repo chooses

**Relation scheme**:
Where a tracker records the parent and how a tree is walked down.

**State policy**:
The rule for when an item may be closed or open against its descendants.

**Extra key**:
A key the repo config declares for the header's `[extra]` table; gltree keeps it as written and gives it no meaning, passing its value to callers (`roots --json`, `tree --json`, a `serve` badge).

**Badge**:
A label prefix the repo config names for `serve` to show on roots, and on a child the detail is zoomed into: an item's label that starts with it is shown, the rest of the label as its value. gltree knows no badge by name.
_Avoid_: marker (a consumer's own word for theirs), tag

**Version axis**:
The one badge the repo config marks `version = true`; the rest of its label is a root's target version, by which `serve` groups and narrows the roots.

**Target version**:
The release a root is meant for, carried as a label under the version axis's prefix. A child's is its root's; gltree reads no child's label for it.
_Avoid_: milestone (GitLab's own feature, which gltree does not read)

**Released version**:
A target version the repo config lists under the version axis's `released`. gltree infers no release from issue states.

**Dropped root**:
A root closed as not done: closed, with no target version, and carrying a label the repo config lists under the version axis's `dropped`. `serve` groups these apart from the roots with no target version, and `check` does not report them for having none; gltree knows no such label by name.
_Avoid_: wontfix (one tracker's label), not done (reads as still to do)

**Versioned since**:
The moment the first root with a target version closed: the earliest closing time among those roots, worked out from the tracker on every `check`. A root that closed before it needs no target version; with no such root closed, no closed root does.
_Avoid_: start date (nobody sets it)

**Priority axis**:
The one badge the repo config gives an `order`; the rest of its label is a root's priority, by which `serve` orders the roots to do.

**Priority**:
How urgent a root is against the other roots, carried as a label under the priority axis's prefix. The axis's `order` lists the values from the most to the least urgent, and a root with two counts as the more urgent. A child's label is not read for it.
_Avoid_: severity, label priority (GitLab's own setting, which gltree does not read)

**Repo config**:
The file a consuming repo commits to say it uses gltree and which root label, relation scheme, state policy, extra keys and badges it takes.

**Repo list**:
The repos `gltree serve` shows, each a name and the path of a clone, kept in `~/.gltree/repos.toml` by `serve add`, `serve remove` and the serve page's settings. Only `serve` reads it; every other command takes its tracker from the clone it runs in.
_Avoid_: registry, workspace
