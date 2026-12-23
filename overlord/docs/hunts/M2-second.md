# M2 second bug hunt — failed

Scope: the repairs in `git diff 56344570900d d3357b82b7d7` and what they touch. The follow-up probes used the project binaries and syntax library at `cc3e9da` in rootless Podman with `--ulimit core=1:1 --init`.

## Fix before gating M2

1. `crates/syntax/src/parse/expression.rs:383–391` — A call to the contextual identifier `write` inside an index is parsed as an access modifier followed by a type. `X = a[write(0)]` exits 1 in both `check` and `fmt`; text gives M1012, “Expected a type, found "0"”, at `1:13`, and JSON spans `1:13–1:14`. `a[write()]` and `a[write (0)]` also fail, while `a[read(0)]` passes. The same parser branch rejects `on gpu[write(0)]:`, where Appendix A requires an expression. The defect predates M2.7 but remains on the contextual-name path that it repaired.

   Add a test-first task that checks call outlines for empty and literal arguments, including in a place after `on`, and keeps the genuine modifier in `G[write T]` and the access in `G[write fn(int) -> int]`. `alias A = G[write (T)]` also currently parses; keep parenthesized types legal. A sole name inside the parentheses can match both forms; `a[write(fn_arg)]` currently gives a `Parameter` and formats as `a[write (fn_arg)]`. Do not choose a meaning by whitespace, or silently drop the type interpretation where the grammar leaves the choice to name and parameter-kind resolution.

## Backlog

- `crates/syntax/src/parse/expression.rs:510–515` — Confirmed the existing Backlog item for a comma in `path_index`, also with a line comment after it. `check` accepts it, `fmt` retains the comma and comment, and `fmt --check` accepts the result. Add an M1012 rejection at the comma. This is the same defect, not a new entry.
- Backlog: `crates/syntax/src/parse/expression.rs:386` — An existing test did not catch a mutation that parsed `a[write fn(int) -> int]` as an outer `Parameter`. The unmutated tree has `FunctionType` with `write` inside it; an outline assertion caught the mutation.
- Backlog: `crates/syntax/src/parse/declaration.rs:332` — The policy tests assert M1012 and its span for a multiline `target=tpu`, but not the expected policy in the message. “Expected a name” survived; asserting “Expected a target policy, found "tpu"” in text and JSON caught it. The unmutated CLI points to `2:12–2:15`.

The independent hunter ran 117 targeted Rust tests, five syntax cases and 364 formatter round trips. Six of eight mutations were caught by existing tests; two more were caught by the above scratch assertions. The full module check and intentional-abort tests were not part of this hunt. No removals were verified. No product files changed.
