# Projects and tools (11)

Part of the [Medusa specification](../specification.md). Clause numbers are fixed.

### 11. Projects and tools

Requirements · FR-9 · FR-10 · FR-18 · FR-21 · FR-22 · FR-34 · FR-38 · FR-39 · FR-40 · FR-60 · FR-61 · FR-62

#### 11.1 Project format

Use `.dusa` source files, `Medusa.toml` for package configuration and `Medusa.lock` for resolved dependencies. Module paths follow 8.1. Reserve `tests/`, `examples/` and `benches/` for test, example and benchmark sources. Write build artifacts to `target/`.

```toml
[package]
name = "gradebook"
version = "0.1.0"
edition = "2026"
# library = "shared"

[targets]
host = ["x86_64-linux", "x86_64-windows"]
cpu = "x86-64-v2"
compute = ["cpu", "gpu.nvidia", "gpu.amd"]
default = "hybrid"
gpu_backends = ["native", "directx12"]
nvidia = "7.5"
amd = ["gfx10-3-generic", "gfx11-generic", "gfx12-generic"]
graphics = ["vulkan", "directx12"]

[runtime]
profile = "host"
jit = false
source_eval = false
distributed = false
device_stop_timeout = 30

[profile.release]
optimize = 3
math = "standard"

[features]
default = []

[dependencies]
# charts = "1.2"
# shapes = { path = "../shapes" }
# codec = { git = "https://example.com/codec.git", rev = "<full commit hash>" }

[registries]

[permissions]
macros = []
build_extensions = []
```

