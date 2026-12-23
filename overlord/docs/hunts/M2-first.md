# M2 first bug hunt — failed, awaiting recording

Scope: M2.1–M2.5 as implemented at `74a21f4` (product tree `ecaef3572c13`). The independent hunter reproduced these findings in isolation. The three blockers and the functional backlog findings were reproduced again with the cached `medusa` and `conformance` binaries in rootless Podman with `--ulimit core=1:1 --init`. These follow-up probes did not deliberately abort any process.

## Fix before gating M2

1. `crates/syntax/src/format/wrap.rs:401` — `fmt` changes valid source into invalid source. `fn main(target=cpu  # CPU-only example\n):\n    pass\n` checks successfully. `fmt` exits 0 and writes `target=cpu,` on its own line; the new file yields M1012 at `2:11` in text and JSON. The control `fn main(target=cpu,):\n    pass\n` is also rejected, at its comma. Appendix A's `entry_policy` does not allow that comma. Add a round-trip CLI regression that checks the input, formats it, asserts that no comma was added and the comment remains, checks the result, and verifies the formatting is stable.
2. `crates/syntax/src/parse/declaration.rs:149` — `fn main(\n    target=cpu\n):\n    pass\n` is also rejected at `2:11` with “Expected `:`, found `=`.” The decision between entry policy and ordinary parameters is made before skipping line breaks in balanced parentheses (§1.1). Add a separate parser regression for legal multiline policies and keep the check for a forbidden comma. Removing the formatter comma alone does not fix this.
3. `crates/syntax/src/parse/expression.rs:465` — `CALLBACK = (read, write) => read + write` is rejected at `1:17` on its comma. `read` is taken as an access modifier where it is a contextual identifier (Appendix A). Add a regression for contextual names as bare binders, including the last binder before `)`, alongside a binder with a genuine access modifier.

Fix these in one follow-up feature with distinct test-first tasks. The existing coverage did not require the actual on-disk result of `fmt` to pass `check` for a non-list delimiter, or distinguish contextual syntax in multiline/lookahead positions.

## Backlog

- Backlog: `crates/syntax/src/format.rs:108` — `RESULT = left @ right` formats as `RESULT = left @right`; assert normal binary space on both sides of `@`.
- Backlog: `crates/syntax/src/format/wrap.rs:212` — a standalone `#[ first ]#` inside a short list becomes inline; assert it stays on its own line before the next element.
- Backlog: `crates/syntax/src/lex.rs:349` — a bare CR in the format specifier of `$"{value:\r>5}"` is accepted despite §1.1.
- Backlog: `crates/syntax/src/parse.rs:170` — `record R:\n    $[ a ]$\n` exits 0 with only M1014; detached documentation should not prevent M1006 for an empty block.
- Backlog: `crates/syntax/src/parse/declaration.rs:355` — `fn f(*, /, x: int):` is accepted despite §1.5 requiring `/` before `*`.
- Backlog: `crates/syntax/src/parse/expression.rs:214` — `alias T = int + str` is accepted though Appendix A does not allow `+` in a type expression.
- Backlog: `crates/syntax/src/parse.rs:262` — 127 nested parentheses pass, but exactly 128 signal M1013 at the literal even though the stated limit permits 128.
- Backlog: `crates/syntax/src/lib.rs:78` — `X = ! !` reports two M1003 diagnostics on one line despite the first-message-per-line rule in M2.
- Backlog: `crates/cli/src/main.rs:84` — `build entry-policy.med` correctly exits 2 and suggests `--thin`, but neither text nor JSON names the rejected filename.
- Backlog: `crates/conformance/src/case.rs:99` — unknown `machine` reports the case and value but gives no line or column; the runner has no JSON form for this rejection.
- Backlog: `crates/conformance/src/main.rs:170` — a case with `codes = []` gets an unexpected invocation error if the case command already requests `--json`.
- Backlog: `crates/conformance/src/observe.rs:99` — an exit-0 command with a schema-1 JSON summary reporting exit 1 passes an `exit = 0, codes = []` case. Compare the summary with the observed child result.
- Backlog: `crates/conformance/src/observe.rs:29` — mutation that ignores trailing whitespace survived; add expected `"ready"` vs actual `"ready\n"`. The unmutated runner rejects this exact mismatch.
- Backlog: `crates/syntax/src/format/wrap.rs:60` — mutation permitting a break inside `is not` survived; long-input wrapping coverage does not assert that the two words stay together.
- Backlog: `crates/cli/src/source_file/replace.rs:30–36` — the identity check and atomic rename are separate; do not claim they guarantee an editor's intervening write is preserved. Defensive code inspection only; no race was exercised.

The hunter reported all eight cases passing before the pause, then SYN02 and six of eight mutation checks catching their planted changes with the one-byte limit; two survivors are above. The signal and deadline checks were excluded from the resumed hunt. No removable code was verified, and no product files changed.

`work.py hunt --outcome failed` cannot record this while M2.6 is unticked. Finish M2.6 first as requested, check its launcher regression, then record this report and plan the three fixes. Do not gate M2 or launch a long check on the old launcher.
