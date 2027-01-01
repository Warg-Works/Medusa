# Exact formats and interfaces

Part of the [Medusa specification](../specification.md). Everything here has a version number. A reader refuses a higher one than it knows. Before 1.0.0 a change raises the number and stands in the changelog.

## Diagnostics

Diagnostics go to standard error. Reports of `test`, `bench`, `inspect`, `check --prove` and `lint` go to standard output. `--json` turns both into JSON Lines, one object in each line, in UTF-8. The text form of a diagnostic:

For this file `src/main.dusa`

```medusa
fn main():
    num: int = 5
    old = borrow read num
    num = f32(num)
    print(old)
```

the text form is

```text
error[M3102]: Cannot replace num while old borrows it
  --> src/main.dusa:4:5
   |
 4 |     num = f32(num)
   |     ^^^^^^^^^^^^^^
  loan begins  src/main.dusa:3:11  old = borrow read num
  last use     src/main.dusa:5:11  print(old)
  cause: A replacement ends the old value, which old still reads.
  help: Move the conversion after the last use of old.
```

and the same as JSON, broken here for reading:

```json
{"schema": 1, "kind": "diagnostic", "code": "M3102", "severity": "error",
 "message": "Cannot replace num while old borrows it",
 "cause": "A replacement ends the old value, which old still reads.",
 "span": {"file": "src/main.dusa", "start": {"line": 4, "column": 5, "offset": 58}, "end": {"line": 4, "column": 19, "offset": 72}},
 "related": [{"label": "loan begins", "span": {"file": "src/main.dusa", "start": {"line": 3, "column": 11, "offset": 38}, "end": {"line": 3, "column": 26, "offset": 53}}},
             {"label": "last use", "span": {"file": "src/main.dusa", "start": {"line": 5, "column": 11, "offset": 83}, "end": {"line": 5, "column": 14, "offset": 86}}}],
 "help": [{"message": "Move the conversion after the last use of old.", "edits": []}]}
```

- Lines and columns begin at 1. A column counts Unicode scalars, `offset` counts bytes of the file from 0. `end` is the first place after the span. Files are relative to the package, with `/`.
- `severity` is `error`, `warning` or `note`. A diagnostic without a place in a file, such as ABI01, has `"span": null` and names its subject in the message.
- Without a place in a file the text form has no lines between the message and `cause`. Further lines of a cause or a help begin with four spaces. A missing cause is `"cause": null`.
- `edits` holds `{"span", "text"}`. A tool may apply them only together.
- The last line is `{"schema": 1, "kind": "summary", "errors": 1, "warnings": 0, "exit": 1}`.
- Order: by file, then place, then code. A message without a place comes first. At most the first 100 errors and 100 warnings are shown, and the summary counts all. The text form then ends with a line such as `150 more errors are not shown.`
- A span over several lines is marked to the end of its first line, and an empty span with one `^`. Control characters of the source, such as tabs, are shown as one space each.
- Color appears only on a terminal, never with `NO_COLOR` set, and never carries meaning alone.

| Kind of report | Fields besides `schema` and `kind` |
|---|---|
| `test` | `name`, `result` (`passed`, `failed`, `skipped`), `reason`, `millis`, `level` or null. Generated tests and tests with `schedules` add `trials`, `seed`, and after a failure `input` as source text and `replay` as path. A failed budget adds `counter`, `limit`, `count` and `span` |
| `bench` | `name`, `samples`, `median_ns`, `p95_ns`, `spread_ns` (distance between the quartiles), `heap_allocations`, `heap_bytes`, `buffer_copies`, `copied_bytes` of one sample, and with `--compare` a `baseline` with the same fields |
| `property` | `name`, `span`, `verdict`, `reason`, `arguments`, `call_path` (11.2.1) |
| `condition` | `function`, `specialization`, `operation`, `span`, `condition`, `state` (`proven`, `guarded`, `assumed`), `reason`, `depends_on` (11.2.2) |
| `interface` (`inspect --types`) | `name`, `span`, `signature` as source text, `access`, `lifetimes`, `effects`, `errors`, `math`, `targets` |
| `versions` (first line of `inspect --compiler`) | `medusa`, `abi`, `ir`, `runtime`, `llvm`, `targets`, `mode` (`aot`), `artifacts` as list of path and kind |

