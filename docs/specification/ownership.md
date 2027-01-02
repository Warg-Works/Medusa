# Ownership and memory (3)

Part of the [Medusa specification](../specification.md). Clause numbers are fixed.

### 3. Ownership and memory

Requirements · FR-6 · FR-7 · FR-8 · FR-11 · FR-12 · FR-13 · FR-36 · FR-58

#### 3.1 Assignment

The source type determines assignment. Later uses cannot change it.

| Source | Effect |
|---|---|
| Scalar, read reference, copyable aggregate | Copy the value. A copied reference retains the same loan. |
| Strong or weak shared handle | Retain one handle of the same kind (3.7). |
| Other values, including owning strings, lists, tensors and exclusive references | Move the value. Reject use of the source until reinitialized. |

A refinement follows its base. A copyable aggregate requires proof that all fields are copyable and no custom cleanup runs. `move` explicitly transfers ownership. `.copy()` requests independent contents when supported. The compiler cannot resolve access conflicts by inserting copies, allocations, reference counting, locks or synchronization. Check ownership of a function when its types are settled ([D-50](decisions/D-50.md)).

```medusa
weights = tensor.zeros[f32]((64, 10))
backup = weights          # Moves weights
snapshot = backup.copy()  # Independent storage
```

#### 3.2 Function parameter access contracts

Check every access contract against all reachable uses of the parameter.

| Parameter | Caller obligation |
|---|---|
| `read x: T` | Lend shared read access. |
| `write x: T` | Lend exclusive access. Writes affect the caller's value. |
| `copy x: T` | Supply a copyable value. Changes to the local copy stay local. |
| `owned x: T` | Supply a value by assignment (3.1). A move transfers ownership. |

Never infer `write` for a parameter. Reject a body that modifies an unannotated parameter. Suggest `write` to change the caller's value, `copy` to change a local copy or `owned` to take the value over. For other unannotated parameters, infer `owned` if the body stores or returns the whole owner (3.1), `copy` for copyable inputs and `read` otherwise. Taking only a part of such a parameter is rejected at that place ([D-49](decisions/D-49.md)). A function with a parameter that is inferred `owned` can only be called by its name. Reject its use as a value, because its type does not state the transfer ([D-52](decisions/D-52.md)).

On a `public` declaration, an unannotated parameter is `copy` for a known copyable type and `read` otherwise. Mark `owned` explicitly. An internal declaration counts as `public` here and in OOP.6 if a public import, delegate or trait implementation exports it. Changing a body can then never change exported access.

Bodyless trait methods use the same defaults as `public` declarations. An implementation takes its access from the trait (OOP.11), or the least access if it serves several traits. Container arithmetic reads operands. Compound assignment writes its destination. Element insertion follows 3.1, so it needs no marker, and `d[key] = value` takes the key as well.

At an owning call, mark an existing move-only argument or receiver explicitly, as in `consume(move data)` or `(move model).into_weights()`. Fresh temporaries require no marker. In a conditional argument each arm that is an existing value carries its own, as in `consume(move a if c else move b)`. Borrowing at calls is implicit. Reject conflicting accesses among arguments, the receiver and live loans. Protect each loan through its last use (3.4).

Infer lifetimes, effects and suspension across calls, recursion, captures and escaping references. At opaque boundaries apply the contracts in 3.2.1. Elsewhere require one where no unique safe inference exists. Export access, field effects, lifetime relationships, suspension, target constraints and errors with public signatures (11.4). Callers use these contracts even when bodies are available.

##### 3.2.1 Explicit contracts

A signature may end with several `where` lines. A body must satisfy all of them. A bodyless trait method, foreign declaration or callable type has no body to check, so callers assume the last column for any contract it omits.

| Clause | Contract | Default without a body |
|---|---|---|
| `where return borrows a, self.items` | The result borrows only from the listed paths. `borrows none` lists no path. | A result type that holds a reference or view may borrow from the receiver or callable and from every reference argument. Any other result, including a generic or associated type, borrows nothing new. |
| `where self borrows item` | The named place may keep a loan of the argument. | No argument loan outlives the call. |
| `where effects none` or `where effects io, device` | The call has at most the listed effects. | It may have any effect. |

Effects are `io` for files, network, console and processes, `clock`, `interior` for writes through `cell`, `sync` for locks, channels and atomics, `device` for launches and transfers, and `foreign` for calls outside Medusa. In parallel loops, `io`, `interior` and `foreign` count as order-dependent (5.2). Reject an implementation or callable that exceeds the contract it is used for.

