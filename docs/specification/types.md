# Types and tensors (2)

Part of the [Medusa specification](../specification.md). Clause numbers are fixed.

### 2. Types and tensors

Requirements · FR-3 · FR-8 · FR-9 · FR-13 · FR-15

#### 2.1 Aliases and distinct types

```medusa
alias Image = tensor[f32, (512, 512, 3)]
alias Batch[T, N] = tensor[T, (N, 64)]
type UserID = u64
type DeviceID = u64
```

Aliases expand transparently. Reject expansion cycles. A distinct type retains the base layout and ownership rules but has nominal identity. Require explicit conversions through the base between `UserID` and `DeviceID`. Declare operators under 1.19.

#### 2.2 Refinements

A refinement restricts a base type by predicate. Accept valid contextual literals. Validate explicit runtime inputs. Read a refined value as its base. Arithmetic uses the base type. Reestablish a refinement by proof or validation before storing the result in a refined destination (2.12).

##### 2.2.1 Refined declaration syntax

```medusa
type Grade: f64:
    where 0.0 <= value <= 100.0

type NonEmpty[T]: list[T]:
    where len(value) > 0

type Username: str:
    where len(value) >= 3
    and len(value) <= 32
```

Aligned `and` continues a predicate. Multiple `where` lines conjoin. Inside a predicate, `value` names the candidate and has the base type. Predicates may use constants, field reads, lengths, comparisons, Boolean logic, checked arithmetic and bounded pure functions. Require termination and no observable effects. Reject a predicate that reads state another handle can change, including `cell`, atomic, lock-protected and `shared` contents and raw pointers. Predicate evaluation failure counts as rejection.

Decide literal, constant interval and direct equality constraints statically. Check unresolved predicates at runtime. Reject known invalid `Grade(x)` and trap on dynamic failure. `Grade.try_from(x)` returns `result[Grade, ConstraintError]`, including for known failure. Validate before committing writes. Reject mutable base views that could break the predicate.

#### 2.3 Enumerations and unions

```medusa
enum Outcome[T]:
    Ready(value: T)
    Missing
    Failed(code: u32)

alias Input = Image | str
```

Numeric enums may declare an integer representation, as in `enum Status as u8:`, and explicit discriminants. An implicit first discriminant is zero. Each later implicit value increments its predecessor. Reject duplicate or out-of-range tags.

Data-carrying variants and explicit unions are tagged. Assignment must identify one member unambiguously. Narrow by match or checked cast before payload access. Native layout may encode tags in unused bit patterns. External layout requires a validated integer tag and payload (9.1).

#### 2.4 Tensor shape typing

```medusa
fn matmul[M, N, K](a: tensor[f32, (M, K)], b: tensor[f32, (K, N)]) -> tensor[f32, (M, N)]:
    return a @ b
```

Dimensions are nonnegative `int` values. Reject a known negative dimension and guard a dynamic one. `()` is scalar and `(N,)` rank one. A generic bound by a shape position names a size usable in the body. Each occurrence of that name requires the same size. Each `?` represents an independent runtime size. `tensor[T]` erases rank. `N: int` as a generic parameter requires a compile-time value.

Solve constants, equalities and affine constraints. Reject known incompatibilities. Guard unresolved ranks and dimensions before dependent work. A failed guard produces a shape error in a fallible API and traps in an ordinary operator. Check element counts, byte sizes and address calculations for overflow.

A reshape preserves element count, including zero. A view requires compatible strides. `reshape_copy` permits independent storage. For `@`, promote a left vector to a row and a right vector to a column. Contract the left last and right penultimate axes, broadcast batch axes, then remove added axes. Two vectors yield a scalar. Reject scalar operands.

#### 2.5 Broadcasting

Align trailing axes. Treat absent axes as one. Equal sizes persist. A singleton takes the other size, including zero. Reject other pairs. Thus `(0, 3)` with `(1, 3)` yields `(0, 3)`, while `(2, 3)` with `(2,)` fails.

Views with repeated addresses are read-only. An in-place operation may expand only the source and must exclude conflicting reads. `@broadcast(explicit)` requires `broadcast_to` for expansion. Name an axis in its shape, as in `tensor[f32, (batch: N, feature: 64)]`. Names are part of the type. Align named axes by unique name. Mixing named and positional axes requires a mapping.

#### 2.6 Layouts and storage

`auto` permits layout selection. `row_major`, `column_major`, `strided`, `tiled`, `sparse` and `packed` constrain it. A descriptor records allocation identity, alignment, shape and index mapping. For strided storage compute the base address plus byte offset plus the dot product of indices and signed byte strides. Validate the accessible byte extent. Empty views never dereference storage.

Custom mappings require verified descriptors or unsafe implementations with bounds and overlap contracts. A sparse insertion reserves storage before writing. Packed writes claim the entire affected storage unit. Repacking preserves values exactly. Report materialization and transformations in the memory plan. An independent user-visible copy requires explicit intent.

#### 2.7 Device-aware types

`tensor[f32, (N,), device=gpu.nvidia[0]]` fixes residency. Infer unspecified placement. `x.to(device)` returns an independent value. `(move x).move_to(device)` consumes the owner and may reuse storage. Section 6.1 governs execution pins and transfer restrictions.

Track replica versions by physical region. Writers require exclusive permission and invalidate stale replicas. Admit reads only after completion and visibility of the current version (7.3). Address spaces include host, device global, workgroup, invocation-private and uniform. Storage duration and register allocation are independent of address space.