| Codes | Area |
|---|---|
| M1000 to M1999 | Characters, tokens, indentation, grammar |
| M2000 to M2999 | Names, types, numbers, shapes, inference |
| M3000 to M3999 | Access, loans, moves, initialization, unsafe |
| M4000 to M4999 | Records, components, traits, overloads, generics |
| M5000 to M5999 | Tasks, threads, synchronization |
| M6000 to M6999 | Targets, kernels, devices, native backend |
| M7000 to M7999 | Property checks |
| M8000 to M8999 | Manifest, modules, commands, constructs of a later release |
| M9000 to M9999 | Internal faults |

A code is never used again for something else. `crates/report/codes.toml` lists each code with its meaning and an example. The website shows this list.

`medusa doc` writes one HTML page for each module to `target/doc/<module path>.html` and an `index.html`, without scripts and readable without a network.

## Between Rust and C++

One header, `native/include/medusa_backend.h`, in C11. Rust owns `md_view` inputs until the call returns. The library owns `md_output` until `md_output_release`. No C++ exception and no Rust panic crosses.

```c
#define MD_ABI_VERSION 1u
#define MD_IR_VERSION  1u

typedef struct { const uint8_t *data; size_t len; } md_view;
typedef struct md_output md_output;

typedef enum {
    MD_OK = 0, MD_VERSION = 1, MD_UNSUPPORTED = 2, MD_INVALID_IR = 3,
    MD_FAILED = 4, MD_INTERNAL = 5
} md_status;

typedef struct {
    uint32_t struct_size;   /* sizeof(md_info) of the caller */
    uint32_t abi_version, ir_version;
    uint32_t llvm_major, llvm_minor, llvm_patch;
    uint32_t has_x86_64, has_nvptx;
} md_info;

typedef struct {
    uint32_t struct_size;
    uint32_t abi_version, ir_version;
    md_view  triple;        /* x86_64-unknown-linux-gnu, x86_64-pc-windows-msvc, nvptx64-nvidia-cuda */
    md_view  cpu;           /* x86-64-v2, sm_75 */
    uint32_t optimize;      /* 0 to 3 */
    uint32_t debug_info;    /* 0 or 1 */
    md_view  module;        /* MLIR text in UTF-8 */
    void   (*progress)(void *user, md_view step);  /* may be NULL */
    void    *user;
} md_request;

md_status md_query(md_info *info);
md_status md_compile(const md_request *request, md_output **output);
md_view   md_output_artifact(const md_output *output);     /* object file or PTX */
md_view   md_output_metadata(const md_output *output);     /* JSON, below */
md_view   md_output_diagnostics(const md_output *output);  /* JSON Lines as above */
void      md_output_release(md_output *output);
```

- `md_compile` compares both versions before it reads any other field, and gives `MD_VERSION` without an output (ABI01). With another status than `MD_OK` and `MD_VERSION` the output holds diagnostics and an empty artifact.
- `progress` is called before work on each function and before each pass over the whole module, with `function <symbol>` or `pass <name>` as `step`. It must not call back into the library, and `step` is valid only during the call.
- Calls from several threads are allowed. Each has its own MLIR context.
- `medusa` makes this call in a child process that it starts from its own file. The child writes each `step` to a pipe before the work on it starts. A crash or an abort inside LLVM is then an internal fault with exit 3 that names the last function, and the pass if there is one. Nothing is published (CLI16). Only this child opens the native library, at `../lib` from the folder of `medusa` (D-26).

**The module** is MLIR in its generic text form. It uses `builtin`, `func`, `cf`, `arith`, `math`, `memref`, `gpu`, `nvvm` and `llvm`, and the dialect `medusa` for what these cannot say. Rust writes the text at the very end from its own plan, so the text is never the plan. Floating constants are written as hexadecimal bit patterns, because MLIR reads decimals through `f64`. Every operation has a location `file:line:column`.