Callable types carry no `where` lines. Add a bound instead, as in `(fn(T) -> U) + Pure`. `Pure` allows no effects. `Deterministic` accepts only functions in that mode (1.2.7). A parallel loop can call a value whose type names both `Pure` and `Sync` (5.2).

#### 3.3 Borrowing

A loan grants temporary access to storage. `borrow` infers access from use. `borrow read` yields `ref[T]` and forbids upgrades. `borrow write` yields `ref[write T]` and requires exclusivity. Reads may overlap. A reborrow suspends conflicting parent permissions over its region and cannot outlive its parent. A reference never implicitly yields ownership of its referent.

```medusa
reader = borrow read data
inspect(reader)
writer = borrow write data
normalize(writer)
view = borrow model.weights
```

Member access, indexing and calls reach through a reference. Write `r[]` for the whole referent. Reading `r[]` copies a copyable value. Assigning to `r[]` requires `ref[write T]`. Assigning to plain `r` instead rebinds the reference under 1.6.

```medusa
count = 1
writer = borrow write count
writer[] += 4
print(count)              # Prints 5
```

#### 3.4 Lifetime inference

Track each loan through its last possible use on each path, including destructor reads, suspended tasks and submitted work (5.3). At joins, take the union of live loans. Iterate loops to a fixed point. Preserve every possible origin through reborrows and returns.

```medusa
fn prefix(values: list[f32], count: int) -> slice[f32]
where return borrows values:
    return values[0 to count]
```

Infer return relationships when possible. An explicit `where return borrows a, b` protects both sources and must cover all reachable origins. Reject a reference that could outlive any source, including a local or temporary.

#### 3.5 Disjoint access

Prove independence by distinct allocations, disjoint fields or nonoverlapping physical regions. Include offsets, extents, strides and element widths (2.6). Unknown overlap conflicts with exclusive access. Distinct handles or indices alone do not establish disjointness.

```medusa
left, right = split_at_mut(data, pivot)?
parallel:
    normalize(left)
    normalize(right)
```

`split_at_mut` returns two exclusive views in a result. `try_borrow_regions` accepts multiple regions. Both return `BorrowError` for invalid bounds, conflicting access or inconclusive checks. A `checked borrow:` block instead traps on failure. It checks its initial contiguous borrow declarations together. Evaluate bounds once, verify all requests against each other and live loans, then grant all or none. Keep storage stable while borrowed. A static proof permits check elimination.

#### 3.6 Partial moves

Track initialization per field (2.11). After `weights = move model.weights`, disjoint fields remain usable. Restore missing fields before whole-value use. A method may use the remainder only if its field contract proves independence. An opaque method needs the entire value.

Reject partial moves that bypass custom destruction, move pinned data or break coupled invariants. A consuming decomposition must discharge every ownership obligation. Extract indexed elements through removal or replacement. A `for` loop or a comprehension over an existing collection or a view lends each element that is not copyable. Over a fresh or explicitly moved collection it hands each element over. An indexed part of a fresh collection is still lent. A conditional or `match` value is handed over only when every arm is. Reject a change to a part of a copied element, since the collection would keep the old value ([D-48](decisions/D-48.md)).

#### 3.7 Shared ownership

`shared expression` initializes a new payload by assignment. `owner.share()` retains a strong handle. `weak owner` retains only the control block. `observer.upgrade()` acquires a strong handle or returns `None`. Cross-thread upgrades must be atomic with respect to the last strong release.

Once the strong count reaches zero, upgrades fail permanently. Destroy the payload exactly once after outstanding accesses complete. Reclaim the control block only after destruction and the last weak release. Strong cycles require explicit teardown or weak back edges.

`shared[T, mode=auto]` selects local counting only with proven thread confinement. Otherwise use atomic counting. Explicit `local` forbids thread transfer. `atomic` protects the counts. Sharing the payload across threads still requires 5.2. Handle layout is opaque. Shared ownership alone grants no write access.

#### 3.8 Rebinding, captures and invariants

Reject replacement that invalidates a loan, captured reference, pinned address or pending device access. A type transition creates a new binding version (1.2.1). Raw pointers retain their original provenance even if the new value occupies the same address. Converting a refinement to its base cannot weaken a fixed storage contract.

```medusa
num: int = 7
old = borrow read num
num = f32(num)            # Rejected because old remains live
print(old)
```

#### 3.9 Interior mutation and synchronization

