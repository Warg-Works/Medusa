# What the first release leaves out

Part of the [Medusa specification](../specification.md). The first release is milestone A, gates 1 to 4. **Every rule of chapters 0 to 11, the object model and the grammar belongs to it, unless this page names it as later.** User interfaces (UI) are later as a whole.

## Later constructs

The front end parses and formats all of the grammar. The checker reports these constructs as unsupported at their place, with the milestone, and exits with 1.

| Clause | Later | Milestone |
|---|---|---|
| 1.2.8, 10.3.1 | FP8 types and quantization | D |
| 1.16, 5.2 | `on gpu` in a comprehension or a parallel loop | B |
| 1.21 | Declarative blocks | H |
| 5.2 | Local executors | H |
| 2.6 | `tiled`, `sparse` and `packed` layouts, custom mappings | B |
| 2.7 | `device=` in a tensor type, `to(device)`, `move_to(device)` | B |
| 6.1 | `target=gpu`, `on gpu` regions, `@target` variants, `@no_transfer` | B |
| 6.1 | `@priority` | H |
| 6.6 | `@jit` | F |
| 7.2 | `launch` in a build for Windows, `launch` on a target other than `gpu` or `gpu.nvidia` | B, E |
| 7.2 | Kernel parameters other than tensors of numbers or `bool`, for reading or `write`, and single numbers and `bool`, for reading or `copy`. Records, tuples, `vec`, `array` and `slice` stay possible inside a kernel | B |
| 7.3 | Subgroup operations | B |
| 7.1 | Functions of `std.math` in a kernel, except those listed in [mathematics](standard-library.md#mathematics) | B |
| 7.5 to 7.7 | Shader stages and graphics | D, E |
| 8.2, 8.4, 8.5 | `comptime`, `@reflect`, `@proc_macro`, `std.syntax`, `std.eval` | F |
| 9.1, 9.3 | `extern`, `@link`, `std.ffi`, model files | C |
| 9.2 | Python | C |
| 10.3 | Seeded sampling, `std.random`, dataframes, `std.data` | C |
| 10.4 | `std.grad` | C |
| 10.5, 10.6 | `std.ml`, `std.distributed` | G |
| OOP.15, OOP.16 | `impl` blocks, `@label`, `@specializes` | C |
| 0.2 | The check that a packaged program needs no newer system symbols. The programs themselves keep the baseline | C |
| 1.18, 2.6, 6.5 | Everything that is reported in the execution plan or the memory plan | B |
| 11.4 | The comparison of public interfaces between versions, migrations of editions | C |
| 11.2.7 | `@compare` | B |
| 11.2.5 | `@budget` on a function that is no test or benchmark, and its limits for devices | B |
| 10.2.1 | `std.service` | C |
| 11.2.8 | `test --affected` | F |
| UI.17 | `run --reload` | H |

## Standard library

The user accepted this split with the requirements.

| Part of 10.2 | First release | Later |
|---|---|---|
| Core | All but `std.ffi` | `std.ffi` C |
| Host | Allocation, text, collections, sorting, math, time, reading and writing files, console, synchronization, tests, diagnostics | SIMD, processes, network, serialization C, `std.eval` F |
| Scientific | `std.tensor` without sampling and quantization, `std.stats` | `std.linalg`, `std.data`, `std.random` C |
| Device | `std.compute` with discovery, launches and events for NVIDIA | Profiling B, `std.graphics` D |
| Compiler, ML, user interfaces, optional parts | None | As their clauses above. Database and format connectors C |

## What runs where

- `target=hybrid`, also when nothing is said, and `target=cpu` run all tensor and parallel code on the CPU. Only `launch` uses the GPU, and only on Linux. `target=cpu` still rejects a launch (PLN04).
- Every tensor lives in host memory. A launch copies its arguments to the device. For a `write` parameter the runtime copies the result back before the event completes. Both copies belong to the submitted work and follow 5.3. When a submitted launch fails or is cancelled before the commit, the tensors of its `write` parameters are invalid, also when the copy back had not begun. They become valid again by complete reinitialization.
- There is no placement planner. Costs, profiles and ties (6.2 to 6.4) begin with milestone B.

## Commands and settings

| Command or setting | First release |
|---|---|
| `new`, `init`, `check`, `check --prove`, `build`, `run`, `fmt`, `lint`, `doc`, `test`, `bench`, `lsp` | Yes |
| `inspect --types`, `inspect --compiler` | Yes |
| `inspect --execution-plan`, `inspect --memory-plan` | B |
| `inspect --shaders` | D |
| `add`, `remove`, `update`, `package`, `publish` | C |
| `host` | `x86_64-linux` and `x86_64-windows`. `x86_64-none` in C |
| `compute`, `gpu_backends` | Known values of later releases are reported as unavailable with a warning, and the build goes on with the others. An empty rest is a configuration error |
| `amd`, `graphics` | Known values are ignored with a warning |
| `default` | `hybrid` and `cpu`. `gpu` in B |
| `profile = "core"` | Checked. Programs without an operating system in C |
| `jit`, `source_eval`, `distributed` | Only `false` |
| `[features]` | Yes, without dependencies |
| `[dependencies]`, `[registries]`, `[permissions]`, `library` | Only empty or absent. C, macros in F |

A command or setting that this release does not have is a configuration or invocation error: name it as unsupported and exit with 2. An unknown one is reported as unknown, also with 2. A test with `@test(target=gpu.amd)` is checked and then skipped.
