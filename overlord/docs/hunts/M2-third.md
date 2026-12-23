# M2 third bug hunt — failed

Scope: the M2.8 repair and the expressions it touches (`git diff d3357b82b7d7 671379e666d8`). Independently rechecked the findings at `58972dd` with the installed CLI and the syntax library. The probes ran in rootless Podman with a one-byte core limit and `podman-init`.

## Serious finding

1. `crates/syntax/src/parse/expression.rs:79–102,179–186` — The first call on a bare `write` inside an index admits type syntax for every argument. In `X = table[write(shared [1], 0)]`, two arguments rule out a single parenthesized type. The tree should contain `(Prefix shared (List [ 1 ]))`, as with `other(shared [1], 0)`. It contains `(Chain shared (Brackets [ 1 ]))` instead. `medusa fmt` succeeds and writes `X = table[write(shared[1], 0)]`; `check` and `fmt --check` both accept the rewritten file. Appendix A requires the prefix in a value call, and §1.N3 requires the space before its list. The same tree and layout regression was confirmed in `alias A[N: int = write(shared [1], 0)] = Box[N]`; the previous parser at `d3357b82b7d7` kept the prefix and its space there.

   Add a test-first follow-up that asserts the expression outline and the exact text written by `fmt`, alongside an ordinary call under a different name and the valid type form `alias A = G[write(dyn T)]`. Reparse the rewritten file as well; idempotence and exit status alone already pass on the wrong tree. Keep the decision independent of whitespace.

## Backlog

- Backlog: `crates/syntax/src/parse/expression.rs:380–407` — `check --json` accepts `a[write(k=dyn T)]` and `a[write(dyn T, 0)]` without a diagnostic, though neither argument list can be a single unnamed type. A bare generic default, `alias A[T=write(dyn Trait)] = T`, is also accepted; the previous parser refused it at `dyn`.
- Backlog: `crates/syntax/src/parse/expression.rs:181` — Removing the first-postfix guard in scratch left all seven existing `write_call` tests green. Require M1012 at `dyn` in `X = a[write(b)(dyn T)]` and `X = a[write.b(dyn T)]`. The unmodified CLI rejects them with JSON spans `1:16–1:19` and `1:15–1:18`, respectively; both were accepted by the mutated parser.

The independent hunter ran 29 targeted controls, 840 formatter round trips and eight rejection probes. Seven of eight mutations were caught by existing tests. No behavior-preserving removals were verified. The full module check was not run, and no product code or tests were changed.
