The refactoring standard: one line per choice, its reason and the issue it came from. `check-it`'s refactoring reviewer reads it; `ask-it` adds a line only where the person keeps it.

- A helper re-made beside one that already exists is replaced by the existing one in the same change (#58).
- A list whose entries play different roles is split into a named constant and a list with reasons, never told apart by position (#60).
- An assertion repeated across CLI tests is one helper in `tests/cli/support.rs` (#54).
- A function that decides a write lives in the file that makes the write (#55).
