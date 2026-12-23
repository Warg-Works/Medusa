# Automatic checks: what the compiler proves and why

Part of the [Medusa specification](../specification.md). Background to [2.12](types.md#212-automatic-verification), [11.2.1](tools.md#1121-checking-a-property) and [12.1.3](compiler.md#1213-verification-evidence), which hold the rules.

Have the compiler explain why a particular operation is safe. Let a library author state an extra rule once when the types leave intent ambiguous. Keep proof scripts, solver configuration and protocol models out of application packages.

## What developers would write

| Existing code | What the compiler can establish | What the developer sees |
|---|---|---|
| [B.1, Gradebook.average](programs.md#b1-gradebook) | The empty case returns early. Length is nonnegative and the list stays unchanged, so the call to `mean` has at least one grade. | No edits or warning. This proves the nonempty requirement in §10.1. |
| [B.2, train](programs.md#b2-linear-regression-with-a-held-out-set) | Both inputs have length `N`. The example passes four elements. The generic signature also admits two empty tensors, so `mean` can fail on that input. | Keep the dynamic check for an unknown length. Show the empty case on inspection. Only add an early return if training on no samples should do nothing. |
| [§5.2, scale_all](concurrency.md#52-threads-and-parallelism) | `0 to N` establishes logical bounds. Parallel writes also need disjoint physical addresses, including strides and element widths. | No repeated index assertions. Reject explicit parallelism if independence cannot be established. |

### One rule the compiler cannot infer

The [existing refinement syntax](types.md#221-refined-declaration-syntax) is enough to describe a percentage.

```medusa
type Percent: int:
    where 0 <= value <= 100

fn remaining(p: Percent) -> Percent = Percent(100 - p)
```

Since `p` lies between 0 and 100, so does `100 - p`. The subtraction fits Medusa's signed 64-bit `int`, and the constructor succeeds. But returning `p` would also satisfy the type. If the complement matters, express it once in an ordinary test helper.

```medusa
fn check_remaining(p: Percent):
    assert(p + remaining(p) == 100)
```

I enumerated all 101 inputs using integer arithmetic outside Medusa. Every intermediate fits `int`.

| Candidate body | Inputs rejected by the range | Valid results with the wrong total |
|---|---:|---:|
| `Percent(100 - p)` | 0 | 0 |
| `Percent(p)` | 0 | 100 |
| `Percent(99 - p)` | 1, at `p = 100` | 100 |

The draft's optional **`medusa check --prove check_remaining`** asks whether the helper succeeds for every legal input. The first version covers loop-free Boolean and integer code with visible callees. It checks traps as well as false assertions. For the second candidate, a concrete witness is `p = 0, returned 0, expected total 100`. Unsupported reasoning or an exhausted budget gives an inconclusive result. A counterexample or an inconclusive result fails that CI request. Running the helper still executes `assert` under §4.1.

No new syntax is needed. Appendix A accepts `where expression`, but §§2.9 and 3.2.1 do not define a general runtime precondition and postcondition protocol. Defer new clauses until repeated examples show what existing types and assertions cannot express conveniently. Never silently narrow a public function's inputs based on its implementation.

## What to borrow

| Source | Role in Medusa | Who maintains it |
|---|---|---|
| [Rattle's compiler](https://github.com/anthropics/rattle/blob/main/rattle/README.md) and [guide](https://github.com/anthropics/rattle/blob/main/rattle/docs/GUIDE.md) | Generate questions from typed operations and use facts from borrowing to answer routine ones. Keep Medusa's checked operations for dynamic data. Rattle's more demanding proofs can require tactics or handwritten work. | Compiler team. No AnTT dependency or proof files for app authors. |
| [TLA+ and TLC](https://lamport.azurewebsites.net/tla/tools.html) | Explore possible orderings of runtime events. Turn counterexamples into reproducible tests with a simulated driver. | Runtime team, in its own CI. |
| [Lean 4's kernel and tactics](https://lean-lang.org/doc/reference/latest/Tactic-Proofs/) | Separate proof search from checking the evidence. If the same rule repeatedly justifies removing checks, prove the rule once in Lean, for example that exclusive range iteration stays in bounds. | Compiler maintainers, after the rule stabilizes. A theorem about an abstract range still needs a tested connection to Medusa's lowering. |

## Compiler plan

1. **Gate 2, explain existing checks.** In the Rust front end, attach a source span, operation ID, required condition and supporting facts to each check in the typed intermediate representation (IR). Start with integer ranges, comparisons, equality and branch conditions. Show the result on demand through [`medusa inspect --compiler`](tools.md#112-command-contract). Keep successful builds quiet.
2. **Gate 3, share facts.** Reuse the affine shape rules in §2.4 and region analysis in §3.5. Keep only facts valid on every incoming path. Invalidate facts after possible mutation, including alias writes, calls and suspension. Respect checked arithmetic, negative index normalization and each floating-point mode. Equal shapes alone cannot establish safe byte offsets or numerical accuracy.
3. **Gates 4–5, extend to device plans.** Carry the evidence across the existing Rust/C++ handoff. From the first CPU build onward, recheck guards and dependencies after MLIR transformations and reject missing guards under [§12.1.1](compiler.md#1211-compiler-interface-and-verification). Apply the same checks to JIT variants at gate 8. Bind cached evidence to the typed IR, dependency contracts, target, numerical mode, specialization assumptions and checker version.

For each operation, ask whether its condition can fail given the current facts. In B.1, `length >= 0` and `length != 0` rule out `length <= 0` by interval reasoning alone. In B.2, `N >= 0` leaves `N = 0` possible. Both answers fit a small compiler pass. This excerpt shows the first `mean` in each body.

```text
Gradebook.average   mean   proven    empty case returns None before mean
train[N]            mean   guarded   N can be zero for two empty inputs
```

| Situation | Normal build behavior |
|---|---|
| The compiler establishes the condition | Record the reason. Eliminate only redundant checks where permitted, preserving evaluation, effects and failure order. |
| The condition depends on runtime data | Keep the specified guard, trap or fallible result. Even a known-invalid `Grade.try_from(101.0)` returns `Err`. |
| The draft requires static evidence | Reject an unresolved ordinary exclusive overlap or incomplete proof for `into_initialized()`. Point to `try_borrow_regions` or `try_into_initialized()` where appropriate. |
| The draft requires rejection | Diagnose a known-invalid ordinary constructor, constant overflow or a divergent barrier at the source. |

Keep optional proof search off the normal build path. If a solver is added later, replay its evidence in a small checker before using it to remove a guard. A timeout cannot authorize removal. Distinguish trusted foreign and unsafe contracts, checked IR properties and tested machine code. None alone establishes end-to-end correctness of a binary.

## When to expand

First run B.1 and B.2 **unchanged**. Require the same outcomes for `TYP04`, `NUM01`, `TNS01`, `OWN03`, `OWN04`, `GPU01` and `ABI02` in [Appendix B.3](cases.md#b3-required-test-outcomes). Add a test that mutates a list between a length check and its use. The old proof must stop applying.

Measure extra source lines, remaining runtime guards, inconclusive results and cold and incremental check times. Add the optional property checker only after ordinary code needs no new annotations and the reporting cost is measured. Invest in Lean when a shared rule is stable enough that proving it once benefits many programs.
