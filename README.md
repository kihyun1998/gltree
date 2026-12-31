# gltree

Issue trees for GitLab trackers where every item is an Issue and each records its references —
its parent above all — in a TOML header at the top of its body, the convention gltree owns
([ADR-0004](docs/adr/0004-references-live-in-a-toml-header.md),
[ADR-0001](docs/adr/0001-the-child-records-its-parent-and-links-are-the-way-down.md),
[ADR-0002](docs/adr/0002-gltree-owns-the-tree-convention.md)). Vocabulary: [GLOSSARY.md](GLOSSARY.md).

## The header

```
+++
parent = 12
from = 8
related = [30]
blocked_by = [40]

[notes]
from = "found while reproducing over SSH"
+++

The body …
```

The block opens the description, between `+++` lines; GitLab shows it as a box above the body. An
item with no references has none. Numbers are integers without `#`; lists are ascending arrays with
no number twice. `parent` says the item is part of #12; `from` says it was found while working #8
and is not part of it ([ADR-0003](docs/adr/0003-where-an-item-was-found-is-not-what-it-is-part-of.md));
`[notes]` holds one reason per reference key; `[extra]` holds the keys the repo config declares.
gltree also writes `children` and `blocks` on the other end of a `parent` or `blocked_by`, and
mirrors `related`. Any other key is refused.

## Install

macOS / Linux (Homebrew):

```sh
brew tap kihyun1998/tap
brew trust kihyun1998/tap      # once; recent Homebrew refuses an untrusted third-party tap
brew install gltree
```

Windows (Scoop):

```sh
scoop bucket add kihyun1998 https://github.com/kihyun1998/scoop-bucket
scoop install gltree
```

Or an archive from the [releases](https://github.com/kihyun1998/gltree/releases) (Linux musl,
macOS, Windows; x64 and arm64), or from source: `cargo install --git https://github.com/kihyun1998/gltree --locked`.

## Update

```sh
gltree update            # install the latest release when it is newer
gltree update --check    # print the installed and the latest version
gltree update --force    # replace a binary Scoop, Homebrew or cargo installed
```

`gltree update` asks GitHub for gltree's latest release and, when it is newer than the running
binary, downloads this platform's archive, checks it against the release's `SHA256SUMS`, unpacks it
with the system's `tar` and puts the new binary in place of the running one. A failed download, a
checksum that does not match or a replacement that fails leaves the running binary as it was, and a
release that is not newer is never installed. It needs no clone, login or repo config, and asks
GitHub without a token, so GitHub's limit of 60 requests an hour per address applies; an error says
when the limit resets. On Linux the static musl archive replaces the binary whichever C library it
was built against. On Windows the old binary is renamed `gltree.exe.old` beside the new one and
removed by the next `gltree update`.

A binary installed by Scoop (under `apps/gltree/`), Homebrew (under `Cellar/gltree/`) or cargo (in a
`bin` folder beside cargo's `.crates.toml`) is left to its manager: `gltree update` names the latest
release and the manager's command (`scoop update gltree`, `brew upgrade gltree`, or
`cargo install --git https://github.com/kihyun1998/gltree --locked --force`) and changes nothing.
`--force` replaces it in place anyway, for when the bucket or tap has not picked the release up
yet; the manager then lists the old version until its own next update.

## Use

Inside a clone of the tracker's project:

```sh
gltree tree 12                                  # the tree under #12, read from the server
```

gltree finds the project in `git remote get-url origin` and logs in with your glab login for that
host (its token and `ca_cert`). `GLTREE_CA_CERT` overrides the certificate. It reads only the tree
asked for: one request per depth, along the links between parents and children.

`glab auth login` keeps the token in the operating system's keyring where it can. gltree then asks
glab for it each time it logs in, which needs glab 1.85.0 or later on `PATH`; glab renews an OAuth
login that has run out. gltree asks for one token at a time, stops a glab that has not answered in 30
seconds, and says why when it gets no token.

The port an https or http `origin` names is part of the host: a clone of
`https://gitlab.example.com:8443/team/app.git` is read at port 8443, with the login glab's config
lists under `gitlab.example.com:8443`. A port written out as `:443` counts too. An ssh `origin`'s port
is SSH's own and is not used.