A read loan may modify state only through explicit interior-mutation APIs. `cell[T]` checks single-thread borrows and returns `BorrowError` on conflict. `mutex[T]` and `rwlock[T]` issue guards limited to the protected storage's lifetime. A blocking guard cannot span suspension. `atomic[T]` follows 5.4. Export interior writes as effects even on read receivers. Constant restrictions (1.2) still apply.

#### 3.10 Storage, allocation and pinning

Physical placement must preserve lifetime and observable identity. `box(value)` creates a unique heap owner under 3.2. Check allocation size, power-of-two alignment and matching deallocation. Zero bytes grant no access. The allocator must outlive its allocations. Ordinary allocation failure traps. `try_alloc` and `try_reserve` return an error and preserve existing storage.

Reset an arena only after all dependent views, tasks and device uses end. Drop resources in reverse registration order. `pin(move owner)` fixes the payload address until destruction. The handle may move. Reject payload moves, relocation and unpinned mutable access to address-dependent values. Pinning alone does not lock physical pages for DMA.

#### 3.11 Representation, pointers and unsafe operations

Native layouts are build-specific. `@repr(C)` uses the target C ABI. `@repr(transparent)` preserves one nonzero-sized payload's layout and alignment. `@align(N)` requires a supported power of two. Reject incompatible attributes. Use unaligned operations for misaligned packed fields. Never form an aligned reference to one.

Reject dereferencing a null or one-past `ptr[T]`. Pointer arithmetic must stay within the originating allocation or one past it. Integer conversion alone grants no provenance.

Use `unsafe:` for raw dereferences (`p[]`), unchecked initialization, raw slice construction, manual deallocation and calls to foreign or `unsafe fn` declarations. Check provenance, lifetime, bounds, alignment, permissions, address space and validity before access. Require initialization before reads. Unsafe functions document caller obligations and still mark unsafe regions. Safe wrappers must discharge all obligations. Violating an unsafe precondition voids language guarantees.

#### 3.12 Destruction and outstanding work

On scope exit, return, propagation, loop exit or cooperative cancellation, drop live locals and run `defer` and, where 4.4 says so, `errdefer` actions in reverse initialization or registration order. Skip moved and uninitialized places. A replaced value passes its place in this order on to the new one. An assignment to a variable that has nothing left initializes it again ([D-54](decisions/D-54.md)). Drop fields in reverse declaration order after custom cleanup (OOP.4), and array elements in reverse index order. Validate a replacement before dropping the previous value. Reject lifetime conflicts instead of reordering observable cleanup.

`drop(value)` consumes its argument without a separate `move` marker. `with resource as handle:` binds the resource until scope exit. Neither may invalidate live loans. Destructors cannot suspend, propagate errors or wait for device completion. Use `async with` or `await handle.close()` for fallible asynchronous cleanup (4.3). Reclaim storage used by submitted work only after finalization under 5.3. Aborting traps provide no cleanup guarantee.

#### 3.13 Linear types

`@linear` before a record, enum or component declares a type whose values must be consumed. The compiler never drops one. Use it where silently dropping a value would leave a decision open, such as a transaction that is neither committed nor aborted. All other types keep the automatic cleanup of 3.12.

```medusa
@linear
record Ticket:
    id: u64

fn redeem(owned ticket: Ticket) -> u64:
    Ticket(id) = move ticket
    return id
```

A value is consumed when it is moved into an `owned` parameter or receiver, returned, or moved into a place that is linear itself. Taking it apart with a pattern that names every field (1.13), or matching an enum, ends the obligation of the whole. An action of `defer` or `errdefer` that consumes the value counts at each exit where it runs. Linear parts then carry their own. Only code that can see every field can take a value apart, so private fields leave the choice of valid endings to the methods of the type.

- On every path that leaves the scope of a live linear value, by the end of a block, `return`, `?`, `break` or `continue`, reject the exit. Name the value, the place where it was created and the exit. An aborting trap owes nothing.
- Reject `drop`, `_ = value`, assigning over a live value, an unused temporary and a destructor (OOP.4) for a linear type.
- A record, enum or component with a linear part must be `@linear` too. Optionals, results, tuples and `box` are linear when a part is. An arm of a `match` without a linear part owes nothing.
- Reject a linear type as any other type argument, in `shared`, in a constant, as a capture of a closure or a parallel loop, and as an argument of an `async fn`. A task that never starts would drop it (5.3). An `async fn` may create one in its body.
- A cancellation ends a task at a suspension point. A linear value may be live there only when an `errdefer` action (4.4) consumes it.
- Export the attribute with the type. Adding or removing it breaks compatibility (11.4).

Consuming a handle says nothing about a device. Loans, finalization and quarantine of submitted work follow 5.3 alone.
