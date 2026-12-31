# Reading the repo config

## What it is
`.gltree.toml` at a consuming repo's top level: whether the repo uses gltree at all (the opt-in that
every write needs) and which rules it takes — root label, relation scheme, state policy, extra keys,
its own first-line words, and the badges `serve` shows.

## Governing decisions
- [ADR-0002](../adr/0002-gltree-owns-the-tree-convention.md) — the per-repo choices live in that
  repo's committed config file.

## Design model
- Found at `git rev-parse --show-toplevel` of the working directory; outside a clone, or with no file,
  the defaults with `present = false`. Source: `RepoConfig::of_clone`, `toplevel`. So a `--snapshot`
  read outside a clone judges with no `extra_keys`, `old_head_keys`, state policy or badges:
  `check --snapshot tests/fixtures/tracker.json` there adds a `header` finding for #5's `[extra] marker`
  (proving run for #34, 2026-11-20).
- **`present` is the opt-in.** `new`, `edit`, `move`, `migrate --apply` and `sync` without
  `--dry-run` refuse without it (`RepoConfig::require_opt_in`), before any login, since `run_in_clone` calls
  it before `server()`. Reading never needs it. That refusal names `.gltree.toml` and is a
  `tracker::Error::Refused`, not a `config::Error`, whose `Display` would put the file name in front a
  second time. The core has a check of its own that does not name the file
  ([writing-the-tree](writing-the-tree.md)).
- Every key is optional: `root_label` (default `SPEC`), `relation_scheme` (`front-matter` only),
  `state_policy` (`roots-only` or `every-parent`), `extra_keys` (bare TOML keys), `old_head_keys`,
  `badges`. Source: `RepoConfig::parse`, `SCHEMES`, `POLICIES`.
- **`[[badges]]`** (#27): each `prefix` (not empty) and `name`, an optional `extra` and an optional
  `missing`; a badge takes no other key (`deny_unknown_fields` on `Badge`). An `extra` not in
  `extra_keys` stops every command, not only `serve`, since the check is in `parse`. The key names
  were picked by the worker (2026-11-19); `serve` reads them all
  ([serving-the-viewer](serving-the-viewer.md)), `check` only the version axis's `prefix` and `dropped`
  ([checking-the-tracker](checking-the-tracker.md)).
- **The version axis** (#58): a badge may set `version = true` and, only then, `released = [...]`, the
  released target versions as the labels write them. A second badge with `version = true` (the refusal
  names every prefix that set it), or `released` on a badge that is not the axis, is a `config::Error`
  from `parse`, so it stops every command, as an undeclared `extra` does. Each key defaults off and
  is left out of `Badge`'s JSON when off, so `/api/families`' `badges` keeps its old entries for a
  config without them. The key names are the worker's (2026-12-16, the issue left them open): one word
  each, as `extra` and `missing` are.
- **`dropped = [...]`** (#61) sits beside `released` under the same refusal (one loop in `parse`): the
  labels, whole and compared as written, that mark a root closed as not done. A key on the axis badge
  and not a top-level one (maintainer, 2026-12-24), since only the version grouping read it then, and
  gltree knows no such label by name. The key's name is the worker's. What `serve` does with them:
  [serving-the-viewer](serving-the-viewer.md); what `check` does (#69): [checking-the-tracker](checking-the-tracker.md).
- **The priority axis** (#73): a badge that sets `order = [...]`, its values from the most to the least urgent, is
  the priority axis (`RepoConfig::priority_axis`); the key's presence marks it, so there is no second key as
  `version` is for the version axis. `parse` refuses `order` on two badges (naming every prefix that set it), on
  the version axis, which has an order of its own, an empty `order`, which says nothing and would still mark an
  axis, and a value twice, which gives it two places. `order` is an `Option`, so an empty list is told from no key,
  and no key is left out of `Badge`'s JSON. A value is the label's rest, compared as written. What `serve` does
  with it: [serving-the-viewer](serving-the-viewer.md); no other command reads it.
- **Unknown keys and values stop every command**, naming the known ones (`#[serde(deny_unknown_fields)]`
  on `File`). So a config still naming retired settings (`origin_word`, `links`) fails, and a gltree
  older than a key a consumer adds fails on that consumer's config — the reason a consumer writes a
  version floor beside its config (read in a consumer's config, 2026-11-19).

- **A refusal and an unreadable file are a `config::Error`**, printed `gltree: .gltree.toml: <reason>`
  and exiting 2, the file name coming from its `Display` (#29). It is the config's own type, not a
  `tracker::Error` variant: reading the config touches no tracker, and its callers in `src/cli/`
  (`run_in_clone`, `serve_alone`) return `Box<dyn Error>`, so no conversion is needed (worker's
  judgement, 2026-11-20).
- **A registered repo's config is read from its clone** (#45): `serve` with repos registered reads
  no config of the folder it runs in, and reads each registered clone's through `registered_config`,
  which names a failure by the file's path, `<clone>/.gltree.toml: <reason>`, as a clone's own read names `.gltree.toml` (an `Error::Refused` carrying `config::Error`'s reason, which does not tell an unreadable file from a refused one), and fails that repo's tab
  only, so one broken config does not stop the others (worker's judgement, 2026-11-24, following the
  issue's rule that a missing clone fails its tab only). It is read again with each full read, so a
  config changed while `serve` runs takes effect on the next refresh (#46; when and what keeps it:
  [serving-the-viewer](serving-the-viewer.md)). `serve add`, `serve list` and `serve remove`
  read no config at all. `toplevel` is shared with `repos::clone_at`, which takes a clone's top
  folder as the path it registers.

## Code
- `src/adapters/config.rs — FILE, SCHEMES, POLICIES, Error, RepoConfig, Badge, RepoConfig::parse, RepoConfig::scheme, RepoConfig::policy, RepoConfig::version_axis, RepoConfig::priority_axis, RepoConfig::require_opt_in, RepoConfig::of_clone, at_most_one, bare_key, toplevel`
- `src/cli/dispatch.rs — run_in_clone` (reads the config once, before the command); `src/cli/serve.rs — serve_alone`; `src/cli/sources.rs — registered_config`
- `src/adapters/repos.rs — clone_at` (calls `toplevel`)

## Reference behaviour
**None.**

## Cross-cutting invariants
- [An error names what it read](an-error-names-what-it-read.md) — `config::Error` names `.gltree.toml`.

## Blast radius
- [the-command-line-contract](the-command-line-contract.md) — a key added here is a config a consumer may commit, which older binaries refuse; the version floor moves with it.
- [judging-an-items-state](judging-an-items-state.md) — the policy is built here.
- [holding-references-in-the-header](holding-references-in-the-header.md) — `extra_keys` decides which `[extra]` keys `parse` accepts.
- [checking-the-tracker](checking-the-tracker.md) — `old_head_keys` widens `old-header`, and so does `extra_keys`: a body opening with a declared key's line is reported.
- [serving-the-viewer](serving-the-viewer.md) — `badges` is shown there, and the version axis groups its roots, `dropped` setting some apart, and the priority axis orders those to do; a key renamed here is a page that shows nothing.
- [checking-the-tracker](checking-the-tracker.md) — the version axis's prefix is what `no-version` looks for on a root, and its `dropped` labels are what excuse a closed one.

## Known holes / open
- `root_label` is parsed and defaulted but nothing reads it (`git grep root_label -- src`: only `src/adapters/config.rs`) (commit 6be32e0, 2026-10-22, recorded it; still true at HEAD).
- `RepoConfig::scheme` ignores `relation_scheme`, since `front-matter` is the only name `parse` admits; the write path uses `FrontMatter` directly (`src/core/write.rs`).
