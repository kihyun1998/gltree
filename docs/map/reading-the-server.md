# Reading the server

## What it is
How gltree reaches a GitLab tracker and talks to it: the project from the clone's `origin`, the
token and CA from the user's glab login, TLS that accepts a self-hosted server's self-signed sheet,
and the GitLab adapter behind the tracker port — its GraphQL reads, REST writes and their limits.

## Governing decisions
**None.** The TLS choices below are the maintainer's calls on issues (#9, #10), not decision
records. [ADR-0001](../adr/0001-the-child-records-its-parent-and-links-are-the-way-down.md) decides
the walk this adapter serves, not the adapter.

## Design model
- **The port** (`Tracker`): `all_items`, `item_with_comments`, `item_rendered`, `level`, `create_item`,
  `add_link`, `set_desc`, `remove_link`. `GitLab`, `SnapshotFile` (read only) and `FakeTracker`
  implement it; `item_rendered` has a default, `item_with_comments`, which only `GitLab` replaces.
- **The rendered read** (#48, `read_item` with `Html::With`, for `serve`'s `/api/item/N`) is
  `item_with_comments`' query with `descriptionHtml` beside `description` and `bodyHtml` beside each
  comment's `body`, on its first page and every comment page after it (`Html::field`, `item_query`,
  `comments_query`); `brief` and `parse_comments` read either field wherever an answer carries
  it, into `Item::desc_html` and `Comment::body_html`. Every other query asks for neither, so
  `show`, `snapshot` and the full read pay nothing for the HTML. Both fields came back from a
  self-hosted GitLab when the conductor asked for them, and `GET /api/item/N` on this build answered
  200 there for three items with `body_html` and every comment's `body_html`, so the whole rendered
  query, labels and a page of 100 comments included, fits that server's complexity cap of 250
  (conductor, measured, 2026-11-25).