#### 2.8 Casting and reflection

`typeof(x)`, `sizeof(T)` and `alignof(T)` do not read uninitialized data. `x.try_cast[T]()` checks runtime type identity and returns an optional borrowed view. A failed owning cast returns the original owner. Require a static proof, a tag or runtime metadata (8.2).

Safe `bitcast[T](x)` requires equal size, initialized bytes, a valid target representation and no forged references, resources or ownership duplication. Unsafe casts retain the validity obligations in 3.11.

#### 2.9 Generics and polymorphism

`[T: Numeric, N: int, D: Device]` declares a type, a constant and a device parameter. Join several bounds with `+`, as in `[T: Numeric + Ordered]`. An argument must satisfy all of them. Bind explicit arguments, infer missing ones, then apply trailing defaults. One final `*Ts` may gather types. Expand them in order in `tuple[*Ts]`, `fn(*Ts) -> unit` or a variadic parameter `*args: *Ts`. Require matching expansion lengths.

Check generic bodies against declared bounds and `where` constraints. Reject unbounded recursive specialization. Static calls specialize on types, constants and legal target features. Equivalent specializations may share code. OOP.10–OOP.16 govern conformance, dispatch and explicit specialization.

#### 2.10 Inference

Solve constraints within a lexical body. Later uses may determine an unresolved type. For example, `numbers = []` followed by `numbers.append(1)` infers `list[int]`, also where the empty list is a part of a tuple, a dictionary or another value. When two uses disagree, the first one in the order of evaluation decides and the later one is refused. The variable of a `for` loop over an open list, a slice, `copy()` and a comprehension such as `[a for a in numbers]`, with one clause and no filter, share its item type, so a use of them counts as well. Any other comprehension only takes its type from the list ([D-45](decisions/D-45.md)). A use decides a type only when it goes into a place that takes exactly one, such as `k: int = a`, a parameter, a result or `numbers.append(1)`. A place that takes others too, such as `int?`, a union, a type with a `where` or `dyn T`, decides nothing, unless only one of its types fits the form of the value, as `list[int]?` for a list. As an operand, as an arm or beside others in a literal, only a list, a set or a dictionary decides, never a plain item. A use decides each empty list inside a value on its own, however deep: a tuple counts for its parts, so `[("a", ["x"]), ("b", [])]` is a `list[tuple[str, list[str]]]`. The key of a dictionary with a known key type decides as well. A condition, `in` and an index of a list do not ([D-47](decisions/D-47.md)). A type that is found holds from the literal on, as if it were written there ([D-46](decisions/D-46.md)). A number has a default and is never unresolved (1.2.3). Reject unresolved or conflicting constraints with source locations. Respect explicit contracts. Resolve types, access, effects and placement in that order. Iterate recursive access summaries to a fixed point. Cost estimates cannot resolve source ambiguity.

#### 2.11 Initialization

A read requires initialization on every incoming path. `x: int` reserves a binding without initializing it. `buffer[T].uninit(n)` returns `uninit_buffer[T]` with checked writes and views of initialized regions only. Prove coverage and disjointness or track initialized regions explicitly. Never infer readiness from uninitialized bytes.

`(move storage).into_initialized()` requires proof of full initialization. `(move storage).try_into_initialized()` returns the initialized owner or the incomplete owner with missing regions. Both require completed, visible writes before success. Unsafe `assume_initialized` requires independent proof of coverage, validity and completion. Apply 3.12 only to initialized elements.

#### 2.12 Automatic verification

Derive safety conditions from operations and declared contracts during ordinary checking. Use types, validated refinements, branch conditions, ranges, shapes, initialization, loans and effects. Require no proof scripts or proof-specific annotations. A proof establishes one condition on every path reaching the operation. It cannot add a precondition to a function or change its public contract.

```medusa
type Percent: int:
    where 0 <= value <= 100

fn remaining(p: Percent) -> Percent = Percent(100 - p)
```

Here `0 <= p <= 100` proves both that subtraction fits `int` and that its result satisfies `Percent`. The type alone also permits returning `p`. Section 11.2.1 checks the intended sum separately.

| Condition | Required behavior |
|---|---|
| Proven | May omit a redundant validation. Preserve operand evaluation, side effects, failure order and required diagnostics. Keep explicit `assert` checks (4.1). |
| Unresolved, runtime check permitted | Keep the specified guard and failure behavior. A possible failing input alone does not make a dynamic operation a source error. |
| Unresolved, static proof required | Reject. Examples include full initialization for `into_initialized()` (2.11) and independence for unsynchronized parallel writes (5.2). |
| Known failure | Follow the operation's rule. Reject `Percent(101)`, but return `Err` from `Percent.try_from(101)`. |

At a join keep only facts valid on every incoming path. Recheck facts on loop back edges. Discard facts about storage that a write, alias, call or suspension may change. A successful guard establishes its condition only where that success is guaranteed. Preserve the arithmetic and conversion rules of 1.2, index normalization in 1.15 and physical access requirements in 3.5. In `scale_all` (5.2), `0 to N` proves logical bounds. Disjoint writes still require evidence about the storage layout.

Run these checks in all build profiles, including specialized and evaluated code (6.6, 8.5). Incomplete analysis never justifies removing a check. Report unsafe and foreign assumptions separately from proven conditions (3.11, 9.1). The optional property check in 11.2.1 cannot change ordinary acceptance, generated code or runtime behavior.
