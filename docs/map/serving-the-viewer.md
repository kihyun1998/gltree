# Serving the viewer

## What it is
`gltree serve`: a local web server on 127.0.0.1 that serves one page embedded in the binary and a
small JSON API over the tracker — the families on the left, each followed by its sub-families, the
selected family's tree on the right, zoomed into one of its items on request,
a refresh button, the badges a repo names in its config, the roots grouped and narrowed by target
version where the config names a version axis, the roots to do ordered by priority where it names a priority axis, a search over every item, and an issue view
that reads one item's body and comments. It
shows the tracker of the clone it runs in, or, once repos are registered in `~/.gltree/repos.toml`,
every registered repo behind a row of tabs. A settings page keeps that list, sets how often the repo
shown is read again by itself, and chooses the theme.

## Governing decisions
**None.** The shape rests on issue #27, confirmed with the maintainer (2026-11-19), and on the
reasons below.

## Design model
- **The tracker is read only.** The server calls only the tracker port's reads: `all_items` through `tree::tree`,
  `level` through `tree::live_tree` (`Repo::read_all`, `Repo::tree_of`), and `item_rendered` for
  `/api/item/N` (`Repo::item_of`). Nothing on the page writes to a tracker (issue #27, out of scope); the
  settings page writes the two files under `~/.gltree` and nothing else (#63).
- **The repo list** (issue #45, maintainer, 2026-11-24). `~/.gltree/repos.toml` holds `[[repo]]`
  entries, each a `name` and the absolute `path` of a clone, in the order they were registered
  (`repos::RepoList`); the home folder is `std::env::home_dir`, which reads `USERPROFILE` first on
  Windows and `HOME` on Unix (std 1.96, `library/std/src/sys/paths/windows.rs`), as the glab config
  lookup already does. Only `serve` reads it; every other command keeps taking its tracker from the
  clone it runs in, so the skills and scripts that call gltree inside clones are unchanged. `serve add
  PATH [--name N]`, `serve list` and `serve remove N` keep it (`cli::serve::serve_command`): `add` stores
  the clone's top folder (`repos::clone_at`, through `config::toplevel`), named by the last part of
  its project path (`repos::default_name`), and refuses a path outside a git clone, an `origin` that
  gives no host and project path, and a name taken; it needs no `.gltree.toml`, since `serve` runs
  without one. It reads the remote only and asks no server, so a host that is not GitLab (a GitHub
  `origin`) registers and its tab fails at the first read, naming why (#45's lens review; seen by the
  conductor, 2026-11-24: no glab token for github.com). A
  name is 1 to 64 ASCII letters, digits, `.`, `_` or `-` (`repos::name_error`; worker's judgement,
  2026-11-24): the characters a GitLab project path's last part takes, which `encodeURIComponent`
  leaves as they are, so `?repo=` and the address after `#` carry a name unchanged and the server
  compares the query's value as sent, with no decoding. The file is read whole and refused as
  malformed when it breaks a rule `add` holds (a taken or bad name, a relative path) or names a key
  it does not take; it is written through `snapshot::replace_file`, so a failed write leaves the old
  list. Every change goes through `RepoList::change` (*Two writers*, below), and `repos::register` is the
  one place that refuses a clone, for `serve add` and the page alike; only the end of a name-taken
  refusal differs (`--name` on the command line, "give another name" on the page). Two clones wanted under one name, which only the page can ask for (the first repo and the clone `serve` was started in), are refused before the list is read. `serve add`, `serve list` and `serve remove` read no repo config, so they run anywhere.
- **What `serve` shows** (#45). With no `--snapshot` and at least one repo registered, every
  registered repo, wherever it runs (`cli::serve::serve_registered`); with none, the clone it runs in
  (`cli::serve::serve_alone`); with `--snapshot`, that file alone, the list not even read, so a
  broken list does not stop it. A list that cannot be read stops `serve` with exit 2 before the
  address. Each registered repo is a `serve::Repo`: its name, its path, its `Open` over `cli::sources::registered_tracker`,
  its `Configure` over `cli::sources::registered_config` (both through `Keeper`, below) and its kept read. Each clone's
  `origin` and glab login are read by its own reads (`server_in`, the same as `server` with the
  clone's folder); a failure there (a clone that is gone, an `origin` or login that fails) is that
  repo's failed read, so its tab fails with the reason and the others run. Every
  repo's first full read starts at once, each on its own thread (`App::read_first`),
  since one read of a real tracker takes about 30–45 s (maintainer, 2026-11-24); stderr says when they
  start and, per repo with its name first, when each ends. A refresh reads the repo it names only.
- **A registered repo's config is read with each full read** (#46). `Repo::read_all` opens the
  tracker, then reads the config through `Configure`, then reads the tree with it; a read that
  succeeds keeps that config in `Kept` beside the tree, and `/api/families`' `badges` and every
  later walk of `/api/tree/N` use it until the next full read succeeds. A config refused or unreadable
  fails that read like any other failure: the first read's tab fails naming the file
  (`<clone>/.gltree.toml: …`), a refresh keeps the last good tree and its config and answers 502
  with the same reason, and the other repos are untouched; the refresh after the fix takes the new
  config. Until a first read succeeds the repo has the default config, which shows no badges and no
  tree. A walk reads no config: it takes the kept one, so the walked tree and the list keep one config
  between refreshes (#46, worker's judgement, 2026-11-24, following the issue's plan). With no repo
  registered, `serve_alone` reads the clone's config once before the address and a broken one stops
  `serve` with exit 2, as before; that `Repo` has no `Configure` and keeps the config it was given.
  `RepoConfig::scheme` knows one scheme, so today only `badges` shows which config a read used.
- **Two reads.** The full read (`tree::tree` with no root, every family, finished ones included)
  starts once the address is printed, on a thread of its own (`App::start`), and again on
  `POST /api/refresh`; its answer is kept and `GET /api/families` serves the kept one. `GET /api/tree/N` reads N's tree fresh: against
  the server it walks from N (`walk`, as `tree N` does), from a snapshot it reads the file again. A
  full read of a tracker of a few thousand items took about 45 s (maintainer, measured, 2026-11-19),
  so the page shows the kept read at once and swaps in the walked tree when it arrives.
- **The tracker is opened per read** through `serve::Open`, a closure `serve_alone` builds over `source`,
  the same opener every other command uses (for a registered repo, over `registered_tracker`, which
  checks the clone is there before `server_in` and reads no config): a `SnapshotFile` for `--snapshot`, otherwise `server()`,
  with a failure to open kept as the tracker's own error — so a refresh after a new login picks it up,
  and `App` holds no tracker across threads. The token lives inside `GitLab` and no response carries
  anything but tree JSON and error messages (`App::handle`).
- **No async runtime and no new dependency** (issue #27: smallest footprint, matching the blocking
  HTTP client). `std::net::TcpListener` bound to `Ipv4Addr::LOCALHOST` (`bind`); each connection on
  its own thread (`serve`), so a 45 s refresh or a browser's idle pre-opened socket does not stall the
  others; a 10 s read timeout ends an idle one. The head is read to 16 KiB, a body to 64 KiB
  whole (`Request::body`); every answer closes the connection (`answer`, `parse_head`, `write`). HEAD answers as
  GET without the body, and a 405 names its `Allow` (RFC 9110). A failed accept waits 100 ms before the
  next, so a lasting error (no file handles left) does not spin a core. A judgement over a small server
  crate (reading, 2026-11-19): the seven routes need no more. `/api/tree/N` and `/api/item/N` share
  one branch of `App::handle` (`ReadOne`), so a number that does not parse, a method other than GET
  or HEAD, `?repo=` and the 404 / 502 split are the same for both.
- **The address comes first, the first read after it** (issue #35, confirmed with the maintainer,
  2026-11-23; it reverses #27's "the first full read happens at start, before the address is printed",
  maintainer, 2026-11-20). On a tracker of 2,803 items on a self-hosted CE the old order showed nothing
  in the terminal for about a minute (maintainer, measured, 2026-11-20). Before the address, `serve_alone`
  calls `source` once: for the server that reads git's `origin`, the glab login and the CA certificate,
  asking no tracker, though a token glab keeps in the keyring is asked of glab here
  ([reading-the-server](reading-the-server.md)), so the address waits for glab, 30 seconds at most, and
  glab uses the network to renew an OAuth login that has run out (#71); for `--snapshot` it opens the
  file and refuses a directory (`SnapshotFile::open`; on Linux and
  macOS opening a directory succeeds, so the open alone would let one through). Either failing exits
  2 with no address, as a port in use or a config error does. The tracker `source` opened is the one
  the first read reads (`App::start` takes it), so nothing is opened twice; later reads open their
  own through `Open`. The terminal says on stderr when the first
  read starts and when it ends, with the number of families and the time, or why it failed; stdout
  carries the address only, since callers read its first line.
- **One read at a time; a refresh during one starts nothing** (issue #35), per repo. `Repo::begin` marks a read
  as running, and `App::start` marks it before returning, so a refresh that arrives before the
  thread runs cannot start a second one. `POST /api/refresh` while a read runs answers the
  `/api/families` shape at once with `state` `reading`; otherwise it reads on the request's thread
  and answers when the read ends (worker's judgement, 2026-11-23: the brief changed only the refresh
  that meets a running read). A read that panics is caught (`Repo::finish`) and kept as a failed read
  naming the panic, so `reading` is always released and the next refresh reads again.
  `read_at` is when the kept read finished.
- **`state`** (`Repo::state`, worker's judgement, 2026-11-23, derived from what the page must
  show): `reading` while any read runs, the first or a refresh; `failed` when the last read failed,
  with `error` its message; `ready` when it succeeded. `tree` and `read_at` are the last read that
  succeeded, `null` until one has, and stay through a later refresh and a failed one: a page opened
  during a refresh shows the kept families at once, and one opened after a failed refresh shows them
  with the failure. A failed refresh answers 502 to the request that asked.
- **Who may ask.** A request whose `Host` is not `127.0.0.1` or `localhost` at the port (any case;
  no port means 80, as browsers send it) is refused (403) before anything is read, which stops a
  website from reading the tracker through DNS rebinding; a head with two `Host` lines is refused
  (400). Under `/api/`, a request a browser marks `Sec-Fetch-Site` other than `same-origin` or
  `none` is refused, so another site's page cannot make the server walk the tracker with the user's
  token; any method there but GET and HEAD whose `Origin` is another site's is refused too, for a browser that sends no
  `Sec-Fetch-Site`: a refresh, and a change of the settings or the repo list (#63). A request with neither header (curl, a script on the machine) is served
  (`App::ours`, `App::handle`). Every answer sets `no-store`, `nosniff`,
  `no-referrer` and a CSP allowing only the page's inline script and style and `connect-src 'self'`.
  `/api/repos` is under `/api/`, so the same checks hold for it, and a repo name is never a path:
  the server looks it up among the registered names and opens only the clone path the list holds.
- **JSON**: `/api/repos`, `/api/families` and errors carry `serve::JSON_VERSION` 9 (8 before #73, 7 before #61, 6 before #63, 5 before #58, 4 before #51, 3 before #47, 2 before #45) —
  `{version, showing, clone, read_at, error, repos: [{name, path, state, error, read_at, families, open}]}`, `{version, repo, state, error,
  read_at, badges, versions, priorities, tree}` (`versions` `null` with no version axis or no kept read, otherwise
  `[{value, roots, done, open, released, dropped}]`, `versions::to_json`, *Target versions* below; `priorities` `null` with no priority axis or no kept read, otherwise `[{value, roots}]`, `priorities::to_json`, *Priorities* below), `/api/item/N`'s `{version, number, title, state, labels, url, body, body_html,
  comments: [{author, created_at, internal, body, body_html}]}` and `{version, error}`; `/api/item/N`
  came with #48 at version 4, since adding an endpoint changes no existing shape, and its `comments`
  is `null` where the source did not record them ([not-recorded-is-not-none](not-recorded-is-not-none.md)); `showing` is `registered`, `clone`, `snapshot` or `nothing` (*The list while serving*, below), `clone` the clone
  `serve` was started in as `{name, path}` or `null`, `read_at` the last read of the clone or snapshot shown, `null` with registered repos, whose own `read_at` says it, and `error` why the list cannot be read; `repos` is the registered repos in the order they
  were registered, empty with none registered or with `--snapshot`, and `families` and `open` count
  the kept read's families and open items, counted once when the read ends (`open_items`), `null`
  until one has; `repo` is the repo's name, `null` for the clone it runs in. With repos registered,
  `/api/families`, `/api/refresh`, `/api/tree/N` and `/api/item/N` name one with `?repo=NAME` (`App::repo`): none or
  `repo` given twice is 400, a name not registered 404; with none registered, a `repo` is 404, so a
  caller asking for a repo never gets the clone's tracker in its place. The query is kept apart from
  the path by `parse_head` and read as `&`-separated pairs, no percent-decoding; `tree` and `/api/tree/N` are
  `tree::to_json` at its own version ([drawing-a-tree](drawing-a-tree.md)). `read_at` is UTC,
  written by `utc` with no date crate. Status: 404 for an unknown path or number, 405 for a known path
  with another method, 400 / 413 for a head or body it will not read, 403 as above, 502 for a read
  that failed, with the tracker's message.
- **What the server needs of the computer it runs on is one trait, `Keeper`** (#63): the repo list and the
  settings, read and changed as their files hold them then, the clone `serve` was started in, and a clone's
  tracker and config. `cli::serve::HomeKeeper` is the real one over `~/.gltree`; the tests hold one in memory
  (`FakeKeeper`), so no test in `src/serve/` touches a home folder.
- **The list while serving** (#63). `App::sync` reads the list file on every `/api/repos` and every call that
  names a repo, and brings the repos shown in line with it, so a repo added or removed on the page or by `serve
  add` and `serve remove` shows with no restart. A repo is the same one while its name and path are; a new one
  gets its first read on a thread, and one that kept both keeps its read. The lock on the repos shown is held
  over the file read, so two requests at once start one first read. Three cases are settled:
  - A repo removed while it is read goes at once. The read ends on its own `Arc` and is dropped with it.
  - A list that breaks while `serve` runs changes nothing shown: `/api/repos` carries the reason in `error`, the
    settings page says it, and a change is refused, so the broken file is never written over.
  - The last repo gone shows what a restart would: the clone `serve` was started in, or, outside one,
    where a restart would stop with exit 2, a page that says no repo is registered and leads to the settings
    (`Shown::Nothing`; maintainer, #63). The first repo added takes the clone's place, and the clone joins it
    only when asked (`clone_too`), both or neither.
  With `--snapshot` the list is never read, and a change to it answers 409.
- **Two writers** (#63). `serve` and the `serve add` / `serve remove` of another terminal can write one file at
  the same time. `lock::change` takes an exclusive `File::lock`, and inside it the file is read, changed and
  written, so a change is made to what the file holds then and never to a copy read earlier. The lock is on
  `<file>.lock` beside the file, since `replace_file` renames a new file into place and a lock on the old one would
  guard a file no longer there. On a file system without locks the change runs
  without one: `ErrorKind::Unsupported`, and `ENOLCK` by its number (37 on Linux, 77 on macOS, from the `libc`
  crate 0.2.191), which NFS with no lock service answers and std 1.96 gives no kind (`no_locks_here`). A reader takes no lock: 4 readers of 200 reads each beside 8 writers saw no missing or
  half-written list in 8 runs on Windows (`changes_made_at_once_are_all_kept`, 2026-12-22).
- **The settings** (#63) are `~/.gltree/settings.toml`: `auto_refresh` (`true`), `refresh_minutes` (60; one of 15,
  30, 60, 180, 720) and `theme` (`system`, `light`, `dark`), each optional. They sit in a file because a browser keeps
  its own storage per port, and `--port 0` changes it. A change names only what it changes and is merged into the
  file. A file that breaks a rule is refused whole: the page uses the defaults and says why, and a change is
  refused until the file is mended. `/api/settings`' shape is in the README.
- **Automatic refresh** (#63; on, every hour, from the start: maintainer). The page decides, not the server,
  since only the page knows which repo is shown and whether it is visible: a page nobody looks at costs the tracker
  nothing. `readIfDue` runs only at the end of `watchList`, with the list just read; `watchList` runs every 3 s, and at once when
  a repo's read arrives, when the settings change and when the page becomes visible, so a repo opened or returned to
  after its time is read then. The time counts from the server's last read of the repo (`serverReadAt`, from
  `/api/repos`), not from the copy the window holds: with the repo open in two windows, one read serves both. The
  other window sees a newer `read_at` and takes that read from `/api/families` quietly (`takeNewerRead`), with no read
  of the tracker; with automatic refresh off it stays as it is. The page's own last try counts where it is
  later (`page.triedAt`), so a read that
  fails is tried again after the interval and not on the next tick, and a clock that disagrees with `read_at` does
  not start one read after another (seen with the page's clock moved 61 minutes on: 7 reads in place of one).
  A hidden page sets no timer.
- **A quiet refresh** (`refreshQuietly`, `settlePage`; #63) changes what is read and leaves the reader where they
  were: no busy button, no reading dot on the shown repo's tab, no fade and no counting. The selected family stays
  while it is in the tree, even when it no longer belongs to the list shown (`pickRoots(true)`), so finishing a
  family does not close an issue being read. The list keeps the first row in sight at its height, except at the
  top, where it stays at the top, and except when focus moves from a fallback to a family row, which the list then
  scrolls to show; the detail keeps its scroll. Focus moves only when what held it was drawn again, or when it is on
  a fallback, which is decided again (#56; *Focus survives a redraw*, below). An open
  version menu and an open search keep their place. The refresh button pressed meanwhile takes over
  (`endQuietRead`), and a switch of repo drops the read's answer. A failure shows the banner the button's does.
- **The settings page** (#63; the maintainer picked variant A of three) covers the tree, which stays in place
  with `visibility:hidden`, so its scroll, folds and open issue are there on the way back. It is opened by the
  Settings button and closed by it, by "← Back to the tree" and by Escape; a search result or a changed address
  closes it too. The next read's time is its largest line. Its parts are updated in place, a refused
  removal and an unreadable list each on a line of its own, and the repo rows are
  drawn again only when their markup changed, so a tick of the watch takes neither focus nor typed text. While a
  change to the list is on its way no poll runs and an earlier poll's answer is dropped (`beginListChange`), so
  an old list never undoes a change on the page. Changes to the settings go one after another
  (`lineUpSettings`), so the last choice is the one kept.
- **The theme** (#63) is `data-theme` on `<html>`, written into the page by the server (`routes::page`), so a page
  opened dark is never drawn light first. The palette is one set of `light-dark()` values that follow
  `color-scheme`, and the two `data-theme` rules hold only under `forced-colors:none`, so forced colours follow the
  system whatever the theme.
- **Default port 7420**, a free pick (worker's judgement, 2026-11-19); `--port 0` takes a free one and
  the printed address says which.
- **The page** (`src/serve/page/`): hand-written HTML (`index.html`), CSS (`style.css`) and JS
  (`script/`, one file per view: `list.js` the root list and its head, `detail.js` the detail pane
  and the zoom, `relations.js` the relation rows the detail pane and the issue view share, `tree.js`
  the tree rows and folds, `issue.js` the issue view, `search.js`, `tabs.js` the repo tabs, which
  repo is shown and `boot`, `reads.js` the reads, the whole-page paint and the quiet one, `watch.js` the
  watch on the list and automatic refresh, `settings.js` the settings page, `focus.js` the redraw focus rule,
  `common.js` the shared helpers, the finished rule among them, `state.js` the page state, and
  `main.js` the event wiring), each embedded at compile time (`include_str!`) and put together once
  into `PAGE` (`src/serve/routes.rs`): the scripts joined in the order `SCRIPT` lists them,
  `main.js` last since it runs `boot`, and the CSS and the scripts each put in place of the comment
  that ends the `<style>` and `<script>` element in `index.html`. The comment is matched without a
  line end, since git on Windows checks the files out with CRLF by default, and a marker matched with
  its `\n` left the page without its style and script in such a checkout (measured on this tree,
  2026-12-01); a `const` assertion in `routes.rs` stops the build when either comment is missing
  from `index.html`. No framework, no build step, and no outside address in it (a unit test refuses `://` in the assembled `PAGE`, so it covers every part). Its layout
  follows the Split prototype the maintainer chose (2026-11-19). It applies the state
  axis itself with `tree`'s rule — a root closed with `closed == total` — and computes badges
  and counts from `labels`, `extra` and the config's `badges`; with a version axis the hero adds the
  version numbers after them (*Target versions*, below). Every hero number (families, open
  items, each badge's `missing`) spans all families, finished ones included: `missing` only ever
  marks a closed root, which To do mostly leaves out, and no two of its numbers count different
  sets (maintainer, 2026-11-19). "None" and "Nothing left to do" (or "Nothing in this view", below) are what an empty list and its detail
  say.
- **The page state** (#52, #55). What the page keeps between acts is the fields of one object, `page`
  (#52: the bugs of #30, #31, #37 and #42 came from 28 globals and hand-made redraws meeting); three states
  stay in the DOM, the refresh button's `busy` class, the results' `hidden` and the settings page's `hidden`. Every script reads
  `page`, and only `state.js` writes to it, so a redraw bug is traced to a function there (maintainer,
  2026-12-22, over one reducer, functions per concern and state split by view). An act of the reader is one
  function: choosing a family (`chooseRoot`), going to an item (`goToItem`), choosing a search
  result (`goToResult`), zooming (`zoomOn`, which also takes the group of the row clicked), opening
  and closing the issue view (`viewIssue`, `closeIssue`), switching the repo (`switchRepo`); a change of one
  concern has a small one beside them. They change state, draw nothing, and return the earlier values their
  caller still needs, such as the closed view's scroll. Three limits hold:
  - **Some writes happen while drawing, and their calls stay where they are**: `pickRoots`' version and
    selection, `dropLostZoom`, `revealAim`, the last drawn detail and rows, `standIn`'s fallback. With
    `pickRoots` called before `paintPage` reads the selection and focus, a refresh that drops the
    selected family keeps the old scroll and puts focus on another family's row; before `redrawList` reads
    the selection, "Finished" leaves the old family's detail drawn (headless Edge, 2026-12-22).
  - **A repo switch drops what `resetOnSwitch` lists and nothing else**, and a new field that belongs to
    one repo goes there. What belongs to the page or the list stays (`listing`, `repos`, `settings`, `watchTimer`, `axes`, `showDone`, `flashTimer` among them), and `generation`,
    `treeRequest` and `itemRequest` only count up: back at 0, `itemRequest` lets a late `/api/item` answer
    of the repo before be drawn, and without `flashTimer` the flash of the repo before ends the busy state of
    this one's refresh (headless Edge, 2026-12-22).
  - `only_the_state_script_writes_to_the_page_state` (`src/serve/tests/page_state.rs`) refuses, in
    any other script, `page.<field>` followed directly by an assignment operator, `++` or `--`, the same after
    `++`, `--`, `delete` or `Object.assign(`, and a call on it that changes a set, map or array in place. It
    reads the text, so it misses a write through an alias (`const view = page.view; view.got = …`; accepted by
    the maintainer, 2026-12-22), and also a destructuring assignment (`[page.a, page.b] = …`), a loop target
    (`for (page.a of …)`), a parenthesised field (`(page.a).b = …`) and `Reflect.set` (run against the check,
    2026-12-22; no script writes so).
- **What the page shows** (issue #41: the maintainer picked variant A of three, run on a real
  tracker of about 630 families and 2,800 items, 2026-11-23). A mark tells three states apart, the
  same in the list, the detail head and the tree (`stateMark`): to do, an open item with no open blocker,
  is a hollow ring in `--accent`; blocked, open with an open blocker, a ring in `--warn` with a
  bar; done a filled check in `--done`, its title in `--sub`. The family list's order is its state's and kind's (below; #41 had it by number, highest first);
  children inside a family keep `tree`'s ascending order, the order the work was
  split in, which follows `blocked by` (maintainer, #41). A list row is the mark, the title clamped to
  two lines, the number, a progress bar of `percentDone`, the blockers, and `N left` in `--accent`, or
  `done` when nothing is left, beside the badge chips. `itemsLeft` is the open descendants, or the family
  itself, 1 or 0, when it has no children. A tree row is a grid of mark, number and title, the title
  taking the rest of the width and wrapping anywhere; the blockers and at most 3 labels, then a `+k`
  chip whose `title` names the rest, sit on a second line under the title (`treeRowHtml`); since #50,
  `blocks #N, …` in `--accent` follows `blocked by #N` there when the item names items it blocks
  (`blocksChip`, the item's `blocks` as the tree JSON carries it). On that tracker
  labels per item ran to 12 and titles to 149 characters, and the one-line row let labels take the
  title's width and run past the card. The detail head shows the family's own labels in full.
- **Two axes over the root list** (#51: the maintainer picked variant D of four, run on two real
  self-hosted trackers of 632 and 261 roots, 2026-11-30). Above the list, in its column (`listHeadHtml`,
  `.lhead`), two radio groups choose which roots it lists: state, To do (not `isFinished`) or Finished,
  and kind, Single (a root with no children), Family (a root with children) or All (`AXES`,
  `matchesState`, `matchesKind`, `pickRoots`). Each button shows its count: a state's over every kind, as the
  prototype counted them, and a kind's within the chosen state (`updateListHead`). The defaults are To do · All;
  the choice is page state (`page.axes.state`, `page.axes.kind`) that a refresh and a tab switch keep and a reload
  starts again (maintainer). The order is fixed per state and kind, with no menu, and named in words under the
  buttons (`ORDERS`, `orderInView`, `orderWords`, `#order`, an `aria-live` region; a priority axis puts priority before
  the To do orders, *Priorities* below): To do · Single and To do · All newest (highest
  number) first; To do · Family by `percentDone`, highest first, then newest; Finished by the root's
  `closed_at`, most recent first, then newest, whatever the kind (#57, maintainer, 2026-12-02: #51's To do
  order by `itemsLeft`, a count, sorted a family 96% done below one 0% done and every open single, at 1
  left, above any family with more, while the row's bar shows a share; a single's progress is 0 or done,
  so only its number orders it). Equal shares compare `percentDone`'s whole percent, the value the bar
  draws, as the maintainer put it ("equal percent"; worker's reading, 2026-12-02). A finished root
  whose `closed_at` is not recorded sorts after every dated one and the words add how many (worker's
  judgement, 2026-11-30: no date is made up for it, [not-recorded-is-not-none](not-recorded-is-not-none.md)).
  On the larger tracker 33 of 40 roots to do were singles, which is why the kind axis was asked for (the
  issue's Decided design). A closed root's row shows `closed` and its date in the browser's locale, as
  prototype D did (`closedOnHtml`). Each group follows the WAI-ARIA radio group pattern: one Tab stop, the
  checked radio (`tabIndex` 0, the rest -1); the arrow keys move and choose, wrapping, and Home and End
  go to the ends (`onRadioKey`, which the settings page's radios share, with `markRadio`); a click or Space chooses (`chooseAxisValue`). The checked radio is `--ink` on
  `--surface`, so it reads in both themes, and `Highlight` under forced colours (below). An empty view
  says "None" in the list, and the detail
  "Nothing left to do" under To do · All and "Nothing in this view" otherwise. A go-to into a root
  outside the view (a search result, a relations row) switches to that root's state, and to All when its
  kind is not the one chosen (`goToItem`). The "Finished families" switch went with this.
- **Done items fold** (#41). Under each parent, the root included, the children whose whole subtree
  is closed (`isFinished`, the page's copy of the one rule) fold into one `✓ N done — show` row, N counting those children, placed where
  the first of them stood (`branchRows`). Clicking it unfolds that parent's done children with their
  whole subtrees: a revealed done subtree folds nothing inside it, since it would only show another
  fold row (worker's judgement, 2026-11-23). A lone done child folds too, so the rule has no
  exception. The top bar's "Show done items" switch (`page.showDone`) unfolds every fold; it is a page
  setting and stays through every act. Which parents the reader unfolded is `page.unfolded`, a set of
  numbers that belongs to the selected family: `chooseFamily` empties it when the selection changes to
  another family (`page.foldsOf`), so a walk drawn in place and a refresh that keeps the family selected
  keep the folds as the reader left them, and a new selection starts folded (worker's judgement,
  2026-11-23, following how the detail's scroll is kept). An unfold and the switch redraw the detail
  in place through `drawDetail` with the tree and note last drawn (`page.last`), so the detail keeps its
  scroll and plays no fade; an unfold made while its fold row has focus moves focus to the first row
  it revealed, since the row it was on is gone. That is an unfold from the keyboard, and a click too
  in a browser that focuses a clicked button, as Chromium does (#41's lens review, CDP mouse input:
  focus moved, `:focus-visible` false, so no ring shows). The move is the redraw's focus rule below:
  the fold row has no counterpart, and the first revealed row stands where it stood (#37).
- **The relations box** (#47: the maintainer picked variant 2 of three, run on a real tracker of
  about 2,800 items, 2026-11-24; there 96 of 106 `related` links and 114 of 153 `from` pointed into
  another family). Under the detail's head, `relationsBoxHtml` gathers the `blocked_by_open`, `blocks`, `from`
  and `related` of every node of the drawn item's subtree (the family, or the zoomed item, below),
  that item's first and then each item's in the tree's order, into four groups, Blocked by, Blocks,
  From, Related (`RELATION_KINDS`; #50, maintainer, 2026-11-26: Blocked by added first, the order shared with
  the issue view's box, and "Found while working on" renamed From after the header key), each left
  out when empty, and the whole box left out when all four are. A relation whose two ends are both in
  the drawn subtree shows in both of its groups, `#A → #B` under Blocked by and `#B → #A` under
  Blocks: each group stays the whole list of its own direction (maintainer, 2026-11-26). Blocked by
  lists open blockers only, since the tree JSON carries `blocked_by_open` alone. A row is the target's mark, number and title, `#S →` before it when
  the relation is item S's rather than the root's, and `in #R` after it when the target's family is
  not the drawn one and the target is not R itself, since `#R … in #R` would name it twice (maintainer,
  2026-11-24, after #47 shipped it on every relation to a one-item family). A target in the drawn family is read from it; one in another family from the
  kept full read (`locate`, an index of `data.tree` built once per full read), which holds every
  family, finished ones included. A target in neither (deleted, or newer than the full read) shows
  its number alone and is not a button (worker's judgement, 2026-11-24: there is nothing to go to).
  Each group shows its first 5 rows and a `N more` button that shows the rest (`page.moreRelations`, emptied
  with `page.unfolded` when the family changes); it moves focus to the first row it revealed, as an
  unfold does. Choosing a row goes to the target (`goTo`): another family is selected, with the list switched to
  that family's state first, and to All when the kind chosen does not hold it (#51), and its folds reset as any new
  selection's are (`enterFamily`). A target outside the zoomed item's subtree zooms out first (`goToItem`,
  `insideZoom`; worker's judgement, 2026-11-26: the zoomed tree does not hold it, so the go-to would
  lead nowhere). The target stays the page's aim (`page.aim`) until a family row is clicked,
  another jump is made or the tab changes: every detail drawn for its family, the full read's first
  and the walk's after it, first unfolds the parent of the first finished item on the path from the
  drawn item (the root, or the zoomed item) to the target (`revealAim`, `pathTo`, `zoomPath`), the one fold that hides it, so a walk that finds the
  target newly closed does not fold it away again (#47's bug review). The target's tree row, or the
  detail's title when the target is the drawn item (the family's root, or the zoomed item), is focused once, scrolled into view and
  marked with `hit` for 1.6 s (`markAim`), the mark put back on each redraw within that time. The
  title is a counterpart of its own in `holdFocus`, so a redraw keeps focus on it (#47's spec review).
- **Search** (#48: the maintainer picked variant A of two, run on a real self-hosted tracker,
  2026-11-25). A box in the top bar, "Search # or title", searches the kept full read of the repo
  shown (`itemIndex`, the one index of every item under every root that `locate` reads too, finished families included, built once
  per full read, each item with its root and the numbers above it; an item reached from two roots is
  listed under the first). A query that is a number, with or without `#`, lists
  that item and the items whose number starts with it, lowest first, at most 10; since every number
  starting with N is at least N, the exact item comes first (`searchItems`; the issue says "a few", 10 and
  the order are the worker's judgement, 2026-11-25). Any other query lists the titles holding every
  word, lowercased (`toLowerCase`) on both sides, open before closed and then highest number first,
  at most 30, each word marked in the title with `mark` when lowercasing keeps the title's length,
  and nothing marked otherwise (`highlightWords`). A result row is the item's mark, number, title and its place:
  `family` for a root, `in #R › #P` for an item under one (`resultRowHtml`). Choosing one, by Enter, which
  takes the highlighted row (the first until an arrow moves it), or by a click, goes there as a
  relations row does (`goTo`, here through `goToResult`, which empties the results, leaves any zoom and then
  calls `goToItem`, which closes the view first); the arrows move through the
  rows (`aria-activedescendant` on the box, a `combobox` with a `listbox`), and Escape closes them
  and keeps the text, so an arrow opens them again (worker's judgement, 2026-11-25; a `search`
  input clears itself on Escape unless the key is taken). Leaving the box closes them. With no kept
  read the placeholder and the one row say "Waiting for the full read…"; a tab switch puts it back
  until that repo is read, and a full read that lands while the rows are open runs the query again.
- **The issue view** (#48: the maintainer picked variant 1 of three, 2026-11-25). "View issue" in the
  detail's head, or a tree row, opens an item in the detail pane, replacing its contents in place
  (`openIssue`, `drawIssueView`): "← Back to the tree", "Open in GitLab", the mark, number, state and,
  for an item under the root, the path to it, `#R › #M ›` (#50; it replaced `in #R`), the title,
  the item's own relations, the labels, then the body and the comments. The relations box (`ownRelationsHtml`;
  #50, the maintainer picked variant 1 of three, 2026-11-26) holds the opened item's
  `blocked_by_open`, `blocks`, `from` and `related` alone, in `RELATION_KINDS`' groups, each headed with
  its count and left out when empty, the box left out when all are; it is drawn from the tree node
  the view was opened with, so it shows while the item is still read. A target in the drawn family is
  read from it; one elsewhere from `locate`, with `in #R` as the family box shows it; one in neither
  is its number alone and no button. Choosing a target in the drawn family opens its issue view, which
  keeps the tree's scroll from the first open for "← Back"; one in another family goes to it as a
  relations row does (`goTo`). Finds (the items whose `from` names this one) are not listed: the
  API carries no reverse list (maintainer, 2026-11-26). The head
  is drawn at once from the drawn tree, with "Reading #N from GitLab…" under it, and redrawn from
  `GET /api/item/N` when it answers; a failure shows "Cannot read #N: " and the server's message, with
  "Open in GitLab" still in the head. The item is read on every open and nothing is kept
  (`page.itemRequest` drops an answer that arrives after the view closed or another opened). A tree row is
  entered as variant 3 of the prototype showed: every row ends in a `›`, `--faint`, `--accent` while
  the row is hovered, with no transition; a plain click opens the view, and a click with Ctrl, Cmd,
  Shift or Alt, or the middle button (`auxclick`), keeps the row's own link to GitLab in a new tab.
  A row whose item has no `http:` or `https:` URL is a button, so it opens the view too. While the view
  is open, `drawDetail` only records the tree it was given (`page.last`): a walk, the "Show done items" switch
  and a refresh leave the view, and "← Back" draws `page.last`, so it shows the newest tree with the folds
  and the switch as they now are, at the scroll the tree had when the view opened, with no ring fill
  (`restoreTree`). A refresh that keeps the family selected keeps the view (`chooseFamily`); selecting a family,
  the selected one included, which shows its tree at once, choosing a search result, and a tab
  switch close it (`closeIssue`). Opening moves focus to "← Back"; Back puts it on the row that opened
  it, or on "View issue", and on the detail when that row is gone, as a fallback that stands for the
  row (*Focus survives a redraw*). A redraw keeps focus on both by the keys *Focus survives a redraw* lists.
- **Sub-families and the zoom** (#50: the maintainer picked variant A of three, run on a real
  self-hosted tracker, 2026-11-25). A sub-family is an item that is not a root and has at least one
  child. Each root's row in the list is followed by its sub-families in tree order, depth first
  (`subFamilies`, `subRowHtml`): a button indented 18 px per level below the root, its mark, `↳` and the title,
  `#X · N children`, its progress bar and `N left` or `done`. A sub-family is listed in its
  root's state ([one rule for a finished family](one-rule-for-a-finished-family.md), `matchesState`): every
  one under a finished root, under Finished; under a root with work left, under To do, only those not
  finished. So a finished sub-family under a root with work left is listed in no view, and is reached
  through the root's tree by its `▸ N` chip (maintainer, 2026-12-01, at #51's check: the rule variant D
  showed; the "Finished families" switch had listed it under its root). Every sub-family of a root out
  of the view goes with it. The list stays one flat
  list with no folding of its own (issue #50, story 23); the prototype saw at most 4 sub-families in
  a repo and the issue estimates 30, unmeasured. Zoom is one piece of page state, `page.zoom`, the root
  and the item zoomed into or `null`, and zooming to the root itself clears it (`zoomTo`).
  `detailHtml` takes the family's root as before and draws the zoomed item through the same `cardHtml` a
  root gets, with a path in front (`pathHtml`, a `nav` of one button per ancestor, `#N` and the
  title, then `#X`), so the ring, the relations box and the tree are the item's with no code of
  their own; `page.last`, the walk, the folds and the issue view keep the family's root. A sub row
  zooms into its item, selecting its family first; a tree row with children carries a `▸ N` button
  after the row's link, outside it, labelled "Zoom into #X" (`zrow`, `zchip`); an ancestor on the
  path zooms out to it, and the root's button returns to the whole family; the chip and the path
  move focus to the detail's title. The list's highlight and `aria-current` sit on the zoomed
  item's sub row while it is listed, and otherwise on the root's row (`moveHighlight`). What clears the
  zoom: the root's row (the same family clicked again) and the root on the path, another family
  (`chooseFamily`), a tab switch (`showRepo`, since two repos can hold the same numbers), and a search result
  (`chooseResult`); clearing redraws the detail and moves the highlight with it. A refresh and a walk keep
  it while the item is still under that root in what they drew, and drop it otherwise
  (`dropLostZoom`, in both `chooseFamily` and `drawDetail`, so the kept read's first frame already shows the whole
  family when the item moved).
- **Cleaning GitLab's HTML** (#48). GitLab's GraphQL gives the rendered HTML of a description
  (`WorkItemWidgetDescription.descriptionHtml`) and of a comment (`Note.bodyHtml`), both measured
  present on a self-hosted GitLab by the conductor, a body of about 22,000 characters rendered with its
  table (2026-11-25), so the page needs no Markdown renderer (maintainer, 2026-11-25, over a
  hand-written renderer and a vendored library). The page never inserts it as it came: `cleanHtml` parses
  it with `DOMParser`, which runs no script and loads nothing, and rebuilds it element by element
  (`rebuildNodes`): an allow-listed tag (`KEPT_TAGS`) is made anew with no attribute but `colspan` and `rowspan` up
  to three digits, a `text-align` of left, center or right on a cell, `start` on a list and `open` on
  `details`; a link keeps only an `http:` or `https:` `href`, resolved against the item's URL (`safeUrl` with a base),
  and opens in a new tab with `noopener noreferrer`, a link inside a link is left as its text, and a
  link with no text is dropped: GitLab puts an empty `a.anchor` in every heading (8 in one body on
  the self-hosted server, conductor, 2026-11-25), which would otherwise be an unnamed link; a
  checkbox becomes a disabled one; an image becomes a link to its `data-src` or `src` named "Image: "
  and its alt, or that text alone inside a link, since GitLab's uploads need a sign-in and the CSP
  allows only `data:` images; `DROPPED_TAGS` (`script`, `style`, `iframe`, `svg`, `math`, form controls and
  the like) goes with its contents; any other tag is dropped and its children kept. No `id`, `class`,
  `style` or event attribute survives, so a body cannot pose as the page's own `#vb` or a `data-n` row.
  GitLab renders the TOML header as a code block marked `data-lang-params="frontmatter"`, the first
  element of the description, in a `div.markdown-code-block` (conductor, live self-hosted GitLab,
  2026-11-25); `cleanHtml` drops that block when it is the first element, and leaves a later one, which a
  person wrote. A snapshot keeps no HTML (`Item::desc_html` and `Comment::body_html` are never
  written or read, `#[serde(skip)]`), so `body_html` is `null` and the page shows the Markdown as
  escaped text with its line breaks, the header cut as `header::parse` cuts it (`stripHeader`); comments
  not recorded say "Comments not recorded; take a fresh snapshot", as `gltree show` does.
- **Repo tabs** (#45: the maintainer picked variant A of three, run on a real tracker of about 630
  families plus two synthetic repos, 2026-11-24). With repos registered, a row of tabs above the hero
  (`#tabs`, a `nav` of buttons) names each repo in the order `/api/repos` gives, with its open items
  (`N left`) once it has a kept read, a dot in `--accent` while it is read and one in `--warn` when its
  read failed, its `title` naming why. The chosen tab has `aria-current="page"` and shows today's page
  for that repo unchanged: every API call carries `?repo=` (`repoQuery`). With none registered (`page.repos`
  empty) the row stays hidden and no call carries `repo`. The page asks `/api/repos` first (`boot`),
  again every 1.5 s while any repo is read and every 3 s otherwise (`watchList`, one timer), and again when the shown repo's read
  ends (`takeFamilies`), or a refresh of it fails with an error status (`request`), so its tab shows the failure; the buttons are made again only when the list changed (`drawTabs`) and updated in place otherwise (`updateTab`), compared by name as strings
  and never put into a selector, so a tab with focus keeps it through an update. The chosen tab is
  the address after `#`, the name through `encodeURIComponent`: a click sets `location.hash` and the
  `hashchange` that follows switches (`showRepo`), so the back button goes to the tab before and a reload
  or reopened page shows the same repo; a hash naming no registered repo changes nothing, and with no
  hash the first repo is chosen and written with `history.replaceState`. A switch resets the page to
  that repo's first paint (no data, no selection, no kept walks or folds, "Reading…", the button idle)
  and loads its families (worker's judgement, 2026-11-24: the issue keeps the chosen repo, not the
  family chosen in each). `page.generation` counts switches: an `/api/families` or `/api/refresh` answer, a
  failure included, that arrives after a switch is dropped, and so is the next `loadFamilies` a `reading`
  answer scheduled, so an old repo's refresh never paints over the new one; a walk is dropped by `page.treeRequest`
  as before, which a switch also raises. The tabs add no motion: the dots do not pulse.
- **The focus ring** (#60, 2026-12-21). The page draws its own:
  `:focus-visible{outline:2px solid var(--accent);outline-offset:2px}`, with `Highlight` as its colour under
  forced colours. Before it, the browser's ring computed `auto 1px rgb(16, 16, 16)` in headless Edge 158 and
  hardly showed on the dark palette and under dark forced colours. The look is the maintainer's (variant F2
  on #60): the ring is the accent and a chosen control's fill the ink, so a chosen control with focus shows
  both. A group header (`.gh`) and a list row (`.li`) draw it on their edge instead (`outline-offset:-2px`):
  in headless Edge 159 a header stuck at the top of the list lost the ring's top side to the list's scroll
  edge, and a row right under a header lost its top side under that header, which is sticky, opaque and
  drawn above the rows (`z-index` 2). Every other control measured keeps the ring outside and shows its four
  sides: the first and the last version menu entry with the menu scrolled to that end, the last row of the
  list, a hero number, a radio, the switch, the search box and a tree row. The ring's contrast with the
  colours beside it, from screenshots (WCAG 2.2 SC 1.4.11 asks 3:1 against adjacent colours): light 5.3 to
  6.3:1, dark 5.2 to 6.6:1, light forced 15.1:1 (`#37006e` on white), dark forced 14.4:1 (`#1aebff` on
  black). On a side where the ring runs beside a neighbour it is lower there: an unchosen radio's ring
  beside the chosen radio, and a version menu entry right under the checked one (3.0:1 light, 2.7:1 dark,
  1:1 under forced colours, both `Highlight`); its other sides keep the ratios above. Until #64 the top side
  of a stuck header and of the first row under a header were lower too, beside the list's border and the
  header's line; a header's ring now covers its card's line and a row starts 4px below it (#64, measured in
  the four palettes in headless Chrome 159, 2026-12-22: no side under 4.6:1). At rest
  a row would keep a ring drawn outside it; scrolled against its stuck header, or to the list's bottom edge,
  it would not, so the ring stays on its edge (#64). A real Windows high-contrast theme was not measured.
- **Chosen controls and marks under forced colours** (#53 and its follow-up). Forced colours
  (`forced-colors: active`, Windows high-contrast themes) replace every colour the page sets that is not a
  system colour, borders and backplates included, so a state shown by colour alone vanishes. One
  `@media (forced-colors: active)` rule at the end of `style.css` holds every control and mark that needs
  it. The chosen state and kind radio takes `Highlight` with `HighlightText` and a `CanvasText` border (a
  border, not an outline, so its focus ring stays; its padding shrinks by the border's width, so its size
  does not change), the chosen repo tab takes `Highlight` with `HighlightText` and a `Highlight` border
  (its count span and dot too), the switch's track is outlined and its knob is `CanvasText`, and the switch
  when on takes a `Highlight` track with a `HighlightText` knob, so its side and its fill both carry the
  state. The marks a background alone drew take a line or a system colour instead: the selected family
  row's highlight (`.list .hl`) a `Highlight` outline set 6px inside it, so the row's focus ring, drawn on
  its edge (*The focus ring*), stays a separate line (#60: at 4px the two met and read as one thick
  line); a pressed hero version number
  (#58) `Highlight` with `HighlightText` and a `CanvasText` border with its padding shrunk, as the chosen
  radio, its label and bar too, and no shadow (the page's inset ring, which is not forced under
  `forced-color-adjust: none`); outside forced colours that ring, not an outline, marks it, so the focus
  ring stays apart from the pressed state (a follow-up of #58: an outline hid it in every palette);
  the checked version menu entry (#59) as the pressed number, `Highlight` with `HighlightText`, its
  bar's fill too, and a `CanvasText` border with its padding shrunk;
  a version's card and its header a `CanvasText` border, the line under the header one of its sides, which
  its focus ring, drawn on the header's edge since #60, covers while it has focus, and an open card's top
  corners square (#64, *The list* below); the chosen search result a
  `Highlight` outline drawn inside it (it never takes focus: focus stays in the search box); the go-to
  target (`.hit`) a `Highlight` outline 2px outside it, only while it is not `:focus-visible`, since the
  target is the element `markAim` focuses and an outline would hide its focus ring, which marks it then;
  a search match (`mark`) an opaque `Mark` with `MarkText` in place of the page's 22% tint, which left
  black on near-black in the dark palette; the blocked mark's bar a top border, so it
  takes the forced colour of its ring (`LinkText` inside a link); a progress bar a 1px outline with a
  `CanvasText` fill; and a repo tab's dot a ring when reading and a disc when failed, on a chosen tab as on
  the others, so the two still differ (worker's judgement, 2026-12-02). The done mark needs nothing: its
  check is a border, which forced colours keep, so it stays apart from the open ring. Edge keeps a system
  colour the page sets under `forced-color-adjust: auto` but forces a `currentColor` background to
  `Canvas`, so a fill names a system colour; and it paints a `Canvas` backplate behind text, which hid
  `HighlightText` text on the chosen radio and tab; those two take `forced-color-adjust: none` and no other
  element does. A control or mark whose state is a colour belongs in this rule; a hover background is not
  in it (Known holes). `a_chosen_control_is_drawn_without_an_outline` (`src/serve/tests/page.rs`) holds
  the border-not-outline part: it fails on a `style.css` rule whose subject is a chosen control and that
  sets an outline, and names the rule; `chosen()` there holds which markers count, and `MAY_OUTLINE` the
  exceptions, each with its reason. `an_outline_never_replaces_a_focus_ring` (#60) holds the wider rule: the
  page's focus rule (`FOCUS_RULE` there) sets a drawn outline, and otherwise only its colour and offset;
  a control that draws the ring on its edge (`RING_INSIDE`, each with its reason) sets only the offset;
  and no other rule sets an outline, unless its subject is guarded by `:not(:focus-visible)`, as `.hit`'s
  is (`:not(:focus)` and `:not(:focus-within)` guard too, since a focused element matches both; one
  `guarded()` reads the guard for this check and the chosen-control check alike), or `MAY_OUTLINE` lists
  it, with its reason, as an element that never takes focus.
- **The repo tabs' accessible name** (#53). A tab reads its dot's label when shown, its name and its count
  apart ("app 86 left", "read failed docs", from Chromium's accessibility tree in Edge 158, 2026-12-02), with
  no space in the markup: `.tab` is `display:flex`, so its spans are blockified and Chromium separates
  them. #51's radios ran together because their count is inline; a tab made inline would need the space.
- **No filter bar** (#41, taking over #40). The page once had a filter per badge value and per
  badge's `missing`; the maintainer does not use them (2026-11-23), and with no `[[badges]]` the bar
  held one "All" button that changed nothing. The buttons, their state and the dimming of
  "Finished families" while one was chosen went with them. `[[badges]]` and `/api/families` are
  unchanged and the badge chips still show where configured.
- **Reading state.** While `/api/families` answers `reading` the page asks again every
  second (`takeFamilies`, `loadFamilies`; worker's judgement, 2026-11-23) and shows the refresh button's busy state; the
  list area keeps "Reading…" until there is a kept read. When the read ends, `ready` paints the page
  and flashes "Up to date", as a refresh does; `failed` shows its `error` in the banner through
  `showBanner`, "The read failed" with no kept read and "The refresh failed" with one, and the button can
  read again. A refresh answered `reading` takes the same path. Open
  blockers show on every node, the root in the list and the detail included. Counting motion is off
  under reduced motion, as the fades are.
- **The layout fills the window and the page does not scroll** (maintainer, 2026-11-23, choosing variant
  A2 of four in a prototype run against 150 synthetic families and an 86-item family; issue #38). The top
  bar and the hero stay; the family list and the detail share the rest of the window and each scroll on
  their own, so a family chosen far down the list shows the top of its detail, and scrolling a long detail
  leaves the list where it was. The body is a column that is the window's height and does not scroll;
  `main`, `#m` and the split each take what is left (`flex:1` with `min-height:0`, without which a
  flex item grows to its content); the split's one row is `minmax(0,1fr)`, which the list's column and
  the detail fill by the grid's stretch, the column with `min-height:0` so that `.list` (`flex:1`) takes
  it; `.list` and `.detail` are the two scroll containers. The banner, "Reading…" and an empty list
  lay out inside the same column. A new selection gives the detail a new element
  (`crossfade`), so it starts at its top; a walk's tree drawn in place (`drawDetail`) keeps the detail's scroll,
  and a refresh that leaves the same family selected gives the new detail the scroll the old one had
  (`paintPage`; the maintainer, 2026-11-23, at #38's review: a refresh used to keep the page's scroll). A
  refresh that selects another family starts it at its top.
  The selected row is brought into view inside the list, nearest edge and with no motion (`scrollIntoList`, from
  `moveHighlight`), below its version's stuck header where it has one (#64: coming from above it stopped at the
  list's edge, with 36.5 of its 84px under the header, and 46 once the header grew), whenever the list is
  drawn or the selection moves: a refresh draws the list again at its top, and a change of state or kind can leave the selected row outside the part shown; a row that keeps focus
  through a refresh is brought into view after it (*Focus survives a redraw*, below). An automatic refresh
  keeps the list where it is instead, but for a row focused from a fallback (*A quiet refresh*, above). A change in the
  list's own size moves the highlight only (`listResize`, a `ResizeObserver` on `.list`, observed again
  by each `paintPage`), so it does not take the list away from where the reader scrolled it: a window
  resize, and the scrollbar going when a crossfade's ghost leaves, which reflows rows that wrap by width
  (#58: a row with `also in` was one line taller while the ghost held the scrollbar, and the highlight
  kept that height; measured in headless Edge, 2026-12-16). A row reached by
  Tab is brought into view by the browser's own focus scrolling. Only desktop full-screen windows were
  judged; narrow windows are out of scope (maintainer, 2026-11-23). The page declares
  `color-scheme: light dark` unless a theme is chosen, so under a dark system theme the two scrollbars and other native controls
  are dark too. The highlight and the list's crossfade ghost are positioned against `.list`, their
  containing block, so they scroll with the rows. The detail's ghost is positioned against the split,
  which does not scroll; it is the old `.detail` itself, a scroll container of its own, and keeps the
  scroll it had while it fades.
- **How the page moves** (maintainer, 2026-11-20, choosing variant D of four after the earlier motion
  was too strong to look at and a version with almost no fade flickered). Content moves by opacity only:
  nothing slides, rises, scales, overshoots or lifts on hover. Content enters by a plain 0.22 s fade (the
  CSS class `enter`); a list or a tree fades in as one block, with no per-row delay. The detail and the
  list rows (as one block) change by a crossfade (`fade()`, which also gives the new content its
  `enter`): the old node itself, not a copy, becomes the ghost; it is taken out of the flow over the same
  place, held to both side edges of its container so that it keeps the new content's width when a
  scrollbar comes or goes, and to the height it had, since the detail stretches to its grid row and a
  ghost out of the flow would otherwise shrink to its content (#38), and fades out in 0.22 s while the new content fades in under it, so the place never goes blank.
  The ghost loses its id and is `inert`, so it takes no pointer events and is hidden from assistive
  technology; it starts at the opacity the old content showed at that moment (a fade-in cut short does
  not pop back to full), and removes itself when its own fade ends or is cancelled, as when reduced
  motion turns on mid-fade. Three things that are not content keep a motion of their own: the
  highlight moves to the selected row in 0.22 s and the ring fills in 0.4 s, both on the page's `--ease`
  curve, which does not overshoot, and the hero counts up in 0.3 s. The knob of each switch slides between its
  two sides on the same curve, since its side is the switch's state (worker's judgement, 2026-11-20),
  and the refresh button's busy icon spins. Nothing else moves: the state marks and the fold rows
  carry no transition, and an unfold draws in place with no fade (#41). Under reduced motion every fade,
  crossfade, highlight move, ring fill, count, the spin and the knob's slide is off or instant: the
  CSS rule that turns motion off selects `*`, `::before` and `::after`, since `*` alone does not
  match pseudo-elements and the knob is the switch's `::after` (checked in headless Edge with reduced
  motion emulated, 2026-11-23: no element or pseudo-element keeps a transition or an animation, and
  toggling the switch starts none).
- **Target versions** (#58: the maintainer picked variant D3 of six on a throwaway prototype, 2026-12-16;
  decided there: a label, not a milestone; roots only; released versions listed in the repo config,
  never inferred from issue states). Where one badge is the version axis
  ([reading-the-repo-config](reading-the-repo-config.md)), each full read also groups the tree's roots
  by the rest of their labels under its prefix (`versions::groups`, from `Repo::read_all` with the
  config that read used, kept in `Done` beside the tree), so a refresh regroups and each registered repo
  groups by its own config. The order lives in Rust, not the page (`versions::order`): a value that is,
  after one optional leading `v`, non-negative integers split on `.` is a version, compared part by part
  as numbers (as digit strings, so no width overflows) with one that is the start of the other first;
  every other value comes after, by text; two values that are the same version (`v1.0`, `1.0`) keep
  text order, since the values come out of a `BTreeMap`. Groups: the values not released in that order,
  then the roots with none (always there, empty or not), then the released values, newest first, then the
  dropped roots (below), a group only when a root is in it; a root
  with two values is in both (story 20: the mistake shows). `released` matches a label's value as
  written (worker's judgement, 2026-12-16: a release is the text the maintainer lists), so `"1.0"` does
  not release `v1.0`. `done` is `tree::is_finished`, the one rule
  ([one-rule-for-a-finished-family](one-rule-for-a-finished-family.md)), and `open` the rest. The page
  reads the groups and computes none (`page.data.versions`).
  - **Dropped roots** (#61): a closed root with no version that carries a label listed as `dropped` is
    in a group of its own (`value` `null`, `dropped` true) instead of the group of roots with none,
    which so holds no root closed as not done; it keeps the roots closed before the repo had target
    versions, which `check` does not report (#69, [checking-the-tracker](checking-the-tracker.md)).
    Decided by the maintainer (2026-12-24): a root
    with a version stays under it and its progress counts as before; an open root with the label stays
    under "No version"; closed is the root's own state, not `is_finished`, so one closed over an open
    child is in the group and shows under To do. The group comes last in the JSON: drawn in that order
    it is the list's last card, and the menu, which skips the released groups, lists it right after "No
    version". The page draws a folded card "Dropped" below "Released", as every group's card is, and
    nothing at no roots: the maintainer picked variant A of three on a throwaway prototype (2026-12-24),
    over a line inside the "No version" card and a plain line with no card, for a group that is only set
    aside, folded and quiet. The name is not "Not done", which beside "3 of 9 done" reads as not
    finished yet. The axis badge's `missing` text and hero count leave these roots out, for the reason "No
    version" does; another badge's `missing` does not (maintainer, 2026-12-24). `badgesOf` judges that by
    the labels of the root it is given (`hasDroppedLabel`, over the badge's `dropped`), not by the group
    it is in: the detail draws a root read fresh by `/api/tree/N`, and judged by the last full read's
    groups it showed `missing` on a root that had just got the label (#61's lens review). So the page
    repeats that part of the rule, as it does `isFinished`; which group a root is in stays the server's.
    On two real trackers "No version" held no open root and 26 dropped ones each, so the change shows
    under Finished and in the menu's counts (measured 2026-12-24).
  - **The hero** with an axis keeps the families, open items and `missing` counts first, as it does
    without one, then a line (`.sep`), then the versions (`.vers`, `versionsHtml`): the two lowest
    unreleased versions as buttons, `done/total` counting up with a bar; "all versions" (`#vmenu`), how
    many unreleased versions there are, opening a menu (`#vpop`) of every unreleased version, "No
    version" and "Dropped", each with its progress or its roots counted, any of which narrows the list; and "show all" (`#vall`), drawn only
    while a version is narrowed (#59: the maintainer chose variant E2 with two buttons of five, drawn over
    1, 3 and 9 unreleased versions, a badge with `missing` and roots in two versions, 2026-12-21; #58's hero
    gave five buttons and a `+k more` that was not one, so a sixth version could not be narrowed to, and
    dropped the three counts). A version chosen from the menu that is not one of the two shows as a third
    button, pressed, while it is chosen, "No version" included, so the hero says what the list is narrowed
    to (the worker's reading of the verdict's words, kept by the maintainer, 2026-12-21: the prototype
    drew no third button for "No version"); the released count of #58's hero is not drawn: the hero holds
    the work ahead, and the Released header counts the rest (maintainer, 2026-12-21; the prototype had
    left it out unasked). A number is a toggle
    button (`aria-pressed`): choosing it narrows the list to that group (`page.version`, its key), choosing
    it again or "show all" lists every group ("show all" with focus puts focus on the number that was
    pressed, or on "all versions" when that number was a third button); a menu entry chooses and does not toggle, being a
    `menuitemradio`. The versions are drawn again in place on every list redraw (`updateHero`, holding
    focus), and their numbers carry their values, so a redraw shows them without counting up. A narrowing
    combines with state and kind, whose counts stay over every root; it is kept through a refresh while its
    group is still there unreleased, and dropped otherwise (`pickRoots`); a tab switch drops it
    (`showRepo`), unlike the state and kind choices above (maintainer, 2026-12-16: a version value belongs
    to its repo, so a narrowing carried across tabs would be the leak story 23 of #58 rules out).
  - **The version menu** follows the WAI-ARIA menu button pattern (w3.org/WAI/ARIA/apg/patterns/menu-button
    and its menubar page, read 2026-12-21; worker's judgement, since the verdict left the keyboard to the
    page's patterns and a menu that closes on a choice is neither a radio group, whose arrows choose, nor
    the search's combobox): the button has `aria-haspopup="menu"` and `aria-expanded`, the entries
    `role="menuitemradio"` with `aria-checked` and `tabindex` -1. A click, Enter or Space on the button
    opens it on the first entry, Down Arrow on the first and Up Arrow on the last, scrolled into the menu's
    view; in it, the arrows move, wrapping, Home and End go to the ends (`onVersionMenuKey`, through
    `stepTo`, which the state and kind radios share), and Enter, Space or a click chooses, closes it and
    leaves focus on the button. APG's optional Space that checks without closing is not taken. Escape and
    Shift+Tab close it with focus on the button; Tab, or focus going anywhere else, closes it, read after
    the focus has moved (`leaveVersionMenu`, on a timer, since a redraw moves focus into the menu drawn
    again). A press inside the menu keeps focus where it was, as the search results do (its `mousedown`
    default prevented): a press on its padding or between entries otherwise dropped focus to the page and
    closed it (#59's check-it, lens).
    Whether it is open is `page.versionMenu`: a refresh keeps it, a tab switch closes it. The hero sits
    above the list and the detail (`z-index` 3): its `.enter` fade, filled `both`, keeps it a stacking
    context once it ends, and the split, positioned and later in the page, drew over the open menu
    (measured in headless Edge 159, 2026-12-21; under reduced motion, with no animation, it did not).
  - **The list**, grouped, draws a header per group that has roots in the view (`groupHeadHtml`, a
    button with `aria-expanded`): the version, a bar and `d of t done` (all its roots, every state);
    "No version" with how many of its roots the view lists; then "Released · N" with how many roots
    the released versions hold, or, where some are still open, how many are (`releasedHeadHtml`), and under it a
    header per released version, its open count first. It does not list the versions, which unfolding shows (maintainer,
    2026-12-22, over a wrapped list of them: eight of them beside it had left "Released · 8" one letter a line). A
    header's name takes what it needs, up to 70% of the room, before its right side does, so `v2026.12.22` keeps
    one line beside a bar and a count. Under To do, a version whose roots are all finished shows as one line, not
    a button (`allDoneHtml`), as the prototype did. A row carries `also in <values>` when its root is in
    other groups (`alsoInHtml`). Narrowed, the list is that group's rows with no header, and "Nothing
    left in X" or "Nothing finished in X" when it is empty. Headers are sticky inside
    `.list`, each within its own card. A root in two groups has a row, and its sub-family rows, in each, told apart by `data-sg`, the group's key; the
    row clicked sets `page.selectedGroup`, and the highlight, `aria-current` and focus kept through a
    redraw go to the row in that group (`byKey`'s third argument), the first row where none matches
    (check-it finding on #58: they went to the first row, scrolling the list away from the row clicked).
  - **A card per version** (#64: the maintainer picked variant B of three on a throwaway prototype,
    2026-12-22, over a filled band behind each header and the version beside its rows; before it a header
    was smaller than a row's title, on the rows' background, over a 1.2:1 line). Each header and its rows
    are one card (`versionCardHtml`, `.g`, `open` where it lists rows): the version at 16px, "No version",
    "Released" and "Dropped" at 14px, over a line; 16px after an open card and 8px after a folded one, which is its header
    alone; "Released" is a header alone too, and the versions under it are cards set in by 14px (`under`).
    While the list holds a card it draws no box of its own (`.list:has(#rows>.g)`); with no axis, narrowed
    to one version, or empty, it is the one box it was. The rows' indent, 6px from the card's outer edge, is
    the box's. The card's line is 33% ink over the surface, for at least 2:1 against the card and the page
    in both palettes (measured 2.2 and 2.1:1 light, 2.8 and 3.0:1 dark; the prototype's 20% gave under 2:1).
    A card takes no `position`: the highlight and `scrollIntoList` read a row's `offsetTop` and `offsetLeft`
    from `.list`, and a positioned card would become the row's offset parent. The highlight takes its left
    from its row, since a released version's rows start 14px further in. Every header, a folded one too, is
    drawn above the highlight, which passes under it on its way to another version's row (#64's lens review:
    with only the stuck headers positioned, it covered a folded card's name for part of its 0.22 s). A stuck
    header lies over its card's side lines and the rows passing under it, so the area outside its rounded
    corners is filled with the page's colour: a 6px spread shadow clipped to the header's box, since a pseudo-element reaching outside
    it gave the list a sideways scrollbar. Forced colours drop shadows, so an open card's top corners are
    square there.
  - **Folds** are `page.folded`, a set of group keys plus `released`; "No version", "Released" and "Dropped"
    start folded (`foldedAtFirst`); a refresh keeps the set and a tab switch starts it again (`showRepo`).
    A header click toggles its key; "Fold all" / "Unfold all" (`#fa`, in the list
    head after the kind buttons, hidden with no axis or while narrowed) folds every key when every
    header drawn is unfolded and unfolds every key otherwise, its words saying which (`foldAll`, `foldKeys`,
    `everyHeadUnfolded`): judged by every key, a folded group the view does not draw, as "Dropped" is under
    To do, left "Unfold all" with nothing to unfold (#61's review). A fold
    redraws `#rows` in place with no fade (`redrawList(true)`), as a tree unfold does, and holds focus
    by the header's key. With no row listed for the selection the highlight is `hidden`: transparent in its old place
    it still counted in the list's scroll height, and folding every group with a row far down selected left the
    list scrolled past its cards, all blank (measured in headless Chrome 159, 2026-12-22: 4718px to scroll over
    1063px of cards). A narrowing crossfades the rows as a change of state or kind does. The selection
    stays while its root is listed, folded or not; otherwise it moves to the first root of the first
    unfolded group. A go-to into another family (`goToItem`) calls `revealRoot`: it drops a narrowing
    that does not hold the root and, when every group holding it is folded, unfolds the first, and
    "Released" with it for a released one.
  - **Group keys** are `none`, `released`, `dropped` and `v:` and the value (`groupKey`), escaped into
    `data-vg` and `data-vk` and compared against `dataset` as strings: plain text that survives an HTML
    attribute, which no version key can take since every one starts `v:`. The prototype keyed "No version"
    with a NUL character, which the HTML parser turns into U+FFFD, so its header never matched its key.
- **What each act draws** (maintainer, 2026-11-19: selecting a family must not stutter; a detail
  drawn a second time when the walk's tree arrives plays its entrance and ring again). The first read
  and a refresh by the button draw the whole page (`paintPage`; an automatic one, *A quiet refresh*, above): the hero counts up, and the list and the detail fade in.
  A change of state or kind (`redrawList`) sets the radios' state, their counts and the order words in
  place (`updateListHead`), so a radio operated by keyboard keeps focus; the "Show done items" switch
  sits in the top bar, which no act draws again.
  `redrawList` crossfades the list rows when their markup changed; the
  hero counts every family, so a change of state or kind does not change it, and the highlight stays the same element and
  moves to the selected row. A selected family that stays in the list keeps its detail as it is, a
  stale note included, and is not read again. A list that drops it selects its first family and
  crossfades the detail as `chooseFamily` does; a list left empty crossfades the detail to
  its empty line. A change whose rows come out the same changes nothing.
  Selecting a family moves the highlight and crossfades the detail, its ring filling once (`chooseFamily`).
  The tree `/api/tree/N` brings replaces the detail's contents in place (`drawDetail`), keeping the detail
  element, so a fade-in still running carries on uninterrupted and the new ring starts from the offset
  the old one showed. A tree whose markup is the same as what is shown changes nothing; on a live
  self-hosted tracker the walk and the full read gave the same JSON for families of 1, 2, 5 and 54
  items, so a selection there takes this path (read-only run, 2026-11-20). Clicking the
  selected family again reads `/api/tree/N` again and puts it in place through `drawDetail`, with no fade
  (worker's judgement, 2026-11-19).
- **Focus survives a redraw** (issue #37, 2026-11-24). The three acts that rebuild what may hold
  focus, `paintPage` (the first read and a refresh), `settlePage` (an automatic refresh) and `drawDetail` (a walked tree, an unfold, the "Show done
  items" switch), note before they redraw whether focus is inside what they replace (`holdFocus`), and
  afterwards focus its counterpart in what was drawn (`focusTarget`), by a key that survives the redraw: a
  family row by its number (`data-s`; where a root is in two version groups, also by the group its row sits in, `data-sg`), a sub-family row by its item number (`data-x`), a tree row by
  its item number (`data-n`), a fold row by its parent's number (`data-u`), a zoom chip by its item
  number (`data-z`), a path button by its item number (`data-p`), a relations-box row by its group,
  source and target (`data-j`), an issue-view relations row by its group and target (`data-ik`), a
  group's `N more` by its group (`data-g`), a version group's header by its key (`data-vg`, looked up in
  `#rows`), a hero version number by its key (`data-vk`, looked up in `.hero`; `KEY_HOMES`), a version menu entry by its key (`data-vm`, the same), "Open in GitLab" and "View issue" by their class, the issue view's "← Back" (`#vb`), a state or kind radio (`state-todo`, `kind-all`, …; `paintPage` draws the list head again), "show all" (`#vall`), "Fold all" (`#fa`) and the detail itself by their id. Keys
  are compared as strings against `dataset`, never put into a selector, so a number the tracker
  sends cannot change what is looked up; the search covers only `#rows` and `#det`, which a fading
  ghost no longer carries as its id. Where the counterpart is gone, focus goes to a fallback (worker's
  judgement, 2026-11-24, choosing the nearest thing that still means the same place): a family row
  that left the list falls to the selected family's row, or the list when it is empty; something in
  the detail of a family still selected falls to the tree row now at the position it had, the last
  row when the tree got shorter, the row's link where that position holds a row with a zoom chip
  (`rowLink`). Something in the hero with no counterpart, a third version button the redraw dropped or a menu entry of a menu that closed, falls to "all versions" (`#vmenu`) (#59). Everything else falls to the detail: the family gone, the tree
  empty, or "Open in GitLab" or the detail itself with nothing in its place.
  A fallback onto the list or the detail is not where the next redraw starts from (#43,
  2026-12-02): `standIn` keeps it in `page.fallback` with the place it stands for, and `holdFocus`
  decides again from that place while the container still holds that focus. The list stands for a
  family row, so it goes to the selected family's row once one is drawn and stays on the list while
  none is. The detail stands for the element it replaced, kept as `spotOf` read it (its key, class,
  family and tree position), so it goes to that element's counterpart once one is drawn, else to the
  row at its position in a family still selected, else stays on the detail (worker's judgement,
  2026-12-02: the rule that element would have met had focus never left it; the issue left the
  detail's counterpart open). `settlePage` keeps the list's container and draws only its rows, so it asks for that
  decision itself; before #56 focus stayed on the list when an automatic refresh brought rows back. Focus
  going elsewhere in the page, or a pointer press on the container, drops the mark, so a
  container the reader clicked while the fallback held keeps focus, as before. That click is the
  only way a reader puts focus on either: neither carries a `tabindex` outside a fallback (Edge 158,
  measured 2026-12-02). Back onto the detail when its row is gone (`restoreTree`) is marked the same
  way, standing for the row that opened the view (its `data-n`) with no tree
  position, so a later redraw puts focus on that row once it is drawn and otherwise leaves it on the
  detail (worker's judgement, 2026-12-02: the view does not record where its row stood, a view opened
  from a relations row never had a place in the drawn tree, and Back itself chose the detail over a
  neighbouring row). A Back from the head goes to "View issue" and is not a fallback.
  A target that cannot take focus (the list, the detail, a title) gets `tabIndex` -1 for as
  long as it holds focus (`lendTabIndex`), and loses it when focus goes elsewhere: `drawDetail` keeps the detail element, and a detail left
  at -1 would lose the Tab stop Chromium gives a scroll container once it grows long enough to scroll. Chrome 159 gives
  that stop only to a container with nothing in it to Tab to: from the last family row Tab goes to a long detail's
  first button, and to the detail once its contents are replaced by plain text (2026-12-28, #56).
  The list and the detail get the `tabIndex` as a fallback even where they took focus without it (`standIn`, #56).
  Chrome lets an element that scrolls take focus with no `tabIndex`, and drops that focus to the body once the
  element no longer scrolls, the mark with it. So a refresh that shortens a long detail, or empties a list scrolled
  far down whose highlight still lies at the old row, leaves focus where it was (measured in Chrome 159,
  2026-12-28). A pointer press on a long detail that is a fallback now keeps focus on it, as on a short one; before, it
  went to the body.
  Leaving the window is not focus going elsewhere (#56): it takes away neither the `tabIndex` nor the
  mark, so focus is still there on return, and the next refresh decides the fallback again. Until #56
  both went and focus fell to the body. `whenFocusLeaves` tells the two apart. Leaving the window or the browser
  tab fires a blur too, but `document.activeElement` is still the element then, and is the body when focus moves
  inside the page. A refresh that moves focus while the window is away fires no blur, so the window's
  `focus` event checks again on return (all three measured in Chrome 159, 2026-12-28). A mark is
  dropped only by its own container (`dropFallback`), since a list drawn again while the window is away takes the
  mark over before the one it replaced is checked.
  Focus is moved with `preventScroll`, so the detail keeps the scroll `paintPage` gives it back; a
  family row focused this way is brought into the list's view as the highlight's row is (`scrollIntoList`),
  since a rebuilt list starts at the selected row and the focused one may be elsewhere. After an automatic refresh the
  list's own scroll is put back (*A quiet refresh*, above), so a row that was focused before it can stay out of
  view; a row focused from a fallback is brought into view after that, as the button's read does (maintainer,
  2026-12-28, #56). Focus outside
  what is redrawn (the top bar, or nothing) is left alone, so a redraw never takes focus. Focusing
  adds no motion. Choosing a family, which crossfades the detail (`chooseFamily`), and a change of state or
  kind, which crossfades the rows (`redrawList`), keep no focus of their own: each is started from the
  list or its head, outside what it replaces, as long as the activation puts focus on what was
  activated, as a click does in Chromium and the keyboard does everywhere. An activation that leaves
  focus where it was (a screen reader's browse mode, a click in Safari) can leave it on a detail or
  a row these acts replace, and then it is lost; present since the page landed (#37's lens review,
  2026-11-24), left as it is by the maintainer, since the page is judged on desktop Edge.
- **Only the latest tree read is drawn** (issue #30, 2026-11-23). Each `/api/tree/N` read takes a number from
  `page.treeRequest` (`walkFamily`), and `chooseFamily` takes one too, so a change of selection, a selection left empty, and
  the repaint after a full read each make every read still out of date. An answer, a success or a
  failure, whose number is not the latest is dropped: it neither draws nor is remembered. So of two
  quick clicks on the selected family only the second answer is drawn, whatever order they arrive
  in, and a walk sent before a refresh that answers after it leaves the refreshed page as it is. A walk
  that answers while a refresh still runs is drawn, since the page has not changed yet.
- **A failed re-read shows the newer of the last full read and the family's last walk** (maintainer,
  2026-11-23, at #30's confirm stop; the issue left the choice open). The page keeps each family's
  last successful walk and its time in `page.walks`, and empties it when a full read (the first read or a
  refresh) succeeds, so a kept walk is always newer than the kept full read. A failure draws the kept
  walk with "Showing the read of this family at HH:MM:SS" and the error, or the full read with
  "Showing the last full read" and the error. Selecting a family still shows the full read first, as
  before; the kept walk is used only after a failure.
- **The refresh button's states.** Every change of the button, the "Up to date" flash's `ok` class
  included, goes through `setRefreshButton`, which cancels the flash's 1.4 s timer (`page.flashTimer`) first, so a refresh
  started within those 1.4 s keeps its busy state (issue #30, 2026-11-23). Once the button is busy it
  refuses a click, and only `takeFamilies` with `reading` schedules the next `loadFamilies`, so from then on one
  `/api/families` chain runs. Before the page's first `/api/families` answers, the button is not yet
  busy, so a refresh clicked then starts a second chain (see Known holes).
- **Every value the page renders is escaped** (`escapeHtml`: `& < > " '`) and **a link is made only from an
  `http:` or `https:` URL** (`safeUrl`); any other `url`, `null` included, renders the node
  as a button with no link. The one exception is the HTML GitLab renders for a body or a comment,
  which the page rebuilds through an allow-list instead (*Cleaning GitLab's HTML*, below). `tree --json` passes `url`, labels and `[extra]` through as the tracker holds them
  (#26's review, comment on #27), so the page is where they meet HTML.
- **Priorities** (#73). Where one badge lists its values in `order`, it is the priority axis
  ([reading-the-repo-config](reading-the-repo-config.md)), and each full read also groups the tree's roots by the
  rest of their labels under its prefix (`priorities::groups`, from `Repo::read_all` with the config that read
  used, kept in `Done` beside the tree), so a refresh regroups and each registered repo orders by its own config:
  the values in `order` as it lists them, then every other value by text, so a mistyped label shows and is no
  error, then the roots with none, always there. A value no root carries has no group, as with versions.
  A priority is a label and not a header key, since the header holds references between items (ADR-0004); roots
  only, children keeping their order in the tree (maintainer, 2026-12-31).
  - **A root is in one group**, unlike a root with two versions: the group is its place in one list, and two
    places would list it twice. It counts as the more urgent of two values.
  - **The page sorts, the server ranks**: under To do `orderInView` puts the place of a root's group before the
    order of the chosen kind, inside each version group and narrowed as well, and the order words begin "By
    priority, then". Finished keeps its order, since a priority says what to do next. There is no switch and no
    sort menu (maintainer, 2026-12-31, as #51 settled for the list's order).
  - **The chip does not come from the groups**: `valueShown` picks the more urgent value from the labels of the
    item it is given, by the badge's `order` (maintainer, 2026-12-31). The detail draws a root read fresh by
    `/api/tree/N`, and the groups are the last full read's, so a chip taken from them could show an old priority:
    the reason `hasDroppedLabel` judges `missing` by the labels (#61). So the page repeats the pick, as it does
    `isFinished`; between two values `order` does not list it takes the first by text, as `priorities::groups` does
    (JavaScript compares UTF-16 units and Rust code points, which differ only where a character above U+FFFF meets
    one from U+E000 to U+FFFF; reading, 2026-12-31).
- **Badges** come from the repo config ([reading-the-repo-config](reading-the-repo-config.md)) and
  show on the roots, in the list and in the detail, and on a child the detail is zoomed into, which
  `cardHtml` draws as it does a root, from the child's own labels (maintainer, 2026-12-31: the page stays
  so); the hero's counts of `missing` are of roots only. The first label starting with `prefix` gives the
  value (the label's rest); on a list row under a version group the axis badge shows that group's value instead, so a root in two
  versions shows under each header, and narrowed, the version of that header (`badgesOf`'s second
  argument; #59, as the maintainer chose on the prototype), while the detail's field box keeps the first
  label; the priority axis badge shows the more urgent of two values (*Priorities*, above); a closed item with
  none shows `missing` when the badge sets it, but for a dropped root's version
  axis badge (*Target versions*, above). gltree knows no badge by name, which
  keeps [listing-roots](listing-roots.md)' boundary: label meanings are the caller's.

## Code
- `src/serve/mod.rs — JSON_VERSION, DEFAULT_PORT`
- `src/core/versions.rs — Group, VersionAxis, parts, by_number, order, groups, to_json`; `src/core/priorities.rs — Group, groups, to_json`; `src/core/item.rs — label_values`, how both read a label's value; `src/core/tree.rs — is_finished`
- `src/serve/keeper.rs — Keeper`
- `src/serve/repo.rs — Open, Configure, Repo, Repo::at, Repo::started, Kept, Kept::new, Done, Drawn, Repo::refresh, Repo::begin, Repo::finish, Repo::read_all, Repo::families, Repo::read_at, Repo::summary, Repo::tree_of, Repo::item_of, open_items, utc`
- `src/serve/app.rs — App, Shown, App::of_clone, App::of_snapshot, App::of_registered, App::start, App::sync, App::read_first, App::repos_json, App::repo, App::register, App::unregister, App::settings_json, App::change_settings, App::ours`
- `src/serve/routes.rs — INDEX, STYLE_MARK, SCRIPT_MARK, THEME_MARK, holds, PAGE, page, SCRIPT, ReadOne, App::handle`
- `src/serve/http.rs — Request, Head, Status, Response, bind, serve, answer, parse_head, write`
- `src/serve/tests/` — the server's answers through `App::handle`: `requests.rs` (refusals, methods, the page), `reads.rs` (full reads, walks, item reads), `registered.rs` (registered repos and their configs), `changes.rs` (the list and the settings changed while serving, over the in-memory `FakeKeeper`); `page_state.rs` reads the page's scripts: none but `state.js` writes to the page state (The page state); `page.rs` reads `style.css` itself: no chosen control is drawn with an outline, and no outline but the page's focus rule replaces a focus ring (Chosen controls and marks under forced colours; The focus ring)
- `src/core/item.rs — Item::desc_html, Comment::body_html` (never written to a snapshot or `show --json`)
- `src/tracker/mod.rs — Tracker::item_rendered` (a source that renders nothing answers `item_with_comments`)
- `src/adapters/repos.rs — Repo, RepoList, RepoList::file_in, RepoList::load, RepoList::add, RepoList::remove, RepoList::change, Wanted, register, name_error, clone_at, default_name`
- `src/adapters/settings.rs — Settings, Settings::file_in, Settings::load, Settings::with, Settings::change, Change, Theme, REFRESH_MINUTES`; `src/adapters/lock.rs — read, change, locked, no_locks_here`
- `src/adapters/snapshot.rs — SnapshotFile::open` (the check before the address, a directory refused)
- `src/adapters/config.rs — Badge` (serialised as it is into `/api/families`' `badges`)
- `src/tracker/fake.rs — FakeTracker::fail_all_items` (the unit test that a walk reads no full tracker)
- `src/serve/page/index.html`, `src/serve/page/style.css`, `src/serve/page/script/` (`state.js`, `common.js`, `focus.js`, `list.js`, `tree.js`, `relations.js`, `detail.js`, `issue.js`, `search.js`, `tabs.js`, `reads.js`, `settings.js`, `watch.js`, `main.js`)
- `src/cli/commands.rs — Command::Serve, ServeList`
- `src/cli/serve.rs — serve_command, HomeKeeper, serve_alone, serve_registered, listen, print_address`
- `src/cli/sources.rs — repo_list_file, settings_file, registered_clone, registered_config, registered_tracker, source, server, server_in`
- `tests/cli/serve.rs — serve_in, read_families, serve_that_stops, the serve_* tests, in_home, stand_in, read_repos`; `tests/cli/support.rs — gltree, gltree_cmd, at_home`: `gltree` and `gltree_cmd` give every command they start a temporary home (`HOME` and `USERPROFILE`), and every test that runs `serve` or a `serve` subcommand starts it through them; the few tests that start the binary by hand run `tree`, `check`, `new`, `move` and `sync`, which never read `~/.gltree`; `serve_with_repos_registered_shows_each_wherever_it_runs_and_refreshes_the_one_named` serves three registered clones, two backed by local stand-ins that answer every GraphQL request with one page of work items and count the requests, and one whose folder is deleted, then rewrites one clone's `.gltree.toml` and breaks it, refreshing after each; `serve_prints_its_address_while_the_first_read_still_waits_on_the_server` holds the first read behind a local listener that never answers, since a snapshot's read ends too fast to show the order

## Reference behaviour
**None.**

## Cross-cutting invariants
- [A paged read is whole or fails](a-paged-read-is-whole-or-fails.md) — the badges read every label, or the read fails.
- [One rule for a finished family](one-rule-for-a-finished-family.md) — the page's `isFinished` is a copy of `tree::is_finished`, and the state axis reads it; a version group's `done` is `tree::is_finished` itself.
- [Not recorded is not none](not-recorded-is-not-none.md) — `labels` read as `[]` from an old snapshot gives every closed root `missing` and puts every root under No version and in the group with no priority; a finished root without `closed_at` sorts last under Finished, counted in the order words.
- [A test's folder goes with the test](a-tests-folder-goes-with-the-test.md) — a served clone's folder outlives the process that serves it.

## Blast radius
- [drawing-a-tree](drawing-a-tree.md) — the page reads `tree`'s JSON node; a field renamed there breaks the page with no Rust test failing, and a changed finished rule must change `isFinished` in `src/serve/page/script/common.js` too.
- [reading-the-repo-config](reading-the-repo-config.md) — `badges` is read there and checked against `extra_keys`, and the version axis with its `released` and `dropped` lists, and the priority axis with its `order`, with them.
- [the-command-line-contract](the-command-line-contract.md) — a new command, its flags and the API's JSON.
- [reading-the-server](reading-the-server.md) — a refresh costs a full read; selecting a family costs a walk.

## Known holes / open
- #73's page was checked in headless Chrome over CDP at 1440×900 against the real binary serving `--snapshot` over 23
  made-up items (2026-12-31), from three clones: a priority axis alone, one beside a version axis, and the same badge
  with no `order`. Checks: the rows and the order words under To do for each kind, and under Finished; the rows inside
  two version groups and "No version", and narrowed to one version, with Family too; the chip of a root with two listed
  values, two unlisted ones, one and none in the list, and with two listed ones in the detail; a label changed in the snapshot file, not in a
  GitLab, showing on the chip of the detail opened before a refresh, the row moving on the refresh button; with no
  `order`, the rows' markup and the words of the six views, and `/api/families` but for `version` and `priorities`, equal to
  0.15.0's; no console message. Eight mutations of the new page code each failed the checks named for them, one of
  them only after a check with two values that text sorts the other way was added. The harness is not committed.
  With the order words split from the comparison (`orderWords`), 27 views and a child zoomed into in each of three
  such clones, over 23 made-up items, drew the same list, words and detail as 51eada8, with one priority lookup per
  redraw where it made two (headless Chrome 159 over CDP, 2026-12-31).
- #63's page was checked in headless Chrome over CDP against the real binary, a temporary home folder and
  made-up clones over a local stand-in, the page's clock moved on by script (2026-12-22): a quiet refresh keeping
  the selection, the rows' place on screen, the detail's scroll, folds, unfolded items, focus in the tree, on a
  list row, in the version menu and on a search result, and an open issue whose family finished; the button
  untouched and nothing animated; one read per interval, none for the other repo, a hidden page or with the switch
  off, and one at once on return, on opening a stale repo and on a shorter interval; a failure tried once per
  interval; the button and a repo switch during a quiet read. With two windows, for a clone and for a registered
  repo: a refresh in one shown in the other with no read of its own and its next read time moved, a return from
  hidden, 3 reads for both together in 24 s at an interval set to 6 s, and nothing taken with the switch off. A version
  axis gone while its menu was open and scrolled. Each new condition of the page left out or changed failed a check. On the settings page: adding, both refusals, removal
  with its question, a command-line add and remove, the clone and the empty page after the last repo, each theme
  under a light and a dark system with and without forced colours (the palette equal to the one before), the
  snapshot note, both files broken, and widths of 390, 700 and 900. At 390 the tree is cut off at the right,
  as its two columns already were. The harness is not committed, and no test in the repository runs the page's scripts.
- #58's page was checked in headless Edge 158/159 over CDP at 1440×900 against the real binary serving
  `--snapshot` from two clones, one whose `.gltree.toml` makes `target::` the version axis with
  `released = ["0.11", "0.12"]` and one with the badge and no axis, over 17 made-up items: a family half done,
  a finished single, a root in `0.13` and `0.14`, `someday`, a value `x"<y>`, roots with no version and a
  family among them, a released version with an open root and one all done (2026-12-16). Checks: the hero's
  numbers, keys and pressed state, the released count and "show all" hidden; the groups in order with "No
  version" and "Released" folded and the rows under each; `also in` both ways; narrowing by a number, with
  Family, and back by the number and by "show all" (focus on the number); "Fold all" / "Unfold all" and one
  header opening alone after; Released's sub-headers newest first with `1 open`; focus kept on a header
  through its fold; the odd value's header folding; a refresh keeping the narrowing, the folds and focus on a
  number; a search go-to into folded "No version", and into a released version with "Released" folded,
  unfolding them; "no version" with Finished; the highlight fitting its row after a narrowing drops the
  scrollbar; no page scroll; the buttons' accessible names ("1/4 0.13", "0.13 1 of 4 done", "Released · 2
  0.12, 0.11 · 1 still open"); a pressed number under forced colours computing the chosen radio's colours;
  the page with no axis as before; no console message. A third clone with a family in `0.13` and `0.14`
  below 31 newer roots checks that a click on its second row, and on its sub-family row there, takes the
  highlight and keeps the row in view, and that a refresh keeps focus on that row; all three failed
  before the fix, and dropping the group from `byKey`, the row click, the sub-row click, the focus spot or
  the rows each failed them. Not checked: the fallback that focuses the selected row when the focused
  row is gone passes the group too, and no case reached it. Every check but the no-axis one, no page scroll and
  the names failed on the page before #58, and 17 mutations of the new page code each failed the checks named
  for them, the fold redrawn with a crossfade losing focus among them. Screenshots of the grouped,
  unfolded and narrowed list, dark and forced dark, were looked at. The harness is not committed.
- #58's follow-up checked, in headless Edge 158 over CDP at 1440×900, against the real binary serving
  `--snapshot` from two clones with `target::` as the axis (one with `released = ["0.11"]`), `/api/repos`
  answered through CDP `Fetch` and each `?repo=` request sent on to that clone's server (2026-12-16): a tab
  switch after narrowing to `0.13` with Family keeps To do · Family and drops the narrowing, though the
  other repo has `0.13` too, and starts the folds again, both ways; Enter and Space on a hero number,
  "show all", a group header and "Fold all" / "Unfold all" each fire one click and do what it does, focus
  staying where #37 and #43 put it ("show all" handing it to the number that was pressed); under reduced
  motion no element or pseudo-element keeps a transition or animation after a narrowing, a fold, "Fold
  all", a tab switch, and `getAnimations()` is empty, where the same acts without it run fades and the
  highlight move; in the light and the dark forced palette the pressed number apart from the others, the
  headers' line apart from the rows, a folded header's turned mark, and a pressed number keeping its size
  and its text's place. A focused pressed number computed the same outline as an unfocused one in the
  default and both forced palettes before the fix; four mutations of the fix each failed its check.
  The focus ring headless Edge computed then was `rgb(16, 16, 16)` in the dark and the forced dark palette,
  on the chosen radio as on a number, and hardly showed on their dark ground; #60 gave the page a ring of
  its own (*The focus ring*). The harness is not committed.
- A version's hero number counts the roots in every state, while its header's rows follow the state and
  kind chosen, as the prototype did.
- The detail's field box for a root in two versions shows the first label under the axis prefix, and the
  hero below 1280 px wide was not drawn; #59's verdict covered neither (2026-12-21).
- #59's page was checked in headless Edge 159 over CDP at 1440×900 against the real binary serving
  `--snapshot` from two clones over 16 made-up items, one whose `.gltree.toml` makes `target::` the axis
  with eight unreleased versions (0.11 to 0.18) and `released = ["0.10"]`, a badge with `missing` and a
  badge whose labels share the axis's values, with a root in 0.13 and 0.16 and a finished one in 0.12 and
  0.18, and one with the `missing` badge alone (2026-12-21). Checks: the hero's families, open items and
  `missing` counts; the two buttons and "all versions" with 8; the menu's nine entries with their
  progress; choosing the seventh and the eighth from the menu narrowing the list, a pressed third button,
  the menu closed and focus on its button; the checked entry; Escape; a refresh keeping the third button
  and focus on it; the third button pressed again dropping it, focus on "all versions"; Enter, the arrows
  wrapping, Home and End, Up Arrow on the button opening on the last entry; Space choosing "No version" as
  a third button; a choice of one of the two adding none; Tab and a click outside closing it; the chips
  under each header, under Finished, and narrowed, the other badge keeping its first label; `also in`;
  the checked entry under forced colours computing the chosen radio's colours and a border; the open menu
  drawn over the list and the detail with motion; the page with no axis as before; no console message.
  After #59's check-it: a third clone with twenty unreleased versions, whose menu scrolls, checks that Up
  Arrow on the button shows the last entry in the menu's view and that Shift+Tab closes it; the first two
  clones check Shift+Tab, Tab moving focus past the button, a press on the menu's padding keeping it open,
  the state and kind radios' arrows, Home and End, and the chosen entry and the pressed number drawn as the
  chosen radio in both palettes. Each of the three fixed defects failed its check before its fix, and 11
  mutations of the fixes and of the shared `stepTo` and merged rules each failed a check.
  Every check but the no-axis ones failed on the page before #59, or could not run there for want of the
  menu; 15 mutations of the new code each failed the checks named for them; two that survived were
  redundant lines, removed, and one that survived a forced-colours check reading backgrounds alone made
  it compare the chosen radio's colours. The menu drawn under the split failed its check before the hero's
  `z-index`. Screenshots of the open menu, light, dark and forced dark, were looked at. The
  harness is not committed.
- #60's page was checked in headless Edge 159 over CDP at 1440×900 against the real binary serving
  `--snapshot` from a clone whose `.gltree.toml` makes `target::` the axis with `released = ["0.10"]`,
  over the test fixture with versions on its roots and 48 made-up single roots over 20 versions, so the
  list and the version menu scroll (2026-12-21). In each of the four palettes (light, dark, light and dark
  forced colours, emulated): a radio and the chosen radio, a hero number unpressed and pressed, the first,
  the last and the checked version menu entry, a group header at the top and one stuck after a scroll, the
  first row under a header, the last row of the list and the selected row, the switch, the search box and
  a tree row, each focused after a key press (`:focus-visible` true); after the reviews, the menu entry
  right under the checked one, and the list and the detail focused as the fallback does (`tabIndex` -1),
  which show the ring on all four sides at the ratios of *The focus ring*. For each, a screenshot before and
  after focus; the ring found on each side by the pixels that changed, and its contrast with the colours
  beside it (*The focus ring*). Before the ring was drawn on the edge, the stuck header and the first row
  showed no top side in any palette; before the highlight moved to 6px, the selected row's ring and
  highlight met under forced colours. Zoomed screenshots of the chosen radio, the pressed number, the
  checked entry and the selected row with focus, dark and forced, were looked at. The harness is not
  committed.
- #64's cards were checked in headless Chrome 159 over CDP at 1440×900 with a stubbed `fetch` over made-up
  roots (8 unreleased versions, one of them all done, "No version", two released), in the four palettes
  (2026-12-22): the highlight fitting a root row, a sub-family row and a released version's row; the gaps, the
  folded cards and the set-in ones; no sideways scroll; the line's contrast; a stuck header's corners, a
  released one's too; the focus ring's four sides on a header at rest, stuck, folded and set in, and on the
  first row; a refresh keeping focus on a row far down and in view; Enter folding a group whose header is
  stuck, focus on the header and in view; a row selected or focused from above clearing its header and from
  below whole at the list's edge, in a version, in a released one, with no axis and narrowed; focus on a stuck
  header not moving the list; and the highlight stepped 5 ms at a time past a folded card, under its header.
  The groups, their order, folds and text were the same as on 1798b38 at first, after "Fold all", "Unfold
  all", Finished and Family; and with no axis, and narrowed, the page's screenshots in light, dark and forced
  dark matched its, but for up to three pixels in the detail one level apart, which two loads of 1798b38
  also gave. Thirteen mutations each failed the checks named for them. The real binary serving
  `--snapshot` with a version axis drew the cards. The harness is not committed.
- #61's group was checked in `chrome-headless-shell` over CDP at 1280×860 against the real binary
  serving `--snapshot` from four clones: one with `dropped`, one without, one whose `dropped` matches no
  root and one with no axis, over 31 made-up roots, 23 of them dropped, one of those over an open child
  (2026-12-24). 28 checks: the groups and their order under To do and Finished, the card last and not
  set in, no card when the view lists none of it; the hero's `missing` counts, the rows' chips and the
  detail's box for the axis badge and another; unfolding by a click, "Fold all" and "Unfold all"; the
  header stuck after a scroll; a refresh keeping the fold and the narrowing; the menu's entry reached by
  Up Arrow and chosen by Enter, its pressed number, "show all" and the empty line; a search go-to
  unfolding the card; no sideways scroll in dark, forced dark and at 820 px wide; and the three other
  clones' pages with no such group. Six more after check-it, five of which failed before its fixes: the
  detail of a root that got or lost the label after the full read, and the fold button under To do with
  "Dropped" not drawn. On the page before the change 16 of the 24 that could run failed; the 8 that held
  are the other clones' five and three that name no dropped root. Eight mutations of the new code, three
  of them of those fixes, each failed a check. Screenshots of the open card, the menu, forced dark and
  820 px were looked at. The harness is not committed.
- #45's page was checked in headless Edge over CDP at 1440×900 against the real binary, three
  registered clones and two local stand-in GraphQL servers, one holding its first answer 3 s
  (2026-11-24): the tabs in order with `app` chosen and written after `#`; the reading dot, then
  `2 left` and `1 left`; the failed dot with its reason and the failed repo's banner; a real mouse
  click switching tabs and the address; a reload and the back button keeping the tab; an unknown name
  after `#` changing nothing; a refresh reading the shown repo only; focus on a tab kept through a
  refresh's tab update; an `app` refresh that answers after a switch to `site` leaving `site` as it
  is; the tabs above the hero and the page not scrolling; and no tabs and no hash with `--snapshot`.
  Three mutations were each seen failing their check: no `gen` guard in `ask`, no `replaceState`, and
  the tab row rebuilt on every update. The stand-in answered a walk with the page shape, so a walked
  tree drew the stale note; the walk itself is #30's, unchanged here.
- #50's sub-families, zoom and relations were checked in headless Edge over CDP at 1440×900 with a
  stubbed `fetch` serving two repos of made-up items (2026-11-26): one with a family holding
  sub-families two levels deep, a finished sub-family, an in-family blocked-by pair, relations to
  another family and to an item not in the read, an HTML title, a family with no sub-family and a
  finished family with one, and a family whose sub-family holds a relation to itself beside a finished
  sub-family whose children relate; the other with the same numbers as the first. 30 checks: the sub rows,
  their order, indent and text, none for a flat family, the toggle hiding and showing them; a sub row
  zooming (path, ring, tree, relations box, highlight and `aria-current`), the path zooming out and
  back to the family, the root row clearing it, the tree's chip (its own button, not inside the link,
  none on a leaf); another family, a tab switch to a repo holding the same numbers, a search result
  inside the zoomed subtree and a go-to outside it clearing the zoom; a go-to inside the zoom marking
  and focusing the title when the target is the zoomed item, and unfolding the zoomed item's done
  children when it is finished (check-it's lens and bug reviews, 2026-11-26); a refresh keeping it and one
  that moved the item dropping it, also in the kept read's first frame with the walk held; the issue
  view's path; Enter on a sub row and a chip reached by Tab, Space on a path button, focus on the
  title after a chip; focus kept on a sub row, a chip and a path button through a refresh, on an
  issue-view relations row when the item answers, and the fallback landing on a row's link; the
  issue view's groups, counts and order shown while the item still loads, empty ones left out, no box
  for an item with none, an unknown target as plain text, `in #R` only for another family, a target
  in the same family opening its view and one elsewhere going to its tree; the family box's four
  groups, From, the pair in both groups and a Blocked by row's go-to; `blocks #N` on a tree row. 50
  mutations of the page each failed the check named for them, among them the two landing fixes
  turned off one at a time and the shared relation row, bar, `left` and title helpers each broken;
  one that dropped `in #R`'s test against the drawn item survived, since it differs only for a
  target missing from the walk but under the same root in the full read, which no fixture holds (the test predates #50), and one that compared the target with any zoomed item, not only the drawn family's, is equivalent, since item numbers are unique within a repo; two runs that lost the browser's port
  were run again. The page was opened from a file, so no CSP stood behind it; against the real
  binary serving `tests/fixtures/tracker.json` with its CSP, the two sub rows listed, one zoomed with
  its path, and a child's issue view showed `#1 › #2 ›`, with no console message. The harness is not committed: the repository runs no JavaScript (maintainer, #50).
- #48's search and issue view were checked in headless Edge 158 over CDP at 1440×900, with a stubbed
  `fetch` that can hold any answer, against a tree of five families (one of 44 items with a fold, a
  finished one, numbers 12, 120, 123 and 1200, an XSS title) and item answers that include a body
  holding a frontmatter block, a table, task lists, a `javascript:` link, relative links, GitLab's
  lazy image markup, `script`, `iframe`, `style`, `svg`, a form, `onerror`/`onclick` and an `id="vb"`
  (2026-11-25); the page was opened from a file, so no CSP stood behind the cleaner. 44 checks: the
  number and word orders, the marks and the path, no match, the arrows, Enter and Escape, a child, a
  folded item and a finished family reached, a root's title marked, the waiting box and its return on
  a tab switch, the search kept to the tab shown and rebuilt after a switch; every row's `›`, its
  hover colour, a row with no link as a button, "View issue" beside "Open in GitLab", Ctrl, Shift and
  middle clicks keeping the link; the loading state and focus on Back, the rendered body, the header
  block gone and a later one kept, a heading anchor leaving no empty link, nothing hostile left (no script ran, no element or attribute
  outside the list), links and images, Back with the scroll, folds and focus, "View issue" and focus,
  the failure, a snapshot's plain text, unrecorded comments, an answer after Back dropped, a refresh
  and a walk while the view is open, the "Show done items" switch under it, focus on "View issue"
  through a refresh, the relations box's go-to after it was split into `land`, and the view closed by
  another family, the same family, a search result and a tab switch, `?repo=` on the item call.
  48 mutations of the page each failed the check named for them (42, then 6 more after the review's
  fixes); four first survived, each a check
  whose state never occurred (the switch with every fold already open, a walk equal to the drawn tree,
  a tab switch between families of different numbers, Escape cleared by the input itself), and the
  checks were changed until each failed. Against the real binary serving the fixture snapshot with
  its CSP, a row opened the view and the search listed results with no console message. GitLab's
  markup for an uploaded image (`data-src` on a lazy `img` inside a link) was written from memory and
  not read from a real answer. The rendered query fits the real server's complexity cap
  ([reading-the-server](reading-the-server.md)).
- #47's box was checked in headless Edge over CDP at 1440×900 with a stubbed `fetch` serving ten
  families, one with relations from its root and two items, an XSS title among the targets, a
  finished family and folded done items (2026-11-24): the three groups and their labels, 5 rows and
  `4 more` of 9, `#S →` and `in #R`, the box under the head, the title rendered as text, no box on a
  family without relations, `N more` showing all and moving focus to the sixth row, focus on a box
  row kept through a redraw that changes the markup, a jump into a fold of the same family, a jump
  in the same family, the mark gone after 1.6 s, a jump into another family's fold with the list's
  highlight moved, a jump to a finished family's root turning "Finished families" on, and no mark
  left after selecting another family. Seven mutations were each seen failing their check: no switch
  turned on, no unfold, `data-j` and `data-g` dropped from `hold`, no fold at 5, no `#S →`, no focus
  on the target, and the mark kept after a family row is clicked. After the review, with a walk held
  400 ms: the target shown in the full read's first frame and still shown when the walk returns it
  closed, and focus kept on the title when the walk renames the root; each seen failing with
  `reveal` left out of `draw`, then of `choose`, and with the title dropped from `hold`. The reduced-motion rule was read,
  not run: the box adds no transition or animation.
- #51's two axes were checked in headless Edge over CDP at 1440×900 with a stubbed `fetch` serving
  three repos of made-up roots (2026-11-30): singles and families in both states, a closed root with an
  open child, an open root whose children are all closed, a finished root with no `closed_at` numbered
  above the dated ones, a finished and an unfinished sub-family, a relation into a finished family, an
  HTML title, a repo of two singles and an empty one. 35 checks: no "Finished families" switch; the
  defaults, counts, roving `tabIndex` and order words; each radio's accessible name, label and count
  apart ("To do 6", read from Chromium's accessibility tree; it read "To do6" before #51's check); both orders, the root with no date last and
  counted; the closing date on a row; sub-families per state; each of the six views; the arrows, their
  wrap, Home, End, Space and one Tab stop per group; a refresh keeping the choice and focus on a radio;
  a tab switch keeping the choice; both empty lines; a search result into a finished family switching
  to Finished · All, one into a to-do single keeping Single, and one under a finished family; a
  relations go-to; no transition under reduced motion; the checked radio's colours in dark; no page
  scroll. 18 mutations of the new code each failed the checks named for them. Against the real binary
  serving two real self-hosted trackers with its CSP (2026-12-01), each of the six views listed exactly
  the roots its rule picks, in its order, under the count its button showed, with no console message,
  and a screenshot of each was looked at. Enter on a radio was not checked: CDP's key event did not
  activate the button, and the radio pattern does not ask for it. The harness is not committed.
- #53 was checked in headless Edge 158 over CDP at 1440×900 against the real binary serving
  `--snapshot` over the test fixture for the radios and the switch, and with `/api/repos` stubbed in the page
  (three repos: ready, ready or reading, failed) for the tabs (2026-12-02): with forced colours emulated
  (`Emulation.setEmulatedMedia`), the computed colours and border of a chosen and an unchosen radio, tab and
  switch track and knob, on and off, and a screenshot of each, in the dark and the light forced palette; the
  chosen failed tab's dot; keyboard focus on the chosen radio keeping its focus ring; every button's,
  radio's and switch's accessible name from `Accessibility.getFullAXTree`; and, with forced colours off, the
  computed styles of the same controls, which match 2bdeea6's. On 2bdeea6 the chosen state and kind radio,
  the chosen repo tab and its border computed the same colours as the others, and the "Show done items"
  switch drew neither track nor knob, on or off; the first fix without `forced-color-adjust: none` showed
  the chosen radio's and tab's text as a blank box. The harness is not committed.
- #53's follow-up was checked the same way (2026-12-02), against the real binary serving `--snapshot`
  over a copy of the test fixture whose #4 names an open blocker, so a blocked mark is drawn, and with
  `/api/repos` stubbed for the tabs: in the light and the dark forced palette, the computed styles and a
  screenshot of the selected family row and its highlight, the chosen and an unchosen search result, the
  search matches, the open, blocked and done marks with their `::after`, the progress bars, an unchosen
  and a chosen tab's reading and failed dot, and the go-to target after a mouse click on a relations row
  (not `:focus-visible`) and after Enter in the search box (`:focus-visible`); keyboard focus on the
  selected row keeping its focus ring apart from the highlight; every button's, image's, radio's,
  option's and link's accessible name; and, with forced colours off, the computed styles of the same
  elements, which match 90297cf's. On 90297cf the highlight and the chosen result computed their
  container's background, the blocked bar `Canvas`, so the mark read as open, the progress bar's track
  and fill `Canvas`, an unchosen tab's dots `Canvas`, the go-to target after a mouse go-to `Canvas` at
  16% with no outline, and a search match black on `Mark` at 22% alpha; a chosen tab's reading and failed
  dots were the same disc. The done mark kept its check, and the detail's progress ring kept its two
  strokes, since Edge does not force `stroke`. The chosen result's outline and the border with shrunk
  padding it replaced gave byte-identical screenshots, light and dark. The harness is not committed.
- Under forced colours, the hover backgrounds (`.fold:hover`, `.node[data-n]:hover`, `.seg button:hover`,
  `button.rel:hover`, `.more:hover`, `.crumb button:hover`, `.zchip:hover`) and the `.tab:hover` and
  `.refresh:hover` shadows are forced away like any author colour; not measured (read from the CSS by
  #53's follow-up's lens review, 2026-12-02). Whether hover is a state the forced-colours rule owes is
  the maintainer's.
- Two `/api/families` chains can run at once: a refresh clicked before the page's first `/api/families` answers is accepted, and when the server is still reading both answers are `reading` and each schedules its own `loadFamilies`. The second `ready` turns "Up to date" back to "Refresh" and paints again, which reads the selected family's tree once more. Shown in a harness that holds answers (#30's review, 2026-11-23); the window is the first request's round trip, a few ms on localhost. Present since the page landed; closing it (the first `loadFamilies` marking the button busy) was left open by the maintainer (2026-11-23).
- That `App::start` marks the read before its thread runs is not tested: the race it closes needs
  the thread scheduled late, which a test cannot arrange without a seam (2026-11-23).
- The page's behaviour (selection, folds, refresh states, escaping, what each act animates) has no test in the repository; it was checked with throwaway Node harnesses, in headless Edge over CDP, and by reading (2026-11-19; the motion again 2026-11-20). The ordering of tree reads, the fallback and the flash timer (#30) were checked in headless Edge with a harness that replaces `fetch`, holds every answer and releases them in a chosen order (2026-11-23). The layout (#38) was checked in headless Edge over CDP at 1440×900 with a stubbed `fetch` serving 150 families and an 86-item family: the page does not scroll in the ready, reading, failed, failed-with-a-kept-read and empty states; the 100th family shows the top of its detail; scrolling the long detail to its end leaves the list in place; a row reached by Tab and one left selected by a refresh or the toggle is inside the list; a resize leaves the list's scroll; `color-scheme` is declared; the detail's ghost keeps the old height; a refresh keeps the detail's scroll for the same family and starts another at its top; #31's focus and the reduced-motion rule hold (2026-11-23). #41 was checked in headless Edge at 1440×900 with a stubbed `fetch` serving families that include an item with 12 labels and a 149-character title and an XSS title, label and `javascript:` URL: the order, the marks, `N left`, the clamp, the `+k` chip, no overflow in the list or the detail, the folds and where they sit, unfolding in place with focus moved, the folds kept through a walk drawn in place and a refresh and reset by a new selection, both switches, and no filter bar with and without `[[badges]]`; each of those checks was seen failing, on the page before #41 or under a mutation of the code it covers (2026-11-23). The reduced-motion rule was read, not run: the new rows add no transition. #37 was checked in headless Edge at 1440×900 with a stubbed `fetch` that holds every answer: a family row, a tree link, a fold row and "Open in GitLab" keep focus through a refresh, a tree link and "Open in GitLab" through a walked tree drawn in place, the three fallbacks, the top bar's focus and no focus left alone, the unfold rule, Tab after a refresh going on from the kept row, the detail's scroll kept, and a row far down the list shown in it; each was seen failing on the page before #37 or under one of eleven mutations of the new code (2026-11-24). A detail that took focus as a fallback and then scrolls is a Tab stop again (#37's review): Tab from the last family row reaches it, and goes to the body when `tabIndex` -1 is left on it. #43 was checked in headless Edge 158 over CDP at 1440×900 with a stubbed `fetch` that answers from a family list the harness swaps (2026-12-02): the issue's three steps ending on the selected family's row, also after two empty refreshes; "Open in GitLab" and a tree row coming back to focus after a refresh, and after a walk drawn in place; other rows coming back landing on the row at the old position; a second fallback on the kept detail deciding from its own element; a container the reader clicked while the fallback held keeping focus, list and detail; Back with its row gone left on the detail (since changed, below); and #37's paths (a family row and a tree link kept, a family row gone, a tree row gone with rows left, the family gone, the top bar and no focus left alone, no `tabindex` left on the detail); a fallback repeated on the kept detail adding no second blur or pointerdown listener. Eight checks failed on the page before #43 or before its review's fix, and seven mutations of the new code each failed the checks named for them. Back's fallback (a follow-up of #43) was checked the same way (2026-12-02): Back with its row gone landing on the detail marked for that row; a refresh that brings the row back putting focus on it; one still without it, and one that drops the family, leaving focus on the detail; Tab and a pointer press dropping the mark; Back from the head and Back with its row drawn left unmarked; and #37's and #43's paths for a tree link kept, a tree row gone with rows left and a family row kept. Four checks failed on 2e62063, and mutations of the new lines each failed the checks named for them; a tree position on its own changed nothing, since the positional branch also needs the family the spot no longer carries, and a position with the family failed the check that Back stays on the detail. Headless Edge fires no focus or blur event unless CDP's `Emulation.setFocusEmulationEnabled` is on; without it the detail kept `tabindex` -1 after focus left it, which reads as a leak the page does not have. #57's order was checked with a Node harness that runs `common.js` and `list.js` over stubbed roots (a family 96% done, two at 50%, two at 0%, singles, finished roots with and without `closed_at`): every state and kind gave the decided order and words, and `list.js` before #57 gave the old ones; and in headless Edge over CDP against `serve --snapshot tests/fixtures/tracker.json`, clicking each state and kind and reading the rows and `#order` (2026-12-02). #55's move of the writes into `state.js` was checked in headless Edge 159 over CDP by playing the same acts on the page before and after it and comparing the DOM, focus, scroll and state after each: 12,000 seeded random acts and 18 named scenes with a stubbed `fetch` that holds every answer, and 28 real clicks and keys against `serve --snapshot` (2026-12-22). `itemRequest` was left out of the compared state, since a switch now always raises it; that a late answer is not drawn was checked on the page. 27 of 29 mutations of the new code were seen as a difference. The other two change nothing the page shows today: a fallback marked again on the same element, checked by calling `standIn` twice, and a chosen search result that leaves the results in place, which the search box losing focus empties anyway. #56 was checked in Chrome 159 over CDP against `serve --snapshot` on the test fixture, with the snapshot emptied and filled again (2026-12-28): 43 scenes in headless Chrome, where another browser tab was brought to the front in place of a window switch, and 29 of them with a real window switch, another program's window and the page brought to the front in turn. They cover the list and the detail as the fallback, Back with its row gone, a container the reader pressed, focus moved elsewhere in the page, refreshes by the button and automatic ones, before the switch and while the window is away, and a title focused by an act. 25 of the 43 failed on the page before #56, and so did the three run there with the real switch. Of six mutations of the new code five failed scenes; the sixth, `settlePage` deciding again whenever focus is on the list, changes nothing, since a list the reader pressed is its own counterpart. Its follow-up, the list scrolled to a row focused from a fallback and focus kept on a list emptied while scrolled down, was checked the same way the same day with 60 families added: 55 scenes headless, then the 31 with a window switch once with a real one, on the code as committed, with none failing. Of the 12 new scenes four failed without the change; three mutations of the new condition each failed scenes; and settling the highlight before focus changed the DOM, the highlight, the scrolls and focus after 123 reads only in the two scenes it is for. A list with version groups was not run. The `tabIndex` lent to every fallback (`standIn`) came after that and was checked headless only, 68 scenes with none failing (2026-12-28): the run with a real window switch was stopped before it finished, so the real switch was not measured on that code. `chrome-headless-shell` fires no blur when focus emulation is turned off, and headless Chrome none when another window is activated. The harness is not committed. The repository runs no JavaScript.
- `missing` counts every root `tree` draws but the dropped ones on the version axis badge (#61), a closed item whose parent is absent included, while `roots` does not count that one; and a snapshot saved before labels were kept reads every label list as `[]`, so every closed root shows `missing` ([not-recorded-is-not-none](not-recorded-is-not-none.md)). Open for the maintainer (2026-11-19).