- **Project and host** from `git remote get-url origin` of the clone gltree runs in, or, for `serve`
  with repos registered, of each registered clone (`server_in`, #45): `https://[user@]host[:port]/path[.git]`,
  `ssh://user@host[:port]/path[.git]`, `user@host:path[.git]` (`Remote::parse`). The host is
  `host[:port]` (`Remote::host`): an https or http port is kept, since the API answers on it, and an
  ssh one is dropped, since it is SSH's own (#67, as glab 1.141.0 does, *Reference behaviour*). That one
  value is the `hosts` key looked up, the host trust is compared by, and the API address
  `<api_protocol>://host[:port]`, unless `api_host` replaces it. `api_protocol` is https where the entry
  names none, for an http `origin` too. An `origin` that names a port, `:443` written out included,
  finds only the entry listed with it: one listed without it is passed over even when its `api_host`
  names that port, a config gltree read before #67 (both run 2026-12-23).
- **Login** from glab's config, in glab's own search order: `GLAB_CONFIG_DIR/config.yml` alone when set,
  else `glab-cli/config.yml` under `~/.config`, then under `XDG_CONFIG_HOME` (else `~/.config`,
  `%LOCALAPPDATA%` on Windows, `~/Library/Application Support` on macOS), then under each
  `XDG_CONFIG_DIRS` entry (else `/etc/xdg`; `%ProgramData%` then `%APPDATA%` on Windows;
  `~/Library/Preferences`, `/Library/Application Support`, `/Library/Preferences`, `~/.config` on
  macOS), a file named twice searched once (#33). In both variables a path that is not absolute is
  dropped and the default used where none is left, and a leading `~` or `$HOME` (`%USERPROFILE%` on
  Windows) is the home folder (`from_home`). From `hosts.<host>`:
  `token`, `ca_cert`, `api_host`, `api_protocol`; an entry without a `token` has it asked of glab
  (*The token glab keeps elsewhere*, below). `GLTREE_CA_CERT` overrides `ca_cert` for every host,
  and `GITLAB_TOKEN` overrides `token` for a trusted host only (next bullet). The entry is the one whose
  key is the host as `origin` spells it, else the first that differs only in letter case
  (`GlabConfig::entry`), so a token sent because a host is listed goes to that entry's `api_host` with
  its `ca_cert`. glab 1.141.0 lowercases the remote's host (`NewWithHost`, `internal/glrepo/repo.go`,
  raw, read 2026-12-23) and matches the key exactly, so a key written in capitals is found here and not
  there (the maintainer's call, 2026-12-23, #66).
  The first candidate that is there is read; one that is not there (`NotFound`) moves on to the next,
  and one that is there and cannot be read (a directory, no permission) fails naming its path, as
  `RepoConfig::of_clone` treats only `NotFound` as absent (#29). A system-wide candidate
  (`GlabConfigPaths::shared_files`) that cannot be reached at all, its folder closed to the user or a
  regular file, moves on too, as glab does: else a folder the user does not manage would stop a login
  that works without it (the maintainer's call, 2026-12-23). A place that is also the user's own is
  searched as the user's. gltree stops on a candidate that fails even with `GITLAB_TOKEN` set,
  since the config may hold the host's `ca_cert`, `api_host` and `api_protocol`. The bytes are read as
  the encoding their byte order mark names, UTF-16LE, UTF-16BE or UTF-8, and as UTF-8 with no mark
  (`utf8`); what is not text in that encoding, or not YAML, is a malformed config.
  Source: `glab_config_paths`, `read_glab_config`, `utf8`, `login`.
- **`GITLAB_TOKEN` goes only to a host the user named to glab** (the maintainer's call on #66,
  2026-12-23, reopening #45's): the default host, which is `GITLAB_HOST`, else `GITLAB_URI`, else
  `GL_HOST`, else the config's top-level `host`, else `gitlab.com`, an empty one counting as unset; or a
  key of the config's `hosts`, one that holds no token (`use_keyring`) included. `origin` names the
  host, and a clone can come from anyone: sent to every host, the variable reached a local server a
  clone's `origin` named (run 2026-12-23, #66). Any other host fails before a request, the message
  naming the host, the default host, and `GITLAB_HOST=<host>` or `glab auth login --hostname <host>`;
  it never falls back to a config token, since every `hosts` key is trusted. In `serve` that fails the
  repo's tab only. With no variable and no token, the message names `GITLAB_HOST` beside
  `GITLAB_TOKEN` where the host is not trusted.
  Hosts compare in lower case, without a scheme or a path and with the port (`trusted_host_key`), so a GitLab
  on another port is named with it: `GITLAB_HOST=gitlab.example.com:8443` (the maintainer's call on #67,
  2026-12-23, reversing #66's "without the port", which held only while `Remote::parse` dropped it).
  Not read: `GITLAB_REPO`, since gltree takes the project from `origin` only, and `CI_SERVER_FQDN`,
  which glab reads only under `GLAB_ENABLE_CI_AUTOLOGIN`; a CI job sets `GITLAB_HOST: $CI_SERVER_FQDN`.
  Not chosen: trusting the hosts of repos registered with `serve add`, since the list stores no host
  and `origin` is read again on every run.
  Source: `GlabConfig::default_host`, `GlabConfig::trusts`, `GlabConfig::token`, `trusted_host_key`.
- **The token glab keeps elsewhere** (#71): where `GITLAB_TOKEN` is unset, the config lists the host
  (`GlabConfig::entry`) and the entry holds no `token`, gltree runs
  `glab auth credential-helper --repo https://<host>/<path>` and takes the token from its JSON answer.
  The entry's `use_keyring` is not looked at, since glab looks in the keyring without it too
  (`GetWithSource`). The maintainer's call (2026-12-28), over `glab config get token`, which never
  renews an OAuth login, `glab auth git-credential get`, which has nothing more than this one, and
  reading the keyring directly, which would tie gltree to glab's entry names.
  - `--repo` names the host; without it glab takes the host of the folder it runs in, else its default.
    glab runs in the clone being read, since for a host it holds no token for it takes the `token` of
    that folder's `.git/glab-cli/config.yml`, which names no host: run elsewhere, `serve` could send
    one clone's token to another's server. `GLAB_CONFIG_DIR` is handed over as an absolute path, so
    glab reads the config gltree read.
  - glab reads the token variables before the stored login, so `GITLAB_TOKEN`, `GITLAB_ACCESS_TOKEN`,
    `OAUTH_TOKEN`, `JOB_TOKEN`, `OAUTH2_REFRESH_TOKEN` and `GLAB_IS_OAUTH2` are taken out of its
    environment; `JOB_TOKEN` and `OAUTH2_REFRESH_TOKEN` are names glab makes from a key that lists none
    (`schemaEnvVars`, `internal/config/config_mapping.go`). Its update check,
    its "What's new" notice, which it shows once and then records in its config, and its telemetry are
    turned off. glab asks no question, since its output is not a terminal (`PromptEnabled`).
  - The answer's `type` decides, not the exit status: glab exits 0 on an error it answers. Only the
    first JSON value of the output is read. An answer gltree cannot read is reported without quoting
    it, since it may hold the token; a glab older than 1.85.0 prints its help there and exits 0.
  - The token is refused where the answer's `instance_url` is not the address gltree calls, compared
    without letter case or a last slash, and where it is a CI job token, since gltree sends `Bearer`.
  - One glab runs at a time in a gltree process, since an OAuth refresh token is spent on first use and
    `serve` reads every repo at once. A glab that has not ended in 30 seconds is stopped; the limit is
    that long because stopping glab in the middle of a renewal can lose the user's login. The limit
    counts from the start of each glab, so repos waiting on a glab that hangs fail one after another:
    three took 30, 60 and 90 seconds (stand-in glab, measured 2026-12-28).
  - It costs one start of glab per login, and `serve` logs in for each read.

  Source: `glab::credential`, `glab::token_in`, `GlabConfig::stored_token`.
- **The config's permissions**, off Windows, follow glab 1.141.0's rule (the maintainer's call on #33,
  2026-12-23, over glab 1.97.0's 600 for every file and over not checking): a file in the `glab-cli`
  directory of an `XDG_CONFIG_DIRS` entry or default must not be writable by group or others, and any
  other must be exactly 600. The directory is compared with symbolic links resolved, so a
  `GLAB_CONFIG_DIR` that is a system-wide directory takes its rule, and `~/.config/glab-cli` is always
  the user's own, since macOS lists `~/.config` among the system-wide directories. A refusal fails
  naming the file and does not move on to the next candidate, as a file that cannot be read does (#29).
  Source: `GlabConfigPaths::check`, `GlabConfigPaths::is_shared`.
- **Reads** are GraphQL. `level` writes the item numbers into the query text (`iids:["3","12"]`)
  rather than passing them as an array variable, since glab-style array variables do not survive
  every client (`level_query`; moved here from a code comment, #52), at
  most `LEVEL_BATCH` = 100 per request with `linkedItems(first:100)` each; an overflow of linked items
  is an error, since a short tree would look complete. It asks `webUrl`, `closedAt` and labels for each item and
  each linked item, so a walked tree carries them as a snapshot's does (#26; `closedAt` #51); `brief` reads all three, for
  `level`, `all_items` and the one-item reads alike. `level` is one query for every caller: the walk, `live_tree`'s
  blockers, and `new`, `edit`, `move` and `sync`, so its cost and its failures are theirs too.
  `all_items` pages 100 at a time with links, labels, type, `closedAt` and `webUrl`. Comments have
  reads of their own ([keeping-a-snapshot](keeping-a-snapshot.md)).
- **Labels** are asked as one page, `labels(first:100){pageInfo{hasNextPage} nodes{title}}`, in every
  query that reads them (`LABELS_FRAGMENT`: `level_query` for each item and each linked item,
  `page_query`, `page_query_with_comments`, `item_query`). An item whose labels say
  `hasNextPage` fails the read naming it, checked in `brief`, which every one of them reaches: a short
  label list would show a decided root as `missing` in `serve`'s badges (#28). They are not paged to
  the end: failing loudly is the maintainer's call (maintainer, 2026-11-20). So one item over 100
  labels stops every command that reads it, a write through `level` and `check` included (reading,
  2026-11-20). 100 follows `linkedItems(first:100)`, the precedent for a
  connection that is read whole or not at all; the server's default page size for this connection,
  used when `first` is left out, is not verified.
- **Writes** are REST under `api/v4/projects/<url-encoded path>`: `POST issues`, `PUT issues/:iid`,
  `POST issues/:a/links` with `relates_to` (409, already linked, is success), and for an unlink the
  link id from `GET issues/:a/links` then `DELETE` (no link is success). A create is refused by its
  status, never by whether the body carries an `iid`; a 2xx body without one is a malformed answer
  (`created`, `linked`, `link_id`).
- **Errors** the server returns — GraphQL `errors` (complexity, rate limit), a non-2xx status — are
  `Error::Server`; a 2xx answer gltree cannot read is `Error::Malformed` naming the server's answer;
  every error exits 2. ureq's body size limit is lifted, since a level of 100 items
  with their linked bodies can be large (`call`; commit 2bcb3f2, 2026-10-21).
- **TLS with a configured CA, off macOS: native-tls.** A self-hosted server's certificate can be one
  self-signed sheet marked `CA:TRUE`; rustls/webpki refuse a CA certificate as the server's own
  (`CaUsedAsEndEntity`), while the OS verifiers accept a trusted self-signed sheet. A wrong CA is
  refused ("untrusted root"), measured on Windows (commit 2bcb3f2, 2026-10-21). Without a configured
  CA, ureq's default rustls with the WebPki roots (commit 9e25da8, 2026-10-22).
- **TLS with a configured CA, on macOS: gltree's pinned verifier** (`src/adapters/gitlab/macos_tls.rs`). macOS
  native-tls is Security.framework, which refuses a server certificate whose validity exceeds Apple's
  825-day maximum, and a self-hosted CE's sheet is routinely a decade long — measured (#9). The
  verifier trusts only the configured CA: the presented leaf must be byte-identical to one of its
  certificates, and the host name, the certificate's own validity window and the handshake signatures
  are still checked; only the maximum-span policy is dropped. The maintainer's call on #10,
  reversible, chosen over re-issuing the server certificate with a ≤398-day span (commit 9e25da8,
  2026-10-22). Verified live on macOS against the server native-tls refused (same commit).
  A CA file with no PEM certificate fails while the agent is built, not at the first handshake
  (`parse_ca_ders`). The host is compared with the certificate's SAN dNSNames, and with its subject CN
  only where it has no dNSName: names listed there that do not match are a refusal (`host_matches`). A
  name compares without regard to letter case, and a leading `*.` stands for exactly one label
  (`dns_matches`). `PinnedConnector` repeats ureq's own rustls connector in small, because ureq 3.4.2
  takes no verifier: its `RustlsConnector` builds the `ClientConfig` from `TlsConfig`, whose only
  settings for how a server is verified are the roots and turning it off (`build_config` in ureq's
  `src/tls/rustls.rs`, raw, read 2026-12-23).
- **Linux musl targets** build OpenSSL in (ureq's `vendored` feature), so they reach the same servers
  (commit e5fe873, 2026-10-22).

## Code
- `src/tracker/mod.rs — Tracker, Error, Linked, Created, level_of`
- `src/tracker/fake.rs — FakeTracker`
- `src/adapters/gitlab/remote.rs — Remote::parse, Remote::of_clone`
- `src/adapters/gitlab/login.rs — Login, TOKEN_ENV, CA_ENV, GlabConfigPaths, glab_config_paths, read_glab_config, utf8, GlabConfig::default_host, GlabConfig::trusts, GlabConfig::entry, GlabConfig::token, GlabConfig::stored_token, AskGlab, trusted_host_key, login`
- `src/adapters/gitlab/glab.rs — credential, answer_within, token_in`
- `src/adapters/gitlab/mod.rs — GitLab::new, GitLab::graphql, GitLab::rest, GitLab::call, Tracker for GitLab, LEVEL_BATCH, encode_path`
- `src/adapters/gitlab/query.rs — level_query, page_query`
- `src/adapters/gitlab/read.rs — read_items, read_level, read_item, read_items_with_comments`
- `src/adapters/gitlab/answer.rs — parse_level, parse_page, next_cursor, brief, answer, created, linked, link_id`
- `src/adapters/gitlab/macos_tls.rs — agent, parse_ca_ders, PinnedVerifier, check_name_and_validity, host_matches, PinnedConnector, PinnedTlsTransport`
- `src/cli/sources.rs — server, server_in, source`
- `Cargo.toml — ureq features, the macOS-only rustls and x509-parser dependencies`

## Reference behaviour
- glab's config format and `ca_cert` handling: its source tree, gitlab.com/gitlab-org/cli — raw,
  binding (thegraph build, [docs/agents/thegraph.md](../agents/thegraph.md)).
- glab reads its config before any command and exits 1 when it cannot: `cmd/glab/main.go` calls
  `config.Init()` first, which creates `ConfigDir()` with `os.MkdirAll`; `SearchConfigFile`
  (`internal/config/config_file.go`) takes `GLAB_CONFIG_DIR/config.yml` alone when set, else the first
  that exists of the legacy `~/.config/glab-cli/config.yml` and adrg/xdg's search (`XDG_CONFIG_HOME`,
  then `XDG_CONFIG_DIRS`), "exists" being `os.Stat` succeeding (on Windows `Lstat`, following a link);
  `parseConfig` returns every read error but not-exist. `GITLAB_TOKEN` is looked at only after that
  (`envValueForHost` under `GetWithSource`), so glab fails with the token set too (gitlab-org/cli
  v1.141.0, commit 891223a4, raw, read 2026-12-23). gltree matches it for a config that is not there,
  for one that is there and cannot be read, and with `GITLAB_TOKEN` set. Reading past an unreadable
  config drops the `ca_cert`, `api_host` and `api_protocol` it holds, and sent the token to the
  remote's host (run on the binary before #29's third follow-up, 2026-11-20). Where it differs is under
  *Known holes*.
- `glab auth credential-helper`: `internal/commands/auth/credentialhelper/credentialhelper.go` (added in
  v1.85.0: absent from v1.84.0's `auth.go`; v1.123.0 and v1.141.0 raw, read 2026-12-28). It is hidden
  from glab's help; v1.141.0's own text tells callers to read `type`, not the exit status. An error's
  `code` is in v1.141.0 and not in v1.123.0, so gltree prints `message`. The variables come from
  `internal/config/schema.go`, the token kinds (`pat`, `oauth2`, `job-token`) from
  `internal/api/credential.go`, and the renewal from `internal/oauth2/token_source.go` (v1.123.0).
- Which hosts get the variable: `IsTrustedHost`, `trustedHostKey` and `envValueForHost` in
  `internal/config/config.go`, the variables' order in `internal/config/schema.go` (same tag, raw, read
  2026-12-23, not run). glab also trusts the host of `GITLAB_REPO`; gltree does
  not (*Design model*). glab 1.97.0 has no such check, but its remote resolver
  (`internal/cmdutils/remote_resolver.go`) refuses a remote on a host it does not know: with an empty
  config and a token set, `glab issue list` sent nothing to a local server `origin` named (run
  2026-12-23, #66).
- How the port is kept: `git.ParseURL` (`internal/git/url.go`) cuts it from an ssh URL only;
  `TrimSubfolder` (`internal/glrepo/repo.go`) looks the config up under `u.Host`, the port included;
  `APIEndpoint` (`internal/glinstance/host.go`) puts the host, port included, into the address;
  `trustedHostKey` compares `host[:port]`, and the remote resolver skips a remote whose `host:port` is
  no `hosts` key (same tag, raw, read 2026-12-23, not run).
- The permission rule: `ParseConfigFile` and `isSharedConfigDir` in the same file, `HasSecurePerms` and
  `HasSafeSharedPerms` in `internal/config/perms.go`, which let every file through on Windows (same
  tag, same reading).
- The XDG directories: adrg/xdg v0.5.3, the version that tag's `go.mod` names: `paths_unix.go`,
  `paths_windows.go`, `paths_darwin.go`, and `EnvPath`, `EnvPathList` and `ExpandHome` in
  `internal/pathutil` (raw, read 2026-12-23). A Go program built on it printed the Windows defaults and
  dropped a relative entry as `glab_config_paths` does (run 2026-12-23); the macOS defaults are read,
  not run.
- The encodings: `yaml_parser_determine_encoding` and `yaml_parser_update_buffer` in `readerc.go` of
  go.yaml.in/yaml/v3 v3.0.6, the version that `go.mod` names (raw, read 2026-12-23). Run on both UTF-16
  marks and a UTF-8 one it read each; it refused UTF-16 cut inside a character, half a surrogate pair,
  and UTF-16 with no mark (run 2026-12-23).
- GitLab CE GraphQL and REST: the GitLab docs — summarized, binding; what rests on them needs
  confirming against a server (same build). Its source tree, gitlab.com/gitlab-org/gitlab — raw,
  binding (same build).
- The issue search API is rate-limited ("requested with the search argument too many times") and
  matches text anywhere in a body; the walk does not use it
  ([ADR-0001](../adr/0001-the-child-records-its-parent-and-links-are-the-way-down.md)).
- `WorkItemWidgetLabels.labels` is a `LabelConnection` taking `before`, `after`, `first`, `last`: the
  GitLab GraphQL reference (`doc/api/graphql/reference/objects.md`, gitlab-org/gitlab master, raw,
  read 2026-11-20); the self-hosted server's own version was not read.
- The GraphQL complexity cap on a self-hosted CE is 250; the level query with 100 items fits
  (commit 2bcb3f2, 2026-10-21). With `webUrl` and labels added for each item and each linked item,
  the same 100 × 100 query was accepted by a self-hosted CE, and the root it read came back with its
  `url`, `labels` and `extra` filled (one read-only run, 2026-11-19). With labels asked a page of 100
  and `hasNextPage` (#28), `tree --all`, `tree N` over a 54-item family, `show`, `snapshot` and
  `check` all read without a complexity error, and no item there held more than 12 labels (one
  read-only run, 2026-11-20). With `closedAt` added for each item and each linked item (#51), the walk
  of six finished families on two self-hosted servers was accepted; the query's text differs from one
  walk to the next only in the numbers written in, so its complexity does not grow with the batch
  (read-only runs, 2026-12-01).

## Cross-cutting invariants
- [Not recorded is not none](not-recorded-is-not-none.md) — `parse_page` records links, `brief` and `read_item` leave them `None`.
- [A paged read is whole or fails](a-paged-read-is-whole-or-fails.md) — every connection gltree asks is followed to its end or fails naming the item.
- [An error names what it read](an-error-names-what-it-read.md) — an unreadable or broken glab config, a missing token, a CA certificate, git's `origin` remote, the tracker and an answer gltree cannot read each say which; an answer is called refused only on GraphQL `errors` or a non-2xx status.
- [A test's folder goes with the test](a-tests-folder-goes-with-the-test.md) — the tests of the glab config, the CA certificate and `origin`.

## Blast radius
- [drawing-a-tree](drawing-a-tree.md) — the walk assumes `level` returns every linked item or fails; a silently short page draws a short tree as complete.
- [checking-the-tracker](checking-the-tracker.md) — `unlinked` and `stray-link` assume `all_items` records every link.
- [listing-roots](listing-roots.md) — `--label` and `--without-label` assume an item's labels are all of them; a short list would let a registered root through `--without-label`.
- [serving-the-viewer](serving-the-viewer.md) — the badges assume an item's labels are all of them; `brief` fails rather than return a first page alone.
- [writing-the-tree](writing-the-tree.md) — the write steps assume 409 means linked and a missing link on unlink is success, so a rerun is safe.
- [keeping-a-snapshot](keeping-a-snapshot.md) — the snapshot is `Item` as this adapter fills it; a field read here and not saved is lost to every `--snapshot` reader.

## Known holes / open
- glab lowercases the host of `--repo` and matches the `hosts` key exactly (`normalizeHostname`,
  `internal/glrepo/repo.go`), so a key written in capitals, which gltree finds, gets "not
  authenticated" from glab; v1.123.0 also drops a leading `www.` (read in glab's source, not run).
- An OAuth token kept in the config file itself is used as it stands and is not renewed (#71).
- Asking glab was not run on Windows or Linux, nor with a locked keyring, nor with an OAuth login that
  has run out; the tests that run a stand-in glab are Unix only.
- No test holds the limit on a glab that hangs at 30 seconds, nor runs gltree itself against such a glab:
  giving up on one, and the message, are tested on `answer_within` with a limit of one second.
- The hosts glab's config lists share the one `GITLAB_TOKEN`: a `serve` showing registered repos on
  several of them sends it to each, as glab 1.141.0 does (accepted, #66).
- glab's `ssh_host` and SSH aliases are not read, so an `origin` on a host name that serves SSH only is
  taken as the API's host, and the messages advise `GITLAB_HOST` with that name (#66).
- An ssh `origin` says nothing of the port the API answers on, so it is read at 443 unless the `hosts`
  entry of the host without a port sets `api_host: <host>:<port>` (#67; the `api_host` route run 2026-12-23).
- A candidate of the user's own that cannot be reached for a reason other than not existing: on Unix
  (`NotADirectory`, `PermissionDenied`) gltree fails naming it; on Windows a regular file in the path
  is `ERROR_PATH_NOT_FOUND`, read as `NotFound`, so gltree moves on. glab's search skips a candidate
  `os.Stat` cannot find, but `Init`'s `MkdirAll` fails first when the candidate's directory is its
  `ConfigDir()`: glab 1.141.0 exits 1 on an `XDG_CONFIG_HOME` folder closed to the user (run on Linux,
  2026-12-23). A legacy directory closed to the user, which glab's search passes over, stops gltree
  (read in glab's source; not run).
- On Windows a config in `%ProgramData%\glab-cli`, a folder any account on the machine can create, is
  read with no check of who wrote it, and its `api_host` decides where `GITLAB_TOKEN` is sent. It
  takes a user with no glab config of their own who sets `GITLAB_TOKEN`, on a machine shared with a
  hostile account. Accepted as glab's own behaviour: it reads the same place and checks no permissions
  on Windows (`internal/config/perms.go`; the maintainer's call, 2026-12-23). Shown with `ProgramData`
  pointed at a test folder: the server its `api_host` named received the token (run 2026-12-23).
- On Windows glab asks the system for its known folders and falls back to the environment
  (`KnownFolder` in adrg/xdg's `pathutil_windows.go`); gltree reads `LOCALAPPDATA`, `ProgramData` and
  `APPDATA` only, so a process whose environment lacks or changes them searches elsewhere than glab.
- glab also holds `aliases.yml` beside the config and the clone's `.git/glab-cli/config.yml` to the
  permission rule and fails on them (`parseConfig`); gltree reads neither.
- The macOS pinned-verifier path builds its own connector chain, so it does not go through an HTTP or SOCKS proxy. Tracked: #11.