| Operation of `medusa` | Meaning |
|---|---|
| `medusa.guard` | Condition, guard ID, failure block. On the CPU the failure block ends in `medusa.trap` |
| `medusa.kernel_guard` | The same for a kernel. When the condition is false it records the fault (below) and skips the operation. A skipped read, division or checked arithmetic gives zero. The lane goes on, so every barrier is still reached |
| `medusa.access` | Marks one access with its own ID, its region, read or write, and the guard IDs that it depends on |
| `medusa.trap` | Ends the program with the check, values and place of 4.1. Its place is a constant of the program |
| `medusa.loan_end`, `medusa.drop` | Order of releases and cleanup |
| `medusa.kernel` | Kernel entry with workgroup, bindings and the slot for faults |
| `medusa.mode` | Numerical mode of a function or region (1.2.7) |

The attribute `medusa.contract` on the module names the entry points, their access, effects, required capabilities and numerical mode.

**The metadata:**

```json
{"schema": 1, "kind": "object", "triple": "x86_64-unknown-linux-gnu", "llvm": "23.1.8",
 "entries": [{"symbol": "main", "signature": "(i32, ptr) -> i32", "mode": "standard"}],
 "capabilities": ["x86-64-v2"],
 "guards": ["Gradebook.average#0/g3", "main#0/g1"],
 "accesses": [{"id": "Gradebook.average#0/a2", "region": "self.student.grades[]", "kind": "read",
               "guards": ["Gradebook.average#0/g3"]}],
 "bindings": []}
```

Each kernel is a module and an artifact of its own, with one entry, so `guards`, `accesses` and `bindings` belong to that kernel. `kind` is then `ptx`. The parameters of `scale_kernel` in 7.2 become:

```json
"bindings": [{"slot": 0, "name": "x", "type": "f32", "rank": 1, "access": "write"},
             {"slot": 2, "name": "factor", "type": "f32", "rank": 0, "access": "copy"},
             {"slot": 3, "name": "", "type": "faults", "rank": 0, "access": "write"}]
```

