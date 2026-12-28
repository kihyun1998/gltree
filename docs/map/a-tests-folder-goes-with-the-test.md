# A test's folder goes with the test

## The fact
A test that needs a folder holds it as a value, `Scratch`. The folder is made empty when the value is
made, removed when the value is dropped, and kept when the thread is panicking, so a failing test's
folder is there to read. It sits in the system temp directory with the process id in its name.

## Why it is cross-cutting
Three crates make such folders: the library's unit tests, the binary's (`src/cli/sources.rs`) and the
CLI tests (`tests/cli/`). They share one file, `src/adapters/scratch.rs`: the binary and the CLI tests
include it with `#[path]`, since a library built for them leaves out its `#[cfg(test)]` code. Its two
tests sit in `src/adapters/mod.rs`, so they run once and not in each crate. Nothing else removes a
folder: under a new process id, emptying a folder before using it finds nothing, so a test that only
does that leaves one more folder each run.

- **What was left before**: 3,192 entries, 1.5 GB, on one Windows machine, 94 % of it the `update`
  tests' copies of the binary (measured 2026-12-23, #62).
- **Why the name carries the process id**: with fixed names, two runs of the CLI tests at once failed
  15 and 7 of 67 tests (commit 42c9d42). `src/adapters/snapshot.rs` still had a fixed name, and two
  runs of its tests at once failed 6 of 25 times; with the process id, 0 of 25 (Windows, 2026-12-23).
- **Why a value and not a fixed place or a parent folder per run**: the maintainer's choice
  (2026-12-23, #62).
- **What a passing run leaves**: nothing; the CLI tests, 82 passed, added no entry (Windows,
  2026-12-23).

## Territories it holds in
- [the-command-line-contract](the-command-line-contract.md) — `tests/cli/support.rs`: `outside_a_clone` makes the value, and every clone helper returns it.
- [serving-the-viewer](serving-the-viewer.md) — `src/adapters/repos.rs`, `src/adapters/settings.rs`, `src/cli/sources.rs` and `tests/cli/serve.rs`: a served clone's folder is declared before the `Served` that runs in it, so the process ends first.
- [keeping-a-snapshot](keeping-a-snapshot.md) — the tests of `src/adapters/snapshot.rs`.
- [reading-the-server](reading-the-server.md) — the tests of `src/adapters/gitlab/` (`mod.rs`, `glab.rs`, `login.rs`, `remote.rs`).
- [updating-gltree](updating-gltree.md) — `tests/cli/update.rs`: each test's folder holds a copy of the binary. The product's own `Scratch` in `src/update.rs` is another type, with no panic check.

## What a violation looks like
A new `gltree-<pid>-*` entry in the temp directory after a passing run. Or a test that fails because its
folder is gone: it took the path out of the value and let the value go, as a temporary or at the end
of a closure, while a command still used the folder.

## Discovery history
- #62 (2026-12-23): the value replaced folders that were only emptied before use, and unit tests that removed their folder before their asserts.

## Where it will recur
A new test that calls `std::env::temp_dir()` itself. A helper that returns a path inside a folder
returns the `Scratch` too, or takes the folder from its caller. A process a test starts in the folder
ends before the value is dropped: Windows does not remove a folder a process still holds.

## Known holes / open
- A run killed in the middle of a test leaves that test's folder, and so does a failing test; nothing
  removes them later (accepted, #62).
- A removal that fails is not reported: `Drop` ignores the error.
- `gltree update` names its own folders `gltree-update-<16 hex>` in the same directory, so a clean-up by
  hand does not match `gltree-*` as a whole.