`host` lists the platforms to build for, using the names in 0.2. Omission selects the build machine. Building for Windows on Linux needs the Windows SDK libraries, a compatible linker and the Medusa runtime for Windows. Report a missing one as a configuration error. The variable `MEDUSA_WINDOWS_SDK` names the folder with the libraries, in the layout that [xwin](https://github.com/Jake-Shadle/xwin) writes: `crt/lib/x86_64` with `libcmt`, `libvcruntime` and `oldnames`, `sdk/lib/ucrt/x86_64` with `libucrt`, `sdk/lib/um/x86_64` with `kernel32`, `ntdll`, `userenv`, `ws2_32`, `dbghelp`, `bcrypt` and `advapi32`. The message names the file that is missing. `cpu` is the lowest x86-64 level the program requires and defaults to `x86-64-v2`. Keep newer instructions behind guards (0.2). `library` under `[package]` builds `src/lib.dusa` for foreign hosts as `"shared"`, `"static"` or `"python"` (9.1.1 and 9.2).

`compute` lists allowed execution targets. Omission allows every target that the release supports. Report unavailable candidates. A hard requirement must have a legal implementation (6.1). The CLI may narrow the candidate set. `default` applies only when `main` omits its policy. `math` in a profile sets the mode in which the program begins (1.2.7). Omission selects `standard`. Profiles are `[profile.dev]`, the default, and `[profile.release]`, which `--release` selects. `optimize` ranges from 0 to 3 and defaults to 0 for `dev` and 3 for `release`. Overflow checks have no setting, because 1.2.4 applies to every build. Build flags cannot relax explicit source contracts. Development retains debug information. Release retains safety checks. Tests use reproducible seeds and report their target matrix.

`gpu_backends` selects GPU compute implementations for the vendors allowed by `compute`. `native` enables the NVIDIA and AMD backends. `vulkan` enables Vulkan compute on Linux and Windows. `directx12` enables Direct3D 12 compute on Windows. Omission selects `native`. Apply 6.2–6.3 across eligible variants and use list order to break ties on one device.

`nvidia` is the lowest NVIDIA compute capability to support. Its images also run on later GPUs. `amd` lists AMD targets by [LLVM processor name](https://llvm.org/docs/AMDGPUUsage.html#processors). An AMD image runs only on the chips its target covers. A generic target covers one chip family and may run slower than an exact target such as `gfx1100`. Omission selects compute capability 7.5 and every generic target of the pinned LLVM version. Treat a GPU without a compatible image as unavailable (6.5).

`graphics` lists candidate graphics backends (7.7). If omitted, use the UI.8 order for UI surfaces. Other graphics pipelines default to Vulkan on Linux and Vulkan followed by DirectX 12 on Windows. Skip incompatible candidates. Reject an unavailable required backend at build time when known.

The root package sets the `[runtime]` table. `profile` is `host` or `core` (0.4) and defaults to `host`. A `core` build rejects reachable Host services, and `x86_64-none` requires `core`. The three Host options default to `false`. `jit` retains specialization IR for `@jit` functions. `source_eval` links the checked evaluator. `distributed` links collective operations and the selected transports. `device_stop_timeout` is the number of seconds to wait for device work to stop after cancellation or a fault (5.3). It defaults to 30. Reject reachable uses of disabled evaluation or distributed services. Disabling JIT preserves baseline execution. Dependencies cannot enable these options.

`[package]` requires `name`, `version` and `edition`. A dependency names a registry version, a relative `path`, or a `git` address with the full commit in `rev` (11.3). `[features]` maps each optional feature to the features and dependencies it enables. `[registries]` maps names to registry addresses, and `publish` uses the entry named `default`. `[permissions]` lists the procedural macro providers and build extensions that may run, each pinned by package and content digest (11.3). Reject unknown keys.

#### 11.2 Command contract

| `medusa` command | Behavior |
|---|---|
| `new NAME`, `init` | Create or initialize a package without overwriting source. `new` on an existing folder is an invocation error. |
| `add NAME`, `remove NAME`, `update` | Report dependency changes and preserve unrelated resolutions |
| `check` | Validate types, access, effects, safety conditions (2.12) and targets without generating a binary |
| `check --prove NAME` | Check one property over all legal inputs after ordinary checking (11.2.1) |
| `build`, `run` | Build artifacts or build and execute locally |
| `fmt`, `fmt --check` | Write the layout of 1.N3, or report the first line of each file that deviates, exit with 1 and modify nothing. A file with errors is reported and stays as it is, and so does one that the user may not write. A formatted file is not written again. |
| `lint`, `doc` | Report suspicious constructs, exiting with 1 when there are any, or generate API documentation |
| `test [NAME]`, `bench [NAME]` | Run tests (11.2.3) or measure performance under 12.3, optionally limited to matching names. `test --seed N` and `test --replay FILE` (11.2.4), `bench --save NAME` and `bench --compare NAME` (11.2.5) |
| `inspect` | Select `--types` for interface contracts, `--execution-plan` or `--memory-plan` for 6.5 reports, `--shaders` for stage and binding maps, `--compiler` for artifacts and safety conditions (11.2.2) |
| `package`, `publish` | Create a local archive or explicitly submit it to the configured registry |
| `lsp` | Run the language server on standard input and output |
| `--version`, `--help` | Print the release and the versions of 11.2.2, or the commands, and exit with 0 |

`check`, `build`, `run`, `fmt` and `lint` also accept the path of one `.dusa` file outside of a package. They use the defaults of 11.1 and edition 2026, and write artifacts to the cache of the user instead of `target/`, except that `build` puts the finished program beside the source, prints its path and never replaces a file that it did not make. Such a file imports only `std`.

`--compute LIST` narrows the candidate targets of 11.1 for one command, as in `--compute cpu`. A package name begins with a lowercase letter, goes on with lowercase letters, digits and underscores, has at most 64 characters and is neither a reserved word nor `std`. Another name is an invocation error.

Provide human-readable diagnostics and versioned JSON. Include code, severity, source span, cause and related spans. Suggested fixes are optional. Exit with 0 on success, 1 on source, test or property-check failure, 2 on configuration or invocation errors and 3 on internal faults. After launch, `run` forwards the program's exit status. If a signal ends the program on Linux, report the signal and exit with 128 plus its number. A trap therefore gives 134.

##### 11.2.1 Checking a property

Use a regular function and the built-in `assert`. For example, place the declarations in 2.12 and this helper in `tests/percent.dusa`.

```medusa
fn check_remaining(p: Percent):
    assert(p + remaining(p) == 100)
```

Run `medusa check --prove check_remaining`. Select a unique top-level function declared under the root package's `src/` or `tests/`. To qualify a name, include its package-relative file path without the extension, using dots between components, as in `tests.percent.check_remaining`. This selector does not change module names. A missing or ambiguous selection is an invocation error. Check the package and selected module normally first. On a source error, stop without a proof verdict.

Select a synchronous, nongeneric helper returning `unit`. Parameters and locals use Boolean or integer values, including refinements. Parameters use `copy` access, explicit or inferred. Callees may also return these scalar types.

Allow constants, local assignments, conditionals, built-in scalar operators, ordinary integer conversions `T(x)`, refinement constructors, assertions, returns and direct calls with available bodies. Require an acyclic call graph, no loops, no external effects and no mutation of caller storage. Apply the scalar and body restrictions transitively after resolution, including defaults and predicates. Exclude floating point, `result` operations, unsafe code, opaque calls and `debug_assert`.

Consider every representable argument tuple satisfying the declared types, including every legal explicit value for a defaulted parameter. A rejected input refinement excludes that tuple. A failed ordinary constructor inside the helper or a callee traps. Require normal return without a trap on every legal input. Check each reached assertion as a goal. Preserve short-circuiting, checked intermediate arithmetic and failures in callees, including operations after the last assertion. Never assume the asserted condition on entry.

| Verdict | Exit | Evidence |
|---|---|---|
| `proven` | 0 | Checked reasoning or exhaustive evaluation covers a nonempty domain. At least one built-in assertion in the helper is reachable. All required checks hold. |
| `counterexample` | 1 | A legal input reproduces a false assertion or trap under Medusa semantics. Report typed arguments, the first failure and its call path. |
| `inconclusive` | 1 | Report the unsupported construct, empty domain, absence of a reachable assertion, unresolved obligation or exhausted analysis limit. |

Return `inconclusive` for an unsupported helper before proof search. For a supported helper a confirmed counterexample takes precedence over unresolved goals, even if a trap prevents reaching the first assertion. Include the qualified helper, source span and verdict in both report formats. Publish analysis limits. Sampling alone cannot establish a universal property. The command emits no binary and never runs application code against live resources. Plain `check`, builds and tests do not request this analysis.

##### 11.2.2 Inspecting safety conditions

`medusa inspect --compiler` reports the front end, backend and ABI versions, IR schema, selected targets, compilation mode and artifact kinds. For each safety condition identify the function body or specialization, operation ID, source span, condition and reason. Include any specialization assumptions. Distinguish `proven` facts, `guarded` operations with a runtime check and `assumed` contracts at unsafe or foreign boundaries. Identify any assumptions and guards on which a proof depends. Report rejected operations through ordinary diagnostics. Combine with `--execution-plan` to follow an operation through placement and code generation.

For the nonempty input requirement of `mean` (10.1), B.1 returns early when the list is empty. In B.2 the two input lengths agree but can both be zero in the generic body. The four-element call in `main` can establish a stronger fact for that specialization. This abbreviated report shows the first `mean` in each body.

```text
Gradebook.average   mean   proven    empty case returns None before mean
train[N]            mean   guarded   N may be zero
```

##### 11.2.3 Declaring tests and benchmarks

Mark a function with `@test` or `@bench`. It takes no parameters, returns `unit` or `result[unit, E]` and can be `async`. The runner finds tests in every `.dusa` file under `src/` and `tests/`, and benchmarks under `src/` and `benches/`. File and function names carry no special meaning. Files outside `src/` can import the package's modules and use its `internal` declarations, but nothing can import them.

```medusa
@test
fn zero_leaves_everything():
    assert(remaining(Percent(0)) == 100)
```

- `medusa check` also checks marked functions and the files under `tests/` and `benches/`. `build` and `run` leave them out of the program. Reject any call to a marked function.
- `medusa test percent` runs each test whose file path or function name contains `percent`. A name that matches no test is an invocation error.
- A test passes on normal return and fails on `Err` or a trap. Run each test in its own process, because a trap aborts (4.1). `@test(traps=True)` passes only if the test traps.
- `@test(target=gpu.amd)` requires that target. If it is missing, report the test as skipped, never as passed. Skipped tests appear in the summary and leave the exit status unchanged.
- Include the evidence level of each device result (12.2.1).

##### 11.2.4 Generated tests

`@property` marks a test with parameters. The runner makes the arguments. In all else 11.2.3 holds, also for `target` and `traps`.

```medusa
import std.test as test

@property(trials=1000, reach=["empty"])
fn reverse_twice(values: list[int]):
    if len(values) == 0:
        test.reach("empty")
    work = values.copy()
    work.reverse()
    work.reverse()
    assert(work == values)
```

- `trials` is a positive constant and defaults to 100 (proposed). Parameters may be numbers, `bool`, `char`, `str`, optionals, tuples, arrays, lists, dictionaries, sets, tensors of known rank, and records, enums and refinements made of these, when the test can see every field. Reject another type at the parameter.
- Try the edges first: zero, one, the limits of a type, NaN, infinities and signed zero, empty and one-element collections, axes of length zero. A refinement is made from its base and tried again up to 100 times (proposed) when it rejects. Then the test fails with the reason that too few inputs were accepted.
- The seed follows from the qualified name of the test, so that every run tries the same inputs. `--seed N` chooses another. Every report names it.
- Keep each input outside of the process of the test before the test begins, since a trap aborts (4.1).
- After a failure look for a smaller input that fails in the same way: the same kind of failure at the same place in the source. Another failure is no smaller case. Make collections shorter, numbers nearer to zero, text plainer and axes shorter. Stop after 1,000 runs or 30 seconds (proposed), and say when the search was cut off.
- Write the smallest input to `target/test/replay/`, with the test, seed, numerical mode, target, profile, failure and version of the format. `medusa test --replay FILE` runs exactly this input. A file that no longer fits the parameters or the format is an invocation error.
- `reach` lists names that `std.test.reach` has to meet in at least one trial. A name that is never met fails the test, also when each trial passed. `@test` accepts `reach` too.

A passed generated test is reported as `passed` with its number of trials, never as `proven`. It removes no guard and is no evidence for 11.2.1 or 11.2.2.

##### 11.2.5 Budgets and saved measurements

`@budget` beside `@test`, `@property` or `@bench` limits what the function may use. Exceeding a limit fails it.

```medusa
@test
@budget(heap_allocations=0, buffer_copies=0)
fn update_needs_no_memory():
    total = 0
    for i in 0 to 1000:
        total += i
    assert(total == 499500)
```

| Name | Counts |
|---|---|
| `heap_allocations`, `heap_bytes` | Allocations of the Medusa runtime, and the bytes that they asked for. Growing a collection counts as one |
| `buffer_copies`, `copied_bytes` | Copies of the contents of a string, collection, buffer or tensor |

Count from the first statement of the body to its return, with all callees and child tasks. The work of the runner, the arguments of a generated test and memory of foreign code do not count. In a generated test each trial has the whole budget. Counting must not change the plan or the code that is measured, apart from the counters. The report names the counter, the limit, the count, the profile and the operation in the source that went over it.

Without `@budget`, `bench` reports the four counts beside the times. `bench --save NAME` keeps a report in `target/bench/NAME.json`, and `bench --compare NAME` shows the change of each value against it. A slower time does not change the exit status. A saved report of another machine, profile or target is compared with a warning. A missing one is an invocation error.

From milestone B on, `@budget` also has `launches`, `transfer_bytes` and `device_bytes`, the last for the highest use of device memory at one time. It may then stand on any function: when every legal plan exceeds a limit, the planner rejects the function and names the operation. A limit that depends on run-time values is checked only in tests. `@no_transfer` (6.1) stays the way to forbid implicit transfers.

##### 11.2.6 Repeating the order of tasks

`@test(schedules=N)` runs an `async` test `N` times, each time with another order of its tasks. One thread runs them. Wherever several tasks could go on, the seed decides, and the runner records the choice. Time is virtual: `sleep`, `timeout` and `Instant.now` follow a clock that jumps to the next deadline when no task can run.

- A failure names the seed and the order, tries to leave out choices that do not matter, and writes a file for `--replay` as in 11.2.4.
- When no task can run and no deadline is left, fail and name what each task waits for.
- Asynchronous files, `run_blocking` and `launch` have an order of their own. Reaching one fails the test and names the call. Device work is tested on the simulated driver ([formats](contracts.md#conformance-cases-as-files)).
- Such a test shows that the tried orders are right, not all orders, and says nothing about time or real drivers.

##### 11.2.7 Comparing targets

Milestone B. `@compare(targets=[...], rel=R, abs=A)` beside `@property` runs the function, which here returns a value, with each input on every target and in both profiles. The scalar evaluator in `strict` mode is the reference.

Integers, shapes, tags and the kind and place of a failure must agree exactly. Floating values must agree within `rel` or `abs`, which default to zero. NaN agrees with NaN, and zeros agree whatever their sign unless both limits are zero. Where the numerical mode promises equal bits (1.2.7), the limits do not apply. No limit excuses another failure or a missing check.

Report the smallest input that differs, both results, the plan of each and the evidence level (12.2.1). A target that is missing is skipped and named in the summary. When only the reference is left, the whole test is skipped.

##### 11.2.8 Running only affected tests

Milestone F. `medusa test --affected` uses the last passed result of a test again while everything it depended on is the same: the source and transitive bodies, dependencies, macro outputs, target, profile, numerical mode, compiler and the seed. A test with the effect `io`, `clock`, `device` or `foreign` always runs. When in doubt, run. The report names each reused result. Plain `medusa test` always runs everything, and so do the checks of a release.

#### 11.3 Resolution and reproducibility

Prefer compatible lock entries, then the highest compatible stable versions. Backtrack on conflict. Report unsatisfiable requirements and cycles with dependency paths. Lock package identity, source, version, features, target filters, content hash and applicable Git commit. Include the resolved package instance in type identity. Isolate conflicting native link identities or reject the graph.

- Registry constraints accept exact versions (`=1.2.3`), bounded inequalities and compatible releases. Bare versions imply `^`. Include the lower bound and exclude the next increase of the first nonzero component. Thus `^1.2.3` stops before 2.0.0 and `^0.2.3` before 0.3.0. `^0.0.0` accepts only 0.0.0.
- Require explicit relative paths for local packages and immutable resolved commits for Git sources. Applications commit lockfiles. Consumers resolve library dependencies in their own graph.
- `--locked` prohibits lockfile changes. `--offline` permits only verified local sources. `--frozen` enforces both.
- Verify content before extraction. Reject absolute paths, paths escaping the extraction root, hash mismatches and unapproved registry substitution. Never execute dependency code during resolution. Build extensions require an allowlist and declared inputs, outputs and capabilities. Pin procedural macro providers by package and digest. Run them only during expansion. Refuse an extension if isolation cannot be enforced.
- Key caches by source and generated inputs, compiler and external tool versions, targets, flags, dependencies and optimization profiles. Include macro inputs and outputs, runtime options, IR versions, shader profiles and native tool identities. Normalize paths, timestamps and ordering. Report unpinned tools. Claim reproducibility only for artifacts that compare equal across independent clean builds.
- Bind verification evidence to the checked IR, transitive bodies and contracts used, predicate definitions, numerical policy, specialization assumptions, target and checker version. Recheck on a mismatch. Retry inconclusive checks when analysis limits change. A cached property verdict cannot discharge a build obligation.

#### 11.4 Compatibility and distribution

Compare versioned public interfaces on every upgrade, including pre-1.0 releases. Include symbols, overloads, visibility, bounds, builder contracts, event payload types, required traits, implementation headers, specialization edges, macro exports, ABI, access, lifetimes, effects, errors, targets and numerical policy. Recheck coherence after resolution and expansion. A change in the selected implementation for a previously valid call breaks compatibility. Report newly required methods, ambiguous defaults, consuming parameter changes and stricter device requirements as breaking changes. Edition migrations must provide a previewable source diff.

Record each package's license and third-party notices before distribution.