An entry listed without the port is not used for that clone, even when its `api_host` names the port.
List the host with the port and move the entry's `ca_cert` and `api_protocol` there, or run
`glab auth login --hostname gitlab.example.com:8443`. gltree speaks https to the server unless the
entry says `api_protocol: http`, an http `origin` included.

`GITLAB_TOKEN` overrides the token, for these hosts only:

- the default host: `GITLAB_HOST`, else `GITLAB_URI`, else `GL_HOST`, else `host` in glab's config,
  else `gitlab.com`;
- a host glab's config lists under `hosts`.

With the variable set, gltree stops at any other host before it sends anything (exit 2, or that repo's
tab alone where `serve` shows registered repos), so a server you do not know, named by a clone's
`origin`, never receives the token. To use the variable with a self-hosted GitLab, set
`GITLAB_HOST=<host>` beside it (`GITLAB_HOST: $CI_SERVER_FQDN` in a GitLab CI job), or run
`glab auth login --hostname <host>` once. Letter case does not matter; the port does, so for the clone
above it is `GITLAB_HOST=gitlab.example.com:8443`.

From a saved snapshot instead:

```sh
gltree tree 12 --snapshot tracker.json          # the tree under #12
gltree tree --snapshot tracker.json             # every root's tree that holds an open item
gltree tree --all --snapshot tracker.json       # every root's tree
gltree tree 12 --snapshot tracker.json --json   # the same tree as JSON
```

```
#12 [open] A settings drawer asks every value again  3/6
  #13 [closed] Rows are drawn from one list  0/1
    #19 [open] Trailing space on the line
```

Each node shows its state, `closed/total` of its descendants when it has any, and
`blocked by #B` while a blocker is open. `--json` prints `{"version": 5, "roots": [node]}`, where a
node is `{number, title, state, closed_at, url, labels, extra, closed, total, blocked_by_open, related, from, blocks,
children}`. `closed_at` is when the item was closed, as the server's UTC timestamp: `null` for an open
item, and for a closed one whose time the source did not record (a snapshot taken before gltree kept
it), so read `state` to tell the two apart. `url` is `null` when the source did not record it (an older snapshot), and `extra` holds the
header's `[extra]` values, as `roots --json` gives them. `related`, `from` (a number or `null`) and
`blocks` are the header's own values, as written; a header out of form gives `[]`, `null` and `[]`.

Every root's tree (`gltree tree` with no number) reads every item and leaves out a family whose
every item is closed: the root and everything drawn under it, a lone closed root included. A family
with any open item is drawn whole, closed items included, and `closed/total` still counts every
descendant. `--all` draws every family; it takes no number, since `gltree tree N` always draws
N's tree. `--json` leaves out the same roots; the shape is the same.

## Check

```sh
gltree check                       # every way the tracker breaks the convention; exit 1 when any
gltree check --json
```

```
unlinked                   #19  no relates_to link to #13, so tree <root> misses it
1 anomalies
```