A tensor takes one slot for its address on the device and one `i64` for each size, so `x` has slots 0 and 1. The runtime copies it without gaps in row-major order, so there are no strides. A number or `bool` is passed by value, `bool` as one byte. Other parameters have no slots, because the first release does not take them ([row 7.2](first-release.md#later-constructs)). The last slot is always the address of the fault record.

- An entry is a symbol that the linker sees. Its signature is written from the types that LLVM receives, such as `(i32, ptr) -> i32` for the generated `main`. The symbol of a function written in Medusa is its name and specialization, such as `pick#0`.
- A guard ID is function, number of the specialization, and number of the guard. Access IDs use `a` in place of `g`. Rust keeps the source span of each ID, so the IDs are the source mapping of 12.1.1.
- Rust removes the checks that it has proven before it writes the module. In the first release MLIR only converts and runs no pass that folds, inlines or removes code. C++ collects guards and accesses from the LLVM IR that these conversions give, before LLVM optimizes it. The two sets of IDs must equal the planned ones. Copies of one ID count once in them.
- C++ does not repeat what Rust asked for. An access lists every guard that each path from the entry of its function to it has passed on the success edge, no matter which copy of the guard. For a guard without copies this means that its success edge dominates the access. An access with several copies lists only the guards that hold for every copy. When a planned guard is missing there, the validator rejects the artifact, also when the guard itself still exists (ABI02). More guards for an access than planned are allowed.
- An access relies only on guards of its own function in the module. Rust therefore decides this after it has split bodies, such as those of a `parallel for`, a closure or a task at its `await`. A check outside does not count there, so Rust writes the check again inside, unless it is proven.
- The IDs travel as attributes `medusa.id` on the branch of a guard and on each load, store or call that is an access. The dialect `medusa` translates them into metadata of the LLVM instructions, for the CPU and for kernels. An attribute that has no such translation would be lost without a message, so a test compares the IDs before and after for every kind of operation. Conversions of `memref` in LLVM 23.1 lose it (tried in M1). Rust therefore writes a guarded access as `llvm.load`, `llvm.store` or `llvm.call`, and functions as `llvm.func`, until a module brings its own conversion for another operation.
- What LLVM does afterwards, for objects and for PTX, is trusted and covered by differential tests ([assumptions](../specification.md#assumptions)).

**The fault record of a kernel** has one unsigned 64-bit number for each entry of `guards`, in that order. The runtime fills it with ones. A failing check lowers its number to its own linear logical index by an atomic minimum. After success the runtime reads the record. The first guard whose number changed gives operation and place, and the number gives the index, which is thus the lowest that failed (7.4). This holds in every numerical mode. A passing check writes nothing.

## Between program and runtime

Compiled code calls the runtime through C functions named `md_rt_`. This interface is internal: compiler, library and runtime of one release belong together. Each object refers to the symbol `md_rt_version_1`, so that another runtime fails at linking.

Only modules of `std` may declare such a function, as `@runtime("md_rt_write") fn write_raw(...) -> i32` without a body. The parser accepts a function without a body after this attribute, as it does in `extern` blocks, and the checker takes the written signature as the contract. Outside of `std` `@runtime` is an unknown attribute.

The same holds for `@owns(T)` on a component of `std` such as `list[T]`. It says that the memory behind the raw pointers of the component belongs to it and holds values of `T`, so that it has `Send` and `Sync` when `T` has them (5.2). Without it no collection could move to another thread.

| Value | Layout. Every field is aligned as in C, every length is an `i64` in elements |
|---|---|
| `bool`, `char`, `unit` | One byte 0 or 1, `u32`, nothing |
| `str`, `bytes` | Address, length, capacity. Capacity 0 means constant data that is never freed |
| `list[T]` | Address, length, capacity. Capacity 0 has no storage |
| `buffer[T]`, `box[T]` | Address and length, address |
| `slice[T]` | Address, length, stride in elements |
| `ref[T]`, `ptr[T]` | Address. A null `ptr[T]` is 0 |
| `option[T]`, `result[T, E]`, enum, union | A `u32` with the number of the variant in the order of declaration (`None` 0, `Some` 1, `Ok` 0, `Err` 1), then room for the largest payload at its alignment. An enum with a declared integer type (2.3) is only that integer |
| Record, component, tuple | The fields in the order of declaration. Inherited data comes first |
| `tensor[T, shape]` | Owned address, aligned address, offset, sizes, strides, as MLIR describes a `memref` of that rank |
| `dyn` trait | Address of the value and of a table with drop, size, alignment and then the methods in the order of declaration |
| `fn` value | Address of the captures and of a table with drop, size, alignment, call |
| Task, join handle, event, channel end | Address of an object of the runtime |
| `dict`, `set`, `shared`, `weak` | Written in Medusa from the parts above |

The `md_rt_` functions take and return only integers, floating values and addresses, so the C ABI of Linux and Windows needs no rule for structures. Between functions written in Medusa every value with more than one field goes by address, and such a result is written to an address that the caller passes first. Rust writes this into the module, and C++ changes no signature. An `owned` argument belongs to the callee from the call on, any other stays with the caller.

```c
/* check is the message, with {} for each value in order, such as "index {} is out of range for length {}" */
typedef struct { const char *check, *operation, *file; uint32_t line, column; } md_rt_place;
typedef struct { uint32_t kind; uint64_t bits[2]; } md_rt_value;   /* kind: 0 i64, 1 u64, 2 f64, 3 bool, 4 char, 5 i128, 6 u128 */

_Noreturn void md_rt_trap(const md_rt_place *place, const md_rt_value *values, uint64_t count);
void    *md_rt_alloc(uint64_t size, uint64_t align);               /* NULL when there is no memory */
void     md_rt_free(void *data, uint64_t size, uint64_t align);
int32_t  md_rt_write(uint32_t stream, const uint8_t *data, int64_t len);   /* 1 output, 2 errors; 0 or error code */
/* type: 0 f64, 1 f32, 2 f16, 3 bf16, bits right-aligned. form: 0 shortest, 1 'f', 2 'e'.
   precision: digits after the point, -1 for the default. Returns the length, or minus the needed room. */
int64_t  md_rt_format_float(uint64_t bits, uint32_t type, uint32_t form, int32_t precision, uint8_t *out, int64_t room);
int32_t  md_rt_main(int32_t argc, char **argv, int32_t (*entry)(void));    /* called by the generated main */
```

These are enough until the first part of the library (M8). Later modules add a group each and list it here before it is written: files, time and environment (M11), threads and locks (M14), tasks (M18), launches (M19). A failure is a returned code, never an exception or a panic. A panic inside the runtime ends the program like a trap and names itself an internal fault.

A trap writes its message in one piece to standard error, and then aborts:

```text
trap: index 3 is out of range for length 3, in values[index]
  --> thin.dusa:2:12
```

Each `{}` of the check takes the next value: a number in decimal, `True` or `False`, or the character itself. The first of the two `bits` is the lower half.

## Between runtime and driver

One Rust trait with two implementations in the first release: `nvidia`, which loads `libcuda.so.1` at the start of a program that needs it, and `simulated`, which plays traces.

| Call | Result |
|---|---|
| `devices()` | Identity, name, memory, capability, evidence level |
| `open(device)` | A context, or `TargetUnavailable` |
| `reserve(bytes)`, `free(memory)` | Device memory, or `OutOfMemory` |
| `submit(work)` | A ticket, or `SubmissionFailed` when the driver accepted no part of the work. When it accepted a part and refuses a later one, there is a ticket, and `poll` gives `Failed` after the accepted parts have stopped. `work` is the copies to the device with the prepared fault record, one kernel, and the copies back with the record |
| `poll(ticket)` | `Running`, `Succeeded`, `Failed(code)`, `DeviceGone`. Never waits on purpose. `Succeeded` with a changed fault record is a `KernelFault`. `Failed` means that the device has stopped. After `DeviceGone` the worker calls `teardown`, and `Unverified` leads to quarantine at once, without a cancellation (ASY09) |
| `teardown(context)` | `Verified` or `Unverified` |

- For each device one worker thread makes all driver calls, since any of them may block. A clock thread of the runtime, which calls no driver, starts and ends the stop timeout. When it ends while the worker is blocked, the clock thread quarantines the storage and completes the event. The worker takes work from the queue before it calls `reserve`. Taking it and removing it exclude each other, so a removal is either confirmed before the driver knows of the work, or it misses.
- `launch` never waits for a call of the driver. It checks grid, image and capabilities against what is known of the device and returns an event. Reservation and submission happen on the worker thread, so their errors always come from the event.
- A program that contains a `launch` or calls `devices()` loads the driver and opens its contexts before `main` begins. It waits for that at most as long as the stop timeout. A device that is not open by then is unavailable for the whole process, so `launch` can say `TargetUnavailable` at once.
- At most two operations (proposed) for each device are submitted at the same time (D-6).
- The interface is not designed for AMD or Vulkan yet. Milestones B and D may change it.
- A trace for `simulated` is a list of steps such as `start`, `finish success`, `refuse 999`, `hang`, `reset`. Traces come from paths through the state graph of the model. Before the runtime is built, the model gains the copies, a reset, a recorded fault and a refused submission, also one that arrives after a missed removal and one after quarantine. It also gains a second operation on the same device, which is quarantined while the first is being handed over and the other way round.

**On the reference machine** the GPU also drives the display, and the driver then stops kernels that run for several seconds. That is reported as `DeviceLost` without quarantine when the teardown is verified. The NVIDIA driver allows no new context in the same process after this error, so later launches find the device unavailable.

## Evidence of device results

`evidence/results.jsonl`, one line for each run, only added to:

```json
{"schema": 1, "case": "GPU02", "level": "hardware", "result": "passed", "date": "2027-03-01",
 "commit": "<full hash>", "machine": "Ryzen 7 5800X, RTX 3060", "system": "Fedora 45", "driver": "620.85.02",
 "inputs": "<SHA-256 over the runtime, planner, backend, driver and the case>"}
```

A result counts while `inputs` still matches the files. Otherwise the case is deferred until it runs again (EVD02). `python3 tools/dev.py evidence` lists each case with its needed level, reached level and state.

## Conformance cases as files

`cases/<ID>/` holds one or more `.dusa` files or packages and `case.toml`:

```toml
id = "OWN06"
requirement = "FR-11"
gate = 2
level = ""                      # needed evidence level, empty without a device

[[run]]
command = ["check", "main.dusa"]
exit = 1
codes = ["M3102"]               # in the order of the output
at = ["main.dusa:4:5"]          # place of each code
related = [["main.dusa:3:11", "main.dusa:5:11"]]
stdout = ""                     # exact, when named
```

More fields of a `[[run]]`, all optional:

| Field | Meaning |
|---|---|
| `machine` | `linux` (default), `windows-vm`, `fresh-fedora` |
| `env`, `stdin` | Variables and input of the command |
| `write` | Files to write before this run, with their text: how a source changes between two runs |
| `files`, `absent` | Files that must exist afterwards, with their exact text or `"*"`, and files that must not |
| `stderr` | Texts that must occur, in this order |
| `fault` | One planted fault: `drop-guard:<ID>`, `detach-access:<ID>`, `abort-in:<function>`, `abi-version:<number>`, `no-answer:<variable>`, `no-message:<variable>`. The last two make `check` lose the type of the value that this variable gets, or its message ([D-43](decisions/D-43.md)) |
| `trace` | File with the steps of the simulated driver |

The runner copies the folder without `case.toml` and starts Medusa there. When `codes`, `at` or `related` is named, it adds `--json` as the last argument and compares all of that kind, so `codes = []` means no message at all. What is not named is not compared, except `exit`, which is 0. An unknown field, a path that leaves the folder and a case without a run are mistakes in the case. A run that has not ended after 60 s failed.

What this cannot say, such as a race inside the runtime or a dialog with the editor, is a Rust test. Then `case.toml` has `test = "<crate>::<name>"` in place of `[[run]]`. The runner calls it, so every case has one entry point: `python3 tools/dev.py cases -- <ID>`. Without an ID all of them run. It ends with 1 when a case failed, and with 2 when a case is unknown or written wrong.

`fault` and `trace` need the **test build** of Medusa. It has the Cargo feature `testing`, reads `MEDUSA_TEST_FAULT` and `MEDUSA_TEST_TRACE`, and links the simulated driver in place of the real one. A release contains neither the feature nor the driver, and the packaging fails when it finds them.

## Language server

`medusa lsp` speaks the Language Server Protocol 3.17 over standard input and output. It offers full and incremental text synchronization, published diagnostics, hover, definition, formatting and document symbols, in UTF-16 positions and in UTF-8 where the client offers it. It checks 150 ms (proposed) after the last change. A result for an older text is dropped, never shown. An unknown request gets the error `MethodNotFound`. A package is the nearest folder upwards with `Medusa.toml`. Without one, each file counts as a single file (11.2).

## Manifest and lockfile

[11.1](tools.md#111-project-format) gives the keys. In the first release `medusa` writes no `Medusa.lock`. One that locks a package is reported as unsupported with exit 2. Its format comes with milestone C.

## Release archive

`medusa-<version>-x86_64-linux.tar.xz` with one folder:

| Folder | Content |
|---|---|
| `bin/` | `medusa` |
| `lib/` | The native library, the LLVM and MLIR libraries, `lld` with its libraries. All find each other by paths relative to their own place |
| `lib/medusa/` | The checked standard library, the runtime for Linux and Windows |
| `lib/sysroot/x86_64-linux/` | Start files, `libc.so.6` and link stubs of glibc 2.34, and the unwinder |
| `share/` | Licences of every part, the changelog |

Beside it lie `SHA256SUMS`, the build provenance of GitHub and `medusa-<version>.vsix`.
