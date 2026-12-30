# Names of the standard library in the first release

Part of the [Medusa specification](../specification.md). This chapter gives names and signatures. The meaning stands in the clause named beside them. What [the first release leaves out](first-release.md#standard-library) is missing here on purpose.

**How to read it.** `T`, `K`, `V`, `U` and `E` are type parameters. `write` or `owned` before a method is the access to its receiver, nothing means read. An operation that can fail has a form that returns `result` or an option. The plain form traps with a message (4.1). All indices and lengths are `int`. Names that the draft uses already are kept.

## Printing and formatting

Printable are numbers, `bool`, `char`, `str`, `unit`, and options, results, collections, tensors, records, enums, unions and distinct types whose parts are printable. A component is printable when it implements `std.text.Display`. `print`, interpolation and an unhandled `Err` of `main` need a printable value.

| Value | Printed as |
|---|---|
| `f64`, `f32`, `f16`, `bf16` | The fewest decimal digits that read back as the same value, always with a point or an exponent: `1.0`, `0.1`, `1e+16`. An exponent is used below `1e-4` and from `1e16` on. `nan`, `inf`, `-inf` |
| `bool` | `True`, `False` |
| `str`, `char` alone | Its text. Inside another value in double quotes with escapes |
| `option`, `result`, enum | `Some(3)`, `None`, `Err(Overflow)`, `Failed(code=2)` |
| Record | `Point(x=1.0, y=2.0)` |
| List, set, dictionary, tuple | `[1, 2]`, `{1, 2}`, `{"a": 1}`, `(1, "x")`. An empty set is `set()` |
| Tensor | Nested lists. Above 1,000 elements (proposed) the first and last three of each axis with `...` between them |

A format suffix is `[[fill]align][+][0][width][.precision][kind]`. `align` is `<`, `>` or `^`. Numbers stand right by default, all else left. `kind` is `d`, `x`, `X`, `b` or `o` for integers, `f` or `e` for floating values. Precision needs a floating value and rounds to nearest, ties to even, on the exact value. Another suffix is a compile error.

## Prelude functions

| Signature | Clause |
|---|---|
| `print(*values: printable, sep: str = " ", end: str = "\n")`, to standard output | 1.N2 |
| `assert(condition: bool)`, `debug_assert(condition: bool)`, `panic(message: str)` | 4.1 |
| `sum`, `mean`, `median`, `min`, `max`, `variance`, `std` `(values, /, *, axis=all, keepdims=False, nan_policy=propagate, accum=default)`. `variance` and `std` also take `ddof: int = 0` | 10.1 |
| `try_sum`, `try_mean`, `try_median`, `try_min`, `try_max`, `try_variance`, `try_std`, the same with `result[..., StatsError]` | 10.1 |
| `min(a, b, /)`, `max(a, b, /)` for two values of one ordered type | 10.1 |
| `len(x) -> int`, `byte_len(text: str) -> int`, `numel(x) -> int` | 1.11, 10.1 |
| `map(values, f) -> list[U]`, in order | 1.20 |
| `get(values, index) -> ref[T]?`, also with a key of a `dict` | 1.15 |
| `parse[T](text: str) -> result[T, ConversionError]` for numbers, `bool` and `char`, without spaces around it | 4.2 |
| `chars(text) -> list[char]`, `bytes_of(text) -> slice[u8]`, `graphemes(text) -> list[str]` | 1.11 |
| `linspace(start, stop, count: int) -> tensor`, both ends included | 1.7.1 |
| `broadcast_to(x, shape)`, a read-only view | 2.5 |
| `fma(a, b, c)`, `ceil_div(a, b)`, `trunc_div(a, b)`, `rem(a, b)` | 1.10, 1.2.7 |
| `is_close(a, b, *, rel=1e-9, abs=0.0) -> bool`, `eq_elements(a, b)` | 1.18 |
| `drop(owned x)`, `box(owned x) -> box[T]`, `pin(owned x) -> pin[T]` | 3.10, 3.12 |
| `split_at_mut(write xs, at: int) -> result[tuple[slice[write T], slice[write T]], BorrowError]` | 3.5 |
| `try_borrow_regions(write xs, *ranges) -> result[tuple[...], BorrowError]`, one view for each range | 3.5 |
| `replace_fields(owned record_value, **fields) -> result[R, tuple[R, ConstraintError]]`, the old value comes back on failure | OOP.5 |
| `project[Base](owned derived) -> Base` | OOP.9 |
| `typeof(x)`, `sizeof(T)`, `alignof(T)`, `bitcast[T](x)` | 2.8 |

`checked`, `wrapping` and `saturating` each have `add`, `sub`, `mul`, `neg` and `pow`. `checked` also has `div`, `floor_div`, `mod`, `shl` and `shr` and returns `result[T, ArithmeticError]` (1.2.4). `memory.overlaps(a, b) -> bool` (1.18).

## Errors

| Type | Variants |
|---|---|
| `ArithmeticError` | `Overflow`, `DivisionByZero`, `InvalidShift`, `NegativeExponent` |
| `ConversionError` | `OutOfRange`, `Inexact`, `NotFinite`, `InvalidText(position: int)` |
| `ConstraintError` | `Rejected(type_name: str, predicate: str)` |
| `BorrowError` | `OutOfBounds`, `Overlap`, `InUse`, `Inconclusive` |
| `StatsError` | `Empty`, `TooFew(count: int, ddof: int)`, `InvalidAxis(axis: int)`, `Overflow` |
| `DeviceError` | As in [6.5](routing.md#65-fallback-and-failure): `TargetUnavailable`, `InvalidLaunch(reason: str)`, `OutOfMemory(bytes: u64)`, `SubmissionFailed(code: i32)`, `ExecutionFailed(code: i32)`, `KernelFault(operation: str, place: str, index: tuple[int, int, int])`, `DeviceLost(quarantined: bool)` |
| `std.memory.AllocError` | `OutOfMemory(bytes: u64)`, `InvalidLayout` |
| `std.io.IoError` | `NotFound`, `PermissionDenied`, `AlreadyExists`, `InvalidText(position: int)`, `Other(code: i32, message: str)` |

Later releases may add variants. A `match` over one of these types outside of `std` therefore needs an arm `case _`, and the compiler asks for it.

## Options and results

| Type | Methods |
|---|---|
| `option[T]` | `is_some()`, `is_none()`, `owned unwrap() -> T`, `owned ok_or(owned error: E) -> result[T, E]`, `owned map(f) -> U?` |
| `result[T, E]` | `is_ok()`, `is_err()`, `owned unwrap() -> T`, `owned ok() -> T?`, `owned map(f) -> result[U, E]`, `owned map_err(f) -> result[T, F]` |

## Text and collections

Every owning type has `copy()` when its elements can be copied, and `is_empty()`. `in` tests membership. Iterating a dictionary gives its keys.

| Type | Methods |
|---|---|
| `str` | `starts_with(part)`, `ends_with(part)`, `contains(part)`, `find(part) -> int?` as a byte position, `byte_slice(start, stop) -> result[str, ConversionError]`, `split(separator) -> list[str]`, `lines() -> list[str]`, `strip()`, `lower()`, `upper()`, `replace(old, new)`, `join(parts: list[str]) -> str`. `a + b` joins two strings into a new one |
| `list[T]` | `write append(owned x)`, `write insert(index, owned x)`, `write pop() -> T?`, `write remove(index) -> T`, `write replace(index, owned x) -> T`, `write swap(i, j)`, `write extend(owned other)`, `write clear()`, `write reverse()`, `write sort()` for ordered elements, stable, `write sort_by(less)`, `write reserve(count)`, `write try_reserve(count) -> result[unit, AllocError]` |
| `dict[K, V]` | `d[key]` traps when absent, `d[key] = value` inserts or replaces, `write insert(owned key, owned value) -> V?` gives the old value, `write remove(key) -> V?`, `keys()`, `values()`, `items()`, `write clear()` |
| `set[T]` | `write add(owned x) -> bool`, `write remove(x) -> bool`, `union(other)`, `intersection(other)`, `difference(other)`, `write clear()` |
| `buffer[T]` | `buffer[T].filled(count, value)`, `buffer[T].uninit(count) -> uninit_buffer[T]` |
| `uninit_buffer[T]` | `write put(index, owned x)`, `owned into_initialized() -> buffer[T]`, `owned try_into_initialized() -> result[buffer[T], uninit_buffer[T]]` |
| `slice[T]` | `copy() -> list[T]`, `stride() -> int` |
| `shared[T]`, `weak[T]` | `share()`, `upgrade() -> shared[T]?` (3.7) |

`std.iter` has the traits `Iterator` with `type Item` and `write fn next() -> Self.Item?`, and `Iterable` with `type Item`, `type Iter` and `fn iter() -> Self.Iter`. A `for` loop accepts a component that implements either. `Ordered` requires `fn compare(other: Self) -> int`, `Display` requires `fn display() -> str`.

## Tensors

`tensor.zeros[T](shape)`, `tensor.ones[T](shape)`, `tensor.full[T](shape, value)`, `tensor.from_list[T](values)` for rank one, `tensor.from_rows[T](rows)` for rank two.

| Member | Meaning |
|---|---|
| `x.shape`, `x.rank` | A tuple of `int`, or a list when the rank is erased, and an `int` |
| `x.reshape(shape)`, `x.reshape_copy(shape)`, `x.transpose()` | View, copy, view with reversed axes (2.4) |
| `x.copy()`, `x.item()`, `x.to_list()` | Independent tensor, the only element, a list for rank one |

## Mathematics

`std.math` has `PI`, `E`, `INF`, `NAN`, `abs`, `sqrt`, `floor`, `ceil`, `trunc`, `round`, `exp`, `log`, `log2`, `log10`, `sin`, `cos`, `tan`, `asin`, `acos`, `atan`, `atan2`, `sinh`, `cosh`, `tanh`, `hypot`, `floor_div`, `floor_mod`, `is_nan`, `is_finite`, for `f32` and `f64` and elementwise for tensors. `log` of a negative number is NaN. No function of this list traps.

| Functions | Error on the CPU, all modes |
|---|---|
| `abs`, `sqrt`, `floor`, `ceil`, `trunc`, `round`, `fma` | Correctly rounded |
| The others and floating `**` | At most 2 units in the last place, measured over all `f32` values and 10,000,000 random `f64` values for each function |
| `sum`, `mean`, `@` in `standard` mode | At most `count * eps * sum of absolute values`, with `eps` of the accumulator |

A kernel may use arithmetic, comparisons, `abs`, `sqrt`, `fma`, `floor`, `ceil`, `trunc`, `round`, `min` and `max`. The other functions are reported as unsupported in kernels until milestone B.

## Raw memory

The draft names these operations in [3.11](ownership.md#311-representation-pointers-and-unsafe-operations) but spells only `p[]`. The library itself is written with them from M7 on. `alloc`, `free`, `raw_slice` and `raw_slice_write` stand in `std.memory`.

| Operation | Meaning | `unsafe` |
|---|---|---|
| `ptr[T].null() -> ptr[T]`, `p.is_null() -> bool` | The null pointer, and the test for it | No |
| `bitcast[ptr[U]](p) -> ptr[U]` | The same address and provenance for another type. The alignment must fit when it is used | No |
| `alloc[T](count: int) -> result[ptr[T], AllocError]` | Room for `count` values, aligned for `T` and not initialized | No |
| `free[T](p: ptr[T], count: int)` | Gives the room back, with the `count` of `alloc`. Drops no value | Yes |
| `p.offset(count: int) -> ptr[T]` | `count` elements forward, or back when negative, within the allocation or one past it | Yes |
| `p[]` | The value in its place. Reading copies a copyable value, assigning drops the old value first | Yes |
| `p.put(owned value: T)` | Stores into memory that is not initialized, and drops nothing | Yes |
| `p.take() -> T` | Moves the value out. The memory is not initialized afterwards | Yes |
| `p.drop_value()` | Drops the value where it lies, without moving it | Yes |
| `p.move_from(source: ptr[T], count: int)` | Moves `count` values from `source`. The two areas may overlap. What only `source` covered is not initialized afterwards | Yes |
| `raw_slice[T](p: ptr[T], length: int) -> slice[T]`, `raw_slice_write[T](p: ptr[T], length: int) -> slice[write T]` | A view of `length` values | Yes |

The checker cannot see what a loan of `p[]` or a raw slice borrows from. A function that returns one names the owner with `where return borrows` (3.2.1), and `inspect --compiler` lists this as `assumed`. A kernel cannot use `ptr[T]`. A pointer to a value that already exists, for foreign functions, comes with milestone C.

## Tasks and synchronization

| Name | Signatures | Clause |
|---|---|---|
| Join handle of `spawn` | `cancel()` requests cancellation, `owned join_status() -> task[JoinStatus[T]]` with `Completed(value: T)` and `Cancelled` | 5.1 |
| Event of `launch` | `cancel()` cancels this launch only and takes effect at once, as if the task had observed it (5.3). Awaiting it then gives the cancellation to the task, as with a child. `owned join_status() -> task[JoinStatus[result[unit, DeviceError]]]` gives it as a value instead. A device that is lost afterwards gives `Completed(Err(DeviceLost))`, so that the program learns of quarantined storage | 5.3 |
| `std.task` | `async sleep(duration)`, `async checkpoint()` observes a pending cancellation, `async run_blocking(f) -> T` in a bounded pool | 5.1 |
| `std.task`, racing | `async timeout(limit: Duration, owned work: task[T]) -> result[T, Elapsed]`, `async race(owned tasks: list[task[T]]) -> T`, `async first_ok(owned tasks: list[task[result[T, E]]]) -> result[T, list[E]]` | 5.1.1 |
| `atomic[T]` | `atomic(value)`, `load(order=seq_cst)`, `store(value, order=seq_cst)`, `swap`, `fetch_add`, `fetch_sub`, `fetch_and`, `fetch_or`, `fetch_xor` `(value, order=seq_cst) -> T`, `compare_exchange(expected, desired, success=seq_cst, failure=seq_cst) -> result[T, T]` | 5.4 |
| `mutex[T]` | `mutex(owned value)`, `lock()` and `try_lock() -> guard?` for `with m.lock() as value:` | 3.9 |
| `rwlock[T]` | `rwlock(owned value)`, `read()`, `write()`, `try_read()`, `try_write()` | 3.9 |
| `cell[T]` | `cell(owned value)`, `get()` for copyable values, `set(owned value)`, `replace(owned value) -> T`, `try_borrow()` and `try_borrow_write() -> result[guard, BorrowError]` for `with c.try_borrow()? as value:`, where the end of the guard ends the borrow | 3.9 |
| `std.sync.channel[T](capacity)` | Gives `(Sender[T], Receiver[T])`. `Sender`: `async send(owned value) -> result[unit, Closed[T]]`, `try_send`, `share()`, `close()`. `Receiver`: `async receive() -> T?`, `try_receive()`. `Closed` gives the value back | 5.4 |

Cancelling the task that awaits an event has the same effect on the launch as `cancel()` on the event.

## Memory, files, time and the environment

| Module | Names |
|---|---|
| `std.memory` | `Arena()` with `place(owned value) -> ref[write T]` (`where return borrows self`), so that several values can be in use, and `write reset()`. An arena has no `Sync`, `try_alloc[T](count) -> result[uninit_buffer[T], AllocError]`, `overlaps` |
| `std.fs`, blocking | `read_bytes(path) -> result[bytes, IoError]`, `read_text(path) -> result[str, IoError]`, `write_bytes(path, data)`, `write_text(path, text)`, `exists(path) -> bool`, `list_dir(path) -> result[list[str], IoError]`, `remove_file(path)`. Writing makes the file complete or leaves the old one |
| `std.io`, asynchronous | `read_bytes`, `read_text`, `write_bytes`, `write_text` with the same types |
| `std.io` | `eprint(...)` like `print` to standard error, `read_line() -> result[str?, IoError]` from standard input |
| `std.time` | `Duration` with `seconds(x: f64)`, `millis(x: int)`, `as_seconds() -> f64`. `Instant.now()` and `elapsed() -> Duration`, monotonic |
| `std.env` | `args() -> list[str]` without the program name, `var(name) -> str?` |
| `std.compute` | `devices() -> list[DeviceInfo]` with `index: str` such as `gpu.nvidia[0]`, `name: str`, `memory: u64`, `capability: str`, `level: str` (12.2.1) |
| `std.test` | `reach(name: str)` marks that a run came by, with a literal name (11.2.4). Outside of `medusa test` it does nothing |

`Arena.place` and the borrows of `cell` have the effect `interior`, `print` and file functions the effect `io`, `Instant.now` the effect `clock` (3.2.1).