Kinds: `header` (a block out of form, with the reason), `old-header` (a body still opening with a
first-line head such as `Blocked by: #4`, by the same rule `migrate` reads one), `task`,
`missing-parent`, `missing-reference`, `unlinked`, `stray-link` (a link no reference on either end explains), `derived` (a list gltree
keeps that the truth does not give; `gltree sync` rewrites it), `blocker-cycle`, `cycle`,
`no-version` (a root with no label under the version axis's prefix, where `.gltree.toml` sets one:
every open root, and a closed one that closed at or after the first root with such a label did, unless
it carries one of the axis's `dropped` labels or its `closed_at` is not recorded),
`closed-parent-open-child`, `open-parent-all-closed`. Every number but the item's own under `parent`,
`from`, `related` and `blocked_by` needs its `relates_to` link, and every link needs a reference.
`--json` prints `{"version": 1, "findings": [{kind, item, detail}]}`.

## Snapshot and show

```sh
gltree snapshot tracker.json             # save every item for --snapshot
gltree show 12 --snapshot tracker.json   # one item, from the file
gltree show 12                           # one item, from the server
gltree show 12 --json
```

```
#12 [open] A settings drawer asks every value again
labels: SPEC

  The body of the item.

2 comments

mina  2026-01-02T03:04:05Z
  The first comment.

jo  2026-01-03T03:04:05Z  [internal]
  A comment only project members can see.
```

What people wrote is indented under gltree's own lines, with control characters taken out, so a
comment cannot pass for the head of another. `--json` gives the text as written.

A snapshot is a read-only copy of the tracker as of the moment it was taken, so it can be read while
the server is unreachable. It is a JSON list of items: `iid`, `title`, `state`, `desc`, and
optionally `labels`, `links`, `closed_at`, `url` and `comments`. Each comment has `author`,
`created_at`, `body` and `internal`, oldest first. System notes such as label changes are not saved.
Attachments stay links to the server.

**A snapshot can hold internal comments**, as far as the token that took it can read them. Treat the
file like the tracker it was copied from. On Unix a new snapshot is readable by its owner alone, and
a replaced one keeps its mode. On Windows the file takes the access of its folder, every time it is
replaced, so access narrowed on the file itself is lost: keep it in a folder with the access you want.
Save it outside the clone or list it in `.gitignore`, so it is not committed by accident.

`snapshot` and `show` from the server need GitLab 17.11 or later. Below that they stop with the
server's error and the previous snapshot stays; `show --snapshot` needs no server at all.

`gltree snapshot` reads the whole tracker and its comments every time, which takes longer than
`check` or `roots`. Those commands read no comments. The file is replaced only once the new one is
complete: a failed read or write leaves the previous snapshot as it was. `migrate --out` writes the
same way.

`--json` prints `{"version": 1, number, title, state, labels, body, comments}`. `comments` is `null`
when comments were not recorded (a snapshot taken before they were saved, or written by
`migrate --out` from the server, which reads none), and `[]` for an item with none; the text output
tells the two apart as well. `body` is the whole description, its header included. A number the source does not hold exits 2 and names it.

## Roots

```sh
gltree roots --closed --without-label "reg::*" --json      # finished features with no registration label
gltree roots --closed-since 2026-10-19 --closed-until 2026-10-25 --label SPEC
```

Lists items with no `parent`, filtered with AND: `--open` / `--closed`, `--label` (all of
them), `--without-label` (none of them; a trailing `*` matches a prefix), and an inclusive UTC
closing-date range that implies `--closed`. Text: `#N [state] closed:<date|-> labels:<a,b> title`.
`--json` prints `{"version": 2, "roots": [{number, title, state, labels, closed_at, first_line, url, from, extra, blocked_by_open}]}`,
where `first_line` is the body's first line after the header and `blocked_by_open` the blockers
still open.

## New

```sh
gltree new --parent 12 --title "The drawer keeps its width" --body-file body.md --label bug,UI:Dialog
gltree new --from 13 --title "Trailing space on the line" --body-file body.md   # found while working #13
gltree new --parent 12 --related 30 --blocked-by 40 --title "…" --body-file body.md
```

Creates an issue whose body is the header (`parent = 12`), a blank line, then `body.md` (UTF-8),
links it to every item its header names, and syncs the lists on the other ends — `children` on
#12, `blocks` on #40, `related` on #30 — in one step. Without `--parent` it creates a root.
`--from 13` adds `from = 13`; `--related` and `--blocked-by` repeat. Only the labels passed are
applied. It refuses, before writing anything, in a repo without `.gltree.toml`, when a named item
does not exist, when `--from` names the parent, when `body.md` already opens with `+++`, or when
#12 is closed and the state policy would then report it closed over an open item — reopen #12, or
use `--from 12`. If the issue is created but a later step fails, it names the issue and the steps
left, in order, and exits 2. `--json` prints
`{"version": 2, "created": {number, url}, "link": {parent, child} | null, "from": N | null, "related": [N], "blocked_by": [N]}`.

## Edit

```sh
gltree edit 19 --add-related 30 --add-blocked-by 40
gltree edit 19 --remove-related 30 --remove-blocked-by 40
gltree edit 19 --set-extra "marker=K-1 (registered)"   # a declared [extra] key
```

Changes #19's `related` and `blocked_by`, with the links and the other ends: an added related item
lists #19 back and an added blocker lists it under `blocks`; a removed related item is dropped on
both ends, and a removed blocker's `blocks` is synced. A link goes only when no reference on either
end still explains it, and a note goes with the key it explained. It refuses, before writing, a
header out of form, #19 itself, a missing item to add, and a blocker that #19 already blocks at any
depth, and an `[extra]` key the repo config does not declare; an edit that changes nothing writes nothing. `--json` prints
`{"version": 1, "item", "related", "blocked_by", "changed"}`.

## Move

```sh
gltree move 19 --to 12      # #19's parent becomes #12; its old parent is unlinked, #12 linked
gltree move 19 --to-root    # the parent and the old link go; an empty header goes with them
```

Only `parent` changes (and a note on it, when it goes); the rest of the header and the body stay
byte for byte, and `children` is synced on both parents. The old link stays when another reference
still explains it. It refuses a header
out of form, a target that is #19's `from`, #19 or below it, or a closed target the state policy
would then report, and says so and writes nothing when #19 already has that parent. Like `new`, it
writes only in a repo with `.gltree.toml`. `--json` prints `{"version": 1, "item", "from", "to", "changed"}`,
where `from` and `to` are the parent before and after.

## Migrate

```sh
gltree migrate --snapshot tracker.json --out migrated.json   # plan offline, save the result
gltree check --snapshot migrated.json                        # what check would say afterwards
gltree migrate --from-word Origin --apply                    # write it to the server
```

Turns a tracker written in the first-line format into headers. The old head is the key lines at
the top of a body, blank lines between them allowed: `Parent: #N`, `From: #N` (and each
`--from-word`), `Related: #N, #M` (and each `--related-word`), `Blocked by` / `Depends on`, and a
line whose key is a declared extra key (`Marker:` for `extra_keys = ["marker"]`). Every `#N` in a
reference line's value is a reference, except one inside a reason's parentheses:
`Blocked by: #4 (split from #7), #5` gives `blocked_by = [4, 5]`. The key's note is the reason
alone, without the numbers, the marks between them and before it (a mark joined to a word, as in
`/api`, stays), or the parentheses around it: `split from #7` here. Where several numbers have a reason, each follows its number:
`Blocked by: #4 (a), #5 (b)` gives `"#4: a; #5: b"`. A value with no reason gets no note. The head
ends at the first line that is none of these — a key line whose value does not open with an issue
number, such as `Blocked by: none`, stays in the body — and the body from there is kept byte for
byte. Then every derived list is filled over the whole tracker,
and every reference that lacks its link gets one. In an item that already opens with a header only
the derived lists change, so a second run plans nothing; where that header holds derived lists alone,
an old head right under it is still read. `related` counts as a derived list where every item in it
lists this one back, or will once the plan is written. Dry run unless `--apply`; prints each
item's old head (`-`) and new block (`+`), the links, and counts by kind. `--apply` needs `.gltree.toml` and the server.

An item is listed as needing a decision, with the lines in question (`?`), where its old head gives
`Parent` or `From` two numbers (`From: #8·#9`), gives `Parent` a reason (`Parent: #4 (a reason)`),
or names the item itself. `--apply` does not change its description; edit the old head and run
`migrate` again. `--json` prints
`{"version": 2, "applied", "counts", "changes": [{item, kinds, old_head, after}], "links": [[N, M]], "undecided": [{item, lines}]}`.

## Sync

```sh
gltree sync 12 --dry-run    # what #12's children, blocks and related should be, written nowhere
gltree sync 12              # rewrite them
gltree sync                 # every item, from one read of the whole tracker
```

Rewrites the lists gltree keeps from the truth on the other end: `children` from the items whose
`parent` is #12, `blocks` from those whose `blocked_by` names it, and `related` as the union of
both ends. Nothing else in the header or the body changes, and an item already right is not
written, so a second run writes nothing. `sync 12` reads #12 with the items linked to it — every
reference has a link — so a reference without its link is not seen until `check`'s `unlinked` is
fixed. It refuses a header out of form. Writing needs `.gltree.toml`; `--dry-run` does not.
Text: `#N key [before] -> [after]` per change, then `N items would change` (with `--dry-run`) or
`N items changed`; `--json` prints
`{"version": 1, "written", "changes": [{item, key, before, after}]}`.

## Serve

```sh
gltree serve                             # http://127.0.0.1:7420/, read from the server
gltree serve --snapshot tracker.json     # from a file; refresh reads the file again
gltree serve --port 0                    # a free port
gltree serve add ../web --name site      # show another clone's tracker too
gltree serve list                        # the repos serve shows
gltree serve remove site                 # take one off the list
```

Starts a local web server on `127.0.0.1` only, prints its address before it reads the tracker
and serves a page until Ctrl+C. The whole tracker is read in the background; until that first read is done the page says it
is reading, and the terminal says on stderr when it starts and when it ends, with the number of
families and the time it took, or why it failed. A first read that fails leaves the server running:
the page shows why, and the refresh button reads again. What can be checked without reading
the tracker is checked before the address is printed, and a failure there stops with exit status 2: the repo
list, the repo config, the port, and for the server git's `origin`, the glab login and the CA certificate, or for
`--snapshot` that the file opens and is not a directory. On the left are the roots, each with its title, a
progress bar, how many items are left and its badges, and the date a closed one was closed. Two rows of
buttons above them choose which: **To do** (a family with an open item) or **Finished** (a family whose
every item is closed, the rule `gltree tree` uses to leave one out), and **Single** (a root with no
children), **Family** (a root with children) or **All**. Each button shows how many roots it holds; the
kind buttons count within the state chosen. The page opens on To do · All, and keeps the choice through
a refresh and a tab switch; a reload starts from To do · All again. The order is fixed and named under
the buttons: To do · Single and To do · All newest (highest number) first; To do · Family by the share of
its items done, highest first, then newest; Finished by when the root was closed, most recent first, a
root whose closing time is not recorded last. With a priority axis in the repo config (below), To do lists
the most urgent roots first, inside each version group too, and the orders above decide between roots of
equal priority; Finished stays as it is. The arrow keys move between the
buttons of a row and choose. Right below each family come its sub-families,
the items under it that have children of their own, in tree order and indented by depth, each as
`↳` and its title, `#X · N children`, a progress bar and how many are left; a finished one shows
only under a finished root, so one under a root with work left is not listed and is reached through
that root's tree on the right, by its `▸ N` button. The counts in the hero above span every family,
finished ones included; a kind button counts within the state chosen.

With a version axis in the repo config (below), the page groups the roots by their target version. The
hero keeps the families, open items and `missing` counts, and after them shows the two lowest versions
not yet released, each as its finished roots over all its roots with a bar, and "all versions", a menu
that lists every version not yet released, "No version" and "Dropped", each with its progress or how
many roots it holds. Choosing a version's number, or an entry of the menu, narrows the list to those
roots, within the state and kind chosen; a version chosen from the menu joins the hero as a third
number while it is chosen. Choosing the number again, or "show all", lists every group again. A root
in two versions is listed under both, and its badge shows the version of the header it is under. The
list puts the roots under a header per version, in version order, each with its progress; then "No
version"; then "Released", which holds a header per released version, newest first, saying how many of
its roots are still open; then "Dropped", the dropped roots (*Repo config*, below), drawn only when
there is one. "No version", "Released" and "Dropped" start folded, every header folds on its own, and
"Fold all" / "Unfold all" beside the buttons folds or unfolds every one. A root that carries two
versions is listed under both and says where else it is. Under To do, a version whose roots are all
finished shows as one line. The narrowing and the folds stay through a refresh and start again on a
tab switch. Going to a root, from a relations row or a search result, unfolds its group, and leaves a
narrowing that does not hold it. On the right is the selected family's tree, read fresh when it is selected,
children in ascending order, every row ending in a `›`: a click opens the item in the detail pane
(below), and a click with Ctrl, Cmd or Shift, or with the middle button, opens its page on the server
in a new tab. Each item shows at most three labels and a `+k` chip naming the rest, and `blocks #N`
beside `blocked by #N` when it blocks other items. A mark tells an item to do (a ring), blocked by
an open item (a ring with a bar) and done (a check) apart, in the list, the detail and the tree.
Under each item, children whose whole subtree is closed fold into one `✓ N done — show` row that
unfolds them; the "Show done items" switch unfolds them all.

Choosing a sub-family in the list, or the `▸ N` button that ends every tree row with children,
zooms the detail into that item: its progress ring, relations and tree, under a path `#R title › …
› #X` whose buttons zoom out. `#R` on the path or the family's own row returns to the whole family,
and so do choosing another family, a search result or another tab; a refresh keeps the zoom while the
item is still in that family.

Under the detail's head, a relations
box gathers the open blockers (Blocked by), `blocks`, `from` (From) and `related` of the item shown
and every item under it, in that order: each row shows the target's mark, number and title, `#S →` when the relation
is item S's rather than the shown item's, and `in #R` when the target is in family R; each group shows five
rows and folds the rest behind `N more`, and a family with none has no box. Choosing a row goes to
the target: it selects the target's family, switching the list to that family's state, and to All
when the kind chosen does not hold it, unfolds the fold that hides it, and marks it briefly. A search
result goes the same way.

The search box in the top bar ("Search # or title") finds any item of the repo shown, children
included, in the last full read. A number, with or without `#`, lists that item first and then up to
nine more whose number starts with it, lowest first; words list the items whose titles hold every
word, in any case, open before closed and then highest number first, at most 30. Each result shows
the item's mark, number and title, the words marked, and its family and the path under it (`in #12 ›
#34`). Enter or a click goes to the item as a relations row does; the arrow keys move through the
list and Escape closes it. Until the first full read is done the box says it is waiting.

"View issue" in the detail's head, or a click on a tree row, opens the item in the detail pane: its
state, number, its path in the family (`#R › #M ›`), title, its own relations in the same four
groups with their counts (choosing one opens that item's view when it is in the same family and goes
to it in its family's tree otherwise), labels, body and comments with their author, time and an `internal`
mark, read from the server each time it opens and rendered as GitLab renders them, the TOML header
left out. Links open the server in a new tab; images show as links, since they need a sign-in, and
nothing in a body runs. From a snapshot, which keeps no rendering, the body and comments show as
plain text. "← Back to the tree" returns to the family as it was left. Choosing another family, a
search result or another tab closes the view; a refresh leaves it open.

The refresh button reads the whole tracker again, which takes as long as `gltree tree` does without a number. The page fetches nothing from the internet, follows the system's light or dark
mode unless a theme is chosen, and turns its motion off when the system asks for less. It writes nothing to the tracker, and
the token stays in the server process.

The Settings button at the end of the top bar opens a page of its own, and each change there applies at once:

- **Automatic refresh** reads the repo shown again every hour, counted from its last read, while the page is
  visible in the browser. It can be turned off, or set to 15 or 30 minutes, 1, 3 or 12 hours. It keeps the family
  selected, the scroll, the folds and an open issue as they are. A repo opened after its time has passed
  is read then. Another window on the same repo shows the new read without reading again.
- **Repos** adds a clone by its full path, with the refusals of `gltree serve add` below, and takes one off the
  list after asking again. When the first one is added, the clone `serve` runs in can be registered with it.
- **Theme** is the system's, light or dark.

The settings are kept in `~/.gltree/settings.toml` (`auto_refresh`, `refresh_minutes`, `theme`), so they hold
after a restart and on another port.

`gltree serve` shows one tracker, the clone it runs in, until repos are registered. `gltree serve add
PATH` registers the clone at PATH in `~/.gltree/repos.toml` (`~` being your home folder,
`%USERPROFILE%` on Windows), under the last part of its GitLab project's path unless `--name` gives
another; a name is 1 to 64 letters, digits, `.`, `_` or `-`. It refuses a path that is not a git
clone, a clone whose `origin` gives no host and project path, and a name already taken, and does not
need a `.gltree.toml`. It does not ask the host whether it is GitLab: a repo whose host is not shows
why in its tab when `serve` reads it. `gltree serve list` prints `NAME  PATH` per repo in the order they were registered,
and `gltree serve remove NAME` takes one off. A running `gltree serve` shows either change within seconds. With at least one repo registered, `gltree serve` shows
every one of them wherever it runs, and reads each clone's `origin`, `.gltree.toml` and glab login
as it would inside it: a row of tabs above the page names each repo with its open items (`app 78
left`), a dot marking one still being read or one whose read failed (its tooltip says why), and the
chosen tab shows that repo's page as above and stays in the address after `#`, so a reload keeps it.
Every registered repo is read at start, all at once; the refresh button reads the repo shown, its
`.gltree.toml` included, so a config changed while `serve` runs shows on the next refresh. A
registered clone that is gone, or whose `origin`, login or `.gltree.toml` fails, fails its own tab
and leaves the others running; a refresh that fails keeps the repo's last read on the page.
When the last repo is taken off while `serve` runs, it shows the clone it was started in, or, outside one, a page
that says no repo is registered. `--snapshot` shows that file alone and leaves the list out. No other command reads the list: each
keeps taking its tracker from the clone it runs in.

The page reads a small JSON API:

- `GET /api/repos`: `{"version": 9, "showing", "clone", "read_at", "error", "repos": [{"name", "path", "state",
  "error", "read_at", "families", "open"}]}`, the registered repos in the order they were registered;
  `families` and `open` count
  the families and open items of the last full read that succeeded, `null` until one has. `showing` is
  `registered`, or, with `repos` empty, `clone` (the clone `serve` runs in), `snapshot`, or `nothing` (none
  registered and no clone). `clone` is the clone `serve` was started in, `{"name", "path"}`, `null` outside one and
  with `--snapshot`. `read_at` is the time of the last read of the clone or snapshot shown, `null`
  with repos registered. `error` says why the list file cannot be read; `repos` is then as last read.
- `POST /api/repos` with `{"path", "name", "clone_too"}`: registers the clone at the absolute `path`; `name`
  and `clone_too` (`true` registers the clone `serve` was started in as well) can be left out. `DELETE
  /api/repos?repo=NAME` takes one off. Both answer what `GET` does, and 409 with the reason for a refusal.
- `GET /api/settings`: `{"version": 9, "auto_refresh", "refresh_minutes", "refresh_choices", "theme",
  "error"}`; `error` says why the settings file cannot be read, with the defaults in the other fields. `POST
  /api/settings` with any of `auto_refresh`, `refresh_minutes` (one of `refresh_choices`) and `theme` (`system`,
  `light` or `dark`) changes those and answers the same shape, or 409 with the reason.
- `GET /api/families`: `{"version": 9, "repo", "state", "error", "read_at", "badges", "versions",
  "priorities", "tree"}`. `repo`
  is the repo's name, `null` with no repo registered. `state` is
  `reading` while a full read runs, `ready` when the last one succeeded and `failed` when it failed,
  with `error` saying why (`null` otherwise). `tree` is the last full read that succeeded, as
  `gltree tree --all --json` (version 5) gives it, and `read_at` its UTC time; both are `null` until
  one has. `badges` is the repo config's list. `versions` is `null` when no badge is the version
  axis, and otherwise the roots of that read grouped by target version, each group
  `{"value", "roots", "done", "open", "released", "dropped"}`: the versions not released in version
  order, then the roots that carry none (`value` `null`, always there), then the released ones, newest
  first, then the dropped roots (*Repo config*, below; `value` `null`, `dropped` `true`, there only when
  a root is in it).
  `roots` are the roots' numbers, a root with two versions in both groups; `done` counts the
  finished ones, by the rule `gltree tree` leaves a family out by, and `open` the rest. `priorities` is
  `null` when no badge is the priority axis, and until a read has succeeded, and otherwise those roots
  grouped by priority, each group `{"value", "roots"}`: the values in the badge's `order`, as it lists them,
  then the values it does not list, by text, then the roots that carry none (`value` `null`, always
  there). Every root is in one group, finished ones included, and a value no root carries has none.
- `POST /api/refresh`: reads the whole tracker again and answers the same shape. While a read runs it
  answers that shape at once, `state` `reading`, and starts nothing.
- `GET /api/tree/N`: N's tree as `gltree tree N --json` gives it, read fresh; 404 for a number the
  tracker does not hold.
- `GET /api/item/N`: item N read fresh, `{"version": 9, "number", "title", "state", "labels", "url",
  "body", "body_html", "comments": [{"author", "created_at", "internal", "body", "body_html"}]}`.
  `body` and each comment's `body` are the Markdown; `body_html` is the HTML GitLab renders for it,
  `null` from a snapshot. `comments` is `null` when a snapshot did not record them. 404 for a number
  the tracker does not hold. The page cleans the HTML before it shows it; another caller must too.

With repos registered, `/api/families`, `/api/refresh`, `/api/tree/N` and `/api/item/N` name one with
`?repo=NAME`, compared as sent: without it they answer 400, and 404 for a name not registered. With
none registered they take no `repo` and answer 404 to one; with `showing` `nothing` they answer 404 either way.

An error answers `{"version": 9, "error"}`: 404 for an unknown path or number, 405 (with
`Allow`) for a known path asked with another method, 400 and 413 for a request it cannot read or a
body it does not take, 409 for a change it refuses, 502 when the tracker could not be read. The server answers only requests
addressed to `127.0.0.1` or `localhost` at its port (403 otherwise), and the API only its own page:
a refresh or a change from another site's page, or any API call a browser marks as coming from another site, is
refused before anything is read.

## Repo config

A consuming repo commits `.gltree.toml` at its root; every key is optional:

```toml
root_label = "SPEC"
relation_scheme = "front-matter"  # known: front-matter
state_policy = "roots-only"       # or "every-parent": every parent stays open while a child is open
extra_keys = ["marker"]           # keys the header's [extra] may hold, kept as written
old_head_keys = ["Origin"]        # the repo's own first-line words, so check reports one left in a body

[[badges]]                        # a label prefix gltree serve shows as a badge; repeat for more
prefix = "reg::"                  # a label starting with it is shown, the rest as its value
name = "Registration"
extra = "marker"                  # optional: an extra key whose value is shown beside it
missing = "undecided"             # optional: what a closed item without such a label shows

[[badges]]
prefix = "target::"
name = "Target"
version = true                    # optional: this badge's value is a root's target version
released = ["0.11", "0.12"]       # optional, on the version axis only: the versions released
dropped = ["wontfix"]             # optional, on the version axis only: labels of roots closed as not done

[[badges]]
prefix = "priority::"
name = "Priority"
order = ["high", "medium", "low"] # optional: this badge's values are priorities, the most urgent first
```

gltree knows no badge by name: the repo says which label prefixes to show, and the page shows the
label and, beside it, the `[extra]` value it names, as `tree --json` passes them through. Badges show
on the roots, in the list and in the detail, and on a child the detail is zoomed into, from that child's
own labels. A badge's `extra` must be one of `extra_keys`; otherwise every command stops at start, as on
any other config error. A gltree older than a key here refuses the config, so state the version that
reads it beside the file.

One badge may set `version = true`; it is the version axis, and the rest of its label is a root's
target version, by which `serve` groups the roots. Only roots are read: a child's version is its
root's. A value that is, after one optional leading `v`, whole numbers split by `.` is ordered as
a version (`0.9` before `0.13`, `v0.9.0` before `v0.10.0`, `3.0.9` before `3.0.26`, `1.0` before
`1.0.1`); any other value comes after the versions, by text. `released` lists the released versions
as the labels write them, so `"1.0"` does not mark a root labelled `v1.0`; a listed version no root
carries is not shown. gltree takes a release from this list only, never from issue states. `dropped`
lists whole labels: a closed root that carries one of them and no version is a dropped root, shown
under "Dropped" and not "No version", left out of this badge's `missing` text and count, and not
reported by `check` as `no-version`. "No version" also holds the roots closed before any root with
a version closed, which `check` does not report either. An open root stays under "No version", and a
root with a version stays under it and counts in its progress. A second badge with `version = true`, or `released` or `dropped` on a
badge that is not the axis, stops every command at start.

One badge may list its values in `order`, from the most to the least urgent; it is the priority axis, by
which `serve` orders the roots to do. Only roots are read: a child's priority label orders nothing.
Values are compared as written. A root whose value `order` does not list comes after the listed ones, by
text, so a mistyped label shows, and a root with no such label comes last. A root with two priorities
counts as the more urgent one, and its badge shows that one. Without `order` the badge is only shown.
gltree 0.15.0 and older refuse a config with `order`. `order` on a second badge or on the version axis, an
empty `order`, or a value in it twice stops every command at start.

Exit status: 0 on success, 1 when `check` finds anything, 2 on a usage, input, config or server error.
