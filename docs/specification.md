# Medusa: Specification

Level: technical

<!-- overlord:standard-document -->

Edition 2026 of the Medusa language and its reference toolchain. This document says what is built and why, and how it fits together. The exact rules stand in [chapters](#12-exact-contracts) and keep the clause numbers of the 0.7.5 draft, such as 5.3 or OOP.12. The chapters govern when a summary here differs.

## 1. Purpose and users

Medusa is a statically typed systems language for host applications, native user interfaces, numerical computing and shaders. The compiler checks ownership, shapes and device access before any work is scheduled, and it explains a rejected operation at its source line.

Today such a program needs several languages: C++ or Rust for the host, CUDA or a shading language for the device, Python for the numbers. Each boundary loses the checks of the others. In Medusa a programmer says what is computed, which values may change and which devices are required. Placement can stay open, and the same access rules hold wherever the work runs.

| User | Main task | How often | Knows already |
|---|---|---|---|
| Application and library author | Write, check, build and test packages | Daily | Python or a typed language, not necessarily ownership |
| Numerical and graphics developer | Write tensor code and kernels, choose devices and arithmetic modes | Daily | CUDA, shaders or NumPy |
| Integrator and release engineer | Build in CI, cross-build, package, call from C or Python later | Weekly | Build systems, ABIs |
| Compiler, runtime and backend maintainer | Extend the reference toolchain and prove that nothing broke | Daily | Rust, C++, LLVM |

The first release is public on GitHub under the MIT licence. Its first users are curious developers on Linux who install it from a download.

## 2. Goals and limits

### Tenets

- Safety and correctness over accepting more programs or finishing sooner
- Clear error messages over faster compiled programs
- An explicit contract at the interface over shorter source
- A result that can be reproduced over the fastest schedule
- Linux finished first over both platforms half done

### Goals

1. [B.1 and B.2](specification/programs.md) run unchanged, without extra annotations, and print the expected output.
2. Every [acceptance case](specification/cases.md) of gates 1 to 4 passes at the evidence level that it needs.
3. Every rejection names the operation, its place and whatever it conflicts with.
4. Somebody who has never seen Medusa installs it and runs a changed B.1 within 15 minutes (proposed), with only the website (NFR-6).
5. The speed goals of [section 13](#13-performance-and-capacity) are measured and published with the release.

### Non-goals

- Proof scripts, solver settings or protocol models in application packages. Ordinary code must not need them.
- A stable native ABI between compiler versions. Only the C ABI is a contract (9.1).
- A guarantee of bitwise equal results on different targets (1.2.7), or of frame deadlines (UI.13).
- Sandboxing foreign code. Safe code relies on the contracts of unsafe and foreign operations.
- Certified conformance to IEEE or ISO documentation standards.
- In the first release: everything in [3.3](#33-not-in-this-release).

## 3. Requirements

"Shall" and imperatives are binding, "may" permits a choice. Each requirement names its rules by clause. FR-1 to FR-42 are R01 to R42 of the draft. [What the first release leaves out](specification/first-release.md) limits all rules of 3.1. [Section 14](#14-verification) lists all cases of each requirement. [Traceability](specification/traceability.md) lists all clauses of each. A check passes when all of them pass. The check below quotes one of them.

### 3.1 Functional requirements

- **FR-1**: The front end shall parse source by the grammar and its context rules, and `medusa fmt` shall print it in one layout. Rules: [1.1](specification/syntax.md#11-block-structure), [A](specification/grammar.md#appendix-a-core-grammar).
  - Check: SYN02: a tab as indentation gives a lexical error with its column.
- **FR-2**: A range shall give exactly the values that its bounds and step admit, also at the limits of a type. Rules: [1.7.1](specification/syntax.md#171-ranges).
  - Check: SYN04: `255 to+ 255` in `u8` gives one value and no wrapped step.
- **FR-3**: The compiler shall keep the type of a binding through assignment, control flow and explicit conversion. Rules: [1.2](specification/syntax.md#12-variables-and-constants), [2.1 to 2.3](specification/types.md#21-aliases-and-distinct-types).
  - Check: TYP01: one branch retypes a variable and the other does not. The join is rejected.
- **FR-4**: Each operator shall use its specified numeric type and failure rule. Rules: [1.2.3 to 1.2.6](specification/syntax.md#123-numeric-types-and-literals), [1.9 to 1.10](specification/syntax.md#19-operators).
  - Check: NUM01: `u8(255) + u8(1)` is a compile error in both profiles.
- **FR-6**: The compiler shall keep the floating-point mode across calls and reductions on the CPU and in native NVIDIA code. Rules: [1.2.7](specification/syntax.md#127-floating-point-arithmetic), [10.1](specification/library.md#101-reductions-and-statistics).
  - Check: NUM16: `sum([1e8, 1.0, -1e8, 1.0])` in `f32` under `@math(strict)` returns 0.0.
- **FR-8**: The compiler shall enforce tensor shapes and storage limits before any access that depends on them. Rules: [2.4 to 2.7](specification/types.md#24-tensor-shape-typing), [3.5](specification/ownership.md#35-disjoint-access).
  - Check: TNS01: matrices `(3,4)` and `(5,2)` do not multiply. Known shapes fail at compile time, others before the work.
- **FR-9**: The compiler shall justify each safety decision with facts that hold on every path to the operation. Rules: [2.12](specification/types.md#212-automatic-verification), [11.2.2](specification/tools.md#1122-inspecting-safety-conditions).
  - Check: VER08: after a call that may resize a list, its old length no longer proves that `mean` has input.
- **FR-10**: `check --prove` shall report `proven` only when the property holds for every legal input and an assertion can be reached. Rules: [11.2.1](specification/tools.md#1121-checking-a-property).
  - Check: VER03: with the wrong body the verdict is `counterexample` with an input other than 50, exit 1.
- **FR-11**: Storage shall be accessed only while its ownership and all live loans permit it. Rules: [3.1 to 3.8](specification/ownership.md#31-assignment), [1.20](specification/syntax.md#120-closures).
  - Check: OWN08: resizing a list while a returned view is still used later is rejected.
- **FR-12**: The compiler shall enforce the access contract of each parameter and receiver. Rules: [3.2](specification/ownership.md#32-function-parameter-access-contracts), [OOP.6](specification/objects.md#oop6-instance-methods).
  - Check: OWN09: a body that modifies an unannotated parameter is rejected, and `write`, `copy` or `owned` is suggested.
- **FR-13**: Each required cleanup shall run exactly once, in the prescribed order. Rules: [3.12](specification/ownership.md#312-destruction-and-outstanding-work), [4.2 to 4.3](specification/errors.md#42-propagation-and-matching).
  - Check: ERR01: an early `?` after two registered actions runs the second, then the first, then returns the error.
- **FR-14**: Members shall be resolved by the declared rules for inheritance, overrides and delegation. Rules: [OOP.8 to OOP.13](specification/objects.md#oop8-data-inheritance).
  - Check: OBJ03: two independent defaults and an unqualified call are rejected, in either order of the traits.
- **FR-15**: Overloads, operators, generic parameters and dynamic handles shall be accepted only when bounds and ranking leave one choice. Rules: [1.19](specification/syntax.md#119-overloads), [2.9](specification/types.md#29-generics-and-polymorphism), [OOP.14](specification/objects.md#oop14-dispatch-and-type-values).
  - Check: OBJ14: a type without `Ordered` is rejected for `[T: Numeric + Ordered]`.
- **FR-16**: Tasks shall transfer values and pass on failures only as their task group permits. Rules: [5.1 to 5.2](specification/concurrency.md#51-tasks-and-scopes).
  - Check: ASY03: a child's `Err` that is handled locally does not cancel its sibling.
- **FR-17**: The runtime shall keep the loans of device work until it is safely finalized, and isolate the storage while a stop cannot be confirmed. Rules: [5.3](specification/concurrency.md#53-cancellation-transfers-and-buffers), [6.5](specification/routing.md#65-fallback-and-failure).
  - Check: ASY04: the driver starts before the acknowledgment and removal misses. The loan stays until finalization and is released once.
- **FR-18**: An entry policy shall be binding: `target=cpu` excludes every launch, and `target=hybrid` runs everything except launches on the CPU. Rules: [6.1](specification/routing.md#61-selection-policy), [what runs where](specification/first-release.md#what-runs-where).
  - Check: PLN04: a kernel launch under `target=cpu` does not build.
- **FR-20**: Native NVIDIA kernels shall keep the bounds and synchronization of each dispatch, and report each failure as its own `DeviceError`. Rules: [7.1 to 7.4](specification/kernels.md#71-shared-device-subset), [6.5](specification/routing.md#65-fallback-and-failure).
  - Check: GPU02: 257 values in groups of 256 give two groups and exactly 257 writes.
- **FR-25**: Reductions and statistics shall use the specified axes, counts and failure rules. Rules: [10.1](specification/library.md#101-reductions-and-statistics).
  - Check: LIB01: an empty `sum` is zero, an empty `try_mean` is `Err`, a sample variance of one value traps.
- **FR-35**: The compiler shall publish an artifact only after comparing it with the plan that was submitted to the native backend. Rules: [12.1.1](specification/compiler.md#1211-compiler-interface-and-verification).
  - Check: ABI02: an object that drops a bounds guard is rejected before packaging.
- **FR-36**: Safe code shall be free of data races, and unchecked operations shall stand only in `unsafe` regions. Rules: [3.9 to 3.11](specification/ownership.md#39-interior-mutation-and-synchronization), [5.4](specification/concurrency.md#54-shared-memory-and-channels).
  - Check: SAF01: two parallel children that write the same element are rejected.
- **FR-38**: The command line shall report each program, test and tool result with the specified exit status. Rules: [8.1](specification/modules.md#81-packages-imports-and-visibility), [11.2](specification/tools.md#112-command-contract).
  - Check: CLI02: `medusa run` on a program that traps reports `SIGABRT` and exits with 134.
- **FR-39**: Module paths and names shall resolve the same way on every file system. Rules: [8.1](specification/modules.md#81-packages-imports-and-visibility), [1.N2](specification/syntax.md#1n2-prelude).
  - Check: MOD03: two module paths that differ only in case are rejected, also on Linux.
- **FR-40**: The toolchain shall build only for declared targets and profiles, with only the services that they permit. Rules: [0.2 to 0.4](specification/targets.md#02-target-platforms), [11.1](specification/tools.md#111-project-format).
  - Check: TGT03: B.1 built on Linux for Windows prints the B.1 output there.
- **FR-41**: Built-in values shall follow the specified rules for text, collections, indexing and equality. Rules: [1.11 to 1.18](specification/syntax.md#111-strings).
  - Check: VAL01: for one two-byte scalar `len` gives 1 and `byte_len` gives 2.
- **FR-42**: The project shall record the evidence level of each device result and require the level that each case needs. Rules: [12.2.1](specification/gates.md#1221-development-environments-and-evidence).
  - Check: EVD01: a case that passes only on a simulator is reported so, and stays deferred unless 12.2.1 accepts that level for it.
- **FR-50**: `medusa new` and `medusa init` shall create a package that builds as it is, and never overwrite a file. Rules: [11.2](specification/tools.md#112-command-contract).
  - Check: CLI07: `new demo` twice. The first package runs, the second call changes nothing and exits 2.
- **FR-51**: `medusa lint`, `doc` and `bench` shall report suspicious constructs, write API pages with checked examples, and measure marked functions. Rules: [11.2](specification/tools.md#112-command-contract), [8.3](specification/modules.md#83-attributes-and-documentation).
  - Check: CLI10: an example with a type error in the documentation is reported at the example, exit 1.
- **FR-52**: An editor shall show the messages of `medusa check` while the author types, with types, definitions and formatting, through a language server and a VS Code extension. Rules: [11.2](specification/tools.md#112-command-contract).
  - Check: LSP01: `Grade(101.0)` typed into B.1 without saving shows the same code, text and span as `medusa check`.
- **FR-53**: The website shall teach the language with a guide, a reference and examples, all of which the released compiler accepts.
  - Check: WEB01: an example that does not pass `medusa check` fails the build of the site.
- **FR-54**: A construct, command or setting of a later release shall be reported as unsupported at its place. Rules: [what the first release leaves out](specification/first-release.md).
  - Check: CLI12: `@proc_macro` and `@vertex` are each named as unsupported, exit 1.
- **FR-55**: A user shall install the toolchain on a fresh supported system from the published download and instructions alone.
  - Check: INS01: on Fedora 45 without LLVM or Rust, B.1 prints its output after the steps.
- **FR-56**: `check`, `build`, `run`, `fmt` and `lint` shall accept a single `.dusa` file without a package (provisional, Q-8). Rules: [11.2](specification/tools.md#112-command-contract).
  - Check: CLI15: `medusa run b1.dusa` in a folder without a manifest prints the B.1 output.
- **FR-58**: A value of a `@linear` type shall be consumed on every path, and never be dropped silently. Rules: [3.13](specification/ownership.md#313-linear-types).
  - Check: LIN01: an early return between creating and redeeming a ticket is rejected, with the value, its creation and the exit.
  - From: proposed
- **FR-59**: An `errdefer` action shall run exactly when its function fails or is cancelled, in one order with `defer`. Rules: [4.4](specification/errors.md#44-cleanup-after-a-failure).
  - Check: ERR02: A, B and C registered as `defer`, `errdefer` and `defer` run as C, A after `Ok` and as C, B, A after `Err`.
  - From: proposed
- **FR-60**: `medusa test` shall make inputs for a `@property`, reduce a failing one to a small input with the same failure, and repeat it from a file. Rules: [11.2.4](specification/tools.md#1124-generated-tests).
  - Check: TST01: a fault that needs a positive and then a negative number is reported with a list of two elements.
  - From: proposed
- **FR-61**: Tests and benchmarks shall count allocations and copies, fail when a `@budget` is exceeded, and compare with a saved report. Rules: [11.2.5](specification/tools.md#1125-budgets-and-saved-measurements).
  - Check: TST06: `append` under `heap_allocations=0` fails and is named with limit and count.
  - From: proposed
- **FR-62**: `medusa test` shall run an `async` test in many orders of its tasks with virtual time, and repeat a failing order. Rules: [11.2.6](specification/tools.md#1126-repeating-the-order-of-tasks).
  - Check: TST09: an update that is lost only in some orders is found and repeated.
  - From: proposed
- **FR-63**: `timeout`, `race` and `first_ok` shall end the tasks that are no longer needed before they return. Rules: [5.1.1](specification/concurrency.md#511-racing-and-time-limits).
  - Check: ASY11: a task that is over its time has run its cleanup when `timeout` returns.
  - From: proposed

### 3.2 Quality requirements

- **NFR-1**: Ordinary programs need no proof annotations: B.1 and B.2 compile without one added line in the development and release profiles.
  - Check: Build and run both unchanged files in both profiles on the reference machine. Both print exactly the output in [B.1 and B.2](specification/programs.md), and `inspect --compiler` reports the first `mean` as `proven` in B.1 and `guarded` in B.2.
- **NFR-2**: Every rejection can be understood where it happens: 100 % of the cases that reject source or manifest text name the failing operation with file, line and column, and the conflicting declaration or earlier use where there is one. Other rejections name the path, artifact, version or argument.
  - Check: The test of each such case compares code, main span and related spans, or the name of the path, artifact, version or argument, in the text and in the JSON form. None is missing. No message depends on color.
- **NFR-3**: Device storage is never released early: zero early and zero double releases in all orderings of the [device protocol](specification/device-protocol.md).
  - Check: TLC finds no violation in the model, and each of the eight configurations in `models/defects/` fails with the check named in the [list](specification/device-protocol.md#what-the-model-checks). The replay of every trace on the simulated driver, and 1,000 (proposed) cancellations at random moments on the RTX 3060, count exactly one release for each finalized operation and none for a quarantined one.
- **NFR-4**: The toolchain and its programs reach the speed goals of [section 13](#13-performance-and-capacity) on the reference machine: B.1 checked in at most 0.5 s and built in at most 3 s, each compiled loop in at most 1.5 times the time of equal C++, and a message in the editor after at most 1 s.
  - Check: The benchmark of section 13 runs for the release, and its notes publish the four results with machine, versions and date. A missed goal is published with its cause and does not block the release.
- **NFR-5**: Everybody can use the website, the editor extension and later the user interfaces, also with a keyboard alone, a screen reader, large text or weak sight: WCAG 2.2, level AA.
  - Check: The automatic test finds nothing on any page. Each main flow also works by hand: with the keyboard alone, with a screen reader, with text at 200 %, without color, with high contrast and with less motion. Main flows of the website: find a page through the navigation, read and copy an example, follow the install steps, change the theme. Of the extension: read a message and go to its place, see a type, go to a definition, format a file.
- **NFR-6**: Newcomers get along alone: at least two of three people who do not know Medusa finish within 15 minutes (proposed). Provisional, it does not hold up the release (Q-9).
  - Check: On a prepared Fedora 45 machine each gets only the address of the website and the task to install Medusa, run B.1 and add a third grade. The notes of the release publish the three times and what stopped them, or that the test did not take place.

### 3.3 Not in this release

These belong to later milestones ([section 16](#16-milestones)). FR-43 to FR-49 are the later parts of FR-6, FR-15, FR-18, FR-20, FR-35, FR-39 and FR-40.

- **FR-5**: FP8 values shall be read and calculated by their declared format and scale. Milestone D, [1.2.8](specification/syntax.md#128-fp8-formats-and-arithmetic).
  - Check: NUM08 to NUM12 pass, as [cases](specification/cases.md) describes.
- **FR-7**: A declarative block shall become the operations of its builder on the selected path. Milestone H, [1.21](specification/syntax.md#121-declarative-blocks).
  - Check: BLD01 to BLD07 pass, as [cases](specification/cases.md) describes.
- **FR-19**: A JIT variant shall keep the checked contract of its baseline. Milestone F, [6.6](specification/routing.md#66-just-in-time-specialization).
  - Check: JIT01 to JIT03 pass, as [cases](specification/cases.md) describes.
- **FR-21**: A graphics pipeline shall be accepted only when stages, links and precision fit the target. Milestone D, E, [7.5 to 7.7](specification/kernels.md#75-graphics).
  - Check: GPU03 to GPU09 and GPU12 to GPU15 pass, as [cases](specification/cases.md) describes.
- **FR-22**: Results of compile-time code shall be accepted only within its limits and after the expanded code was checked. Milestone F, [8.2, 8.4](specification/modules.md#84-procedural-macros).
  - Check: MOD01, MAC01 and MAC02 pass, as [cases](specification/cases.md) describes.
- **FR-23**: Evaluated source shall publish its definitions only after the whole fragment was checked. Milestone F, [8.5](specification/modules.md#85-runtime-source-evaluation).
  - Check: EVL01 to EVL03 pass, as [cases](specification/cases.md) describes.
- **FR-24**: The Python bridge shall keep the declared ownership and failure contracts. Milestone C, [9.2](specification/interop.md#92-python-and-array-exchange).
  - Check: FFI01 and FFI02 pass, as [cases](specification/cases.md) describes.
- **FR-26**: Fusing or splitting operations shall keep each logical random draw. Milestone C, [10.3](specification/library.md#103-arrays-tables-and-random-streams).
  - Check: LIB04 pass, as [cases](specification/cases.md) describes.
- **FR-27**: Gradients shall be summed along broadcast axes. Milestone C, [10.4](specification/library.md#104-automatic-differentiation).
  - Check: AD01 pass, as [cases](specification/cases.md) describes.
- **FR-28**: Each rank shall receive its defined result for the matching group, generation and sequence. Milestone G, [10.6](specification/library.md#106-distributed-training).
  - Check: DST02 and DST05 to DST08 pass, as [cases](specification/cases.md) describes.
- **FR-29**: Training shall use only globally valid steps, and recover only from committed checkpoints. Milestone G, [10.5 to 10.6](specification/library.md#105-training-and-evaluation).
  - Check: DST01, DST03 and DST04 pass, as [cases](specification/cases.md) describes.
- **FR-30**: State and actions shall belong to the identity of the mounted component. Milestone H, [UI.2 to UI.4](specification/ui.md#ui2-declarative-hierarchy).
  - Check: UI01 to UI04, UI12 and UI15 to UI17 pass, as [cases](specification/cases.md) describes.
- **FR-31**: Frames shall follow the selected rendering, animation and plotting contracts. Milestone H, I, [UI.5 to UI.11](specification/ui.md#ui5-layout-and-positioning).
  - Check: UI05 to UI08, UI13, UI20 and UI21 pass, as [cases](specification/cases.md) describes.
- **FR-32**: A graph edit shall invalidate only what depends on it, and a rejected one nothing. Milestone H, [UI.12](specification/ui.md#ui12-visual-node-graphs).
  - Check: UI09 and UI10 pass, as [cases](specification/cases.md) describes.
- **FR-33**: The interface shall keep resources until dependent work ends, also while a window closes. Milestone H, [UI.13, UI.16](specification/ui.md#ui16-resource-lifetime-and-performance).
  - Check: UI11, UI14, UI18 and UI19 pass, as [cases](specification/cases.md) describes.
- **FR-34**: A dependency whose content does not match its locked hash shall be rejected before it is unpacked. Milestone C, [11.3](specification/tools.md#113-resolution-and-reproducibility).
  - Check: PKG01 pass, as [cases](specification/cases.md) describes.
- **FR-37**: Foreign calls and model files shall be validated against their declared types, sizes and contracts. Milestone C, [9.1, 9.3](specification/interop.md#91-native-boundary).
  - Check: FFI03 to FFI06 pass, as [cases](specification/cases.md) describes.
- **FR-43**: Vulkan compute shall show subnormal flushing in the plan, and be excluded from `strict` code where it cannot comply. Milestone D, [7.7](specification/kernels.md#77-graphics-backends).
  - Check: GPU19 pass, as [cases](specification/cases.md) describes.
- **FR-44**: External trait implementations and specializations shall be chosen only when the choice is unique. Milestone C, [OOP.15 to OOP.16](specification/objects.md#oop15-external-and-conditional-trait-implementations).
  - Check: OBJ09 to OBJ13, OBJ15 and OBJ16 pass, as [cases](specification/cases.md) describes.
- **FR-45**: The planner shall honor every placement on a device (`target=gpu`, `on gpu`, `device=`) without a substitute, and otherwise select the preferred legal plan among CPU and all devices. Milestone B, D, [6.1 to 6.5](specification/routing.md#61-selection-policy).
  - Check: PLN01, PLN02, PLN05 to PLN07 and GPU11 pass, as [cases](specification/cases.md) describes.
- **FR-46**: Vulkan and Direct3D 12 kernels shall keep the bounds and synchronization of each dispatch. Milestone D, E, [7.2](specification/kernels.md#72-compute-entry-points).
  - Check: GPU10 and GPU16 to GPU18 pass, as [cases](specification/cases.md) describes.
- **FR-47**: A user interface program shall compile for the CPU without any GPU image. Milestone H, [12.1.2](specification/compiler.md#1212-ui-compilation-example).
  - Check: ABI03 pass, as [cases](specification/cases.md) describes.
- **FR-48**: Changes of public interfaces shall be reported, and be the same on every host platform. Milestone C, Omega, [11.4](specification/tools.md#114-compatibility-and-distribution).
  - Check: MOD04 and MOD05 pass, as [cases](specification/cases.md) describes.
- **FR-49**: A packaged program that needs newer system symbols than its baseline shall be rejected. Milestone C, [0.2](specification/targets.md#02-target-platforms).
  - Check: TGT02 pass, as [cases](specification/cases.md) describes.
- **FR-57**: A program without an operating system shall build and run with its own entry, abort handler and allocator. Milestone C, [0.4](specification/targets.md#04-runtime-profiles).
  - Check: TGT05 passes, as [cases](specification/cases.md) describes.
- **FR-64**: `@compare` shall run a generated test on several targets and report the smallest input whose results differ. Milestone B, [11.2.7](specification/tools.md#1127-comparing-targets).
  - Check: CMP01 and CMP02 pass, as [cases](specification/cases.md) describes.
  - From: proposed
- **FR-65**: A budget shall also limit launches, transfers and device memory, and the planner shall reject a function that no legal plan keeps within it. Milestone B, [11.2.5](specification/tools.md#1125-budgets-and-saved-measurements).
  - Check: BUD01 passes, as [cases](specification/cases.md) describes.
  - From: proposed
- **FR-66**: Files, time and random numbers shall be available as traits that a test can replace. Milestone C, [10.2.1](specification/library.md#1021-services-that-a-test-can-replace).
  - Check: SVC01 and SVC02 pass, as [cases](specification/cases.md) describes.
  - From: proposed
- **FR-67**: `medusa test --affected` shall reuse a result only when nothing that it depended on has changed. Milestone F, [11.2.8](specification/tools.md#1128-running-only-affected-tests).
  - Check: SEL01 passes, as [cases](specification/cases.md) describes.
  - From: proposed
- **FR-68**: A running interface shall take over changed source and keep the state whose identity and type are the same. Milestone H, [UI.17](specification/ui.md#ui17-changing-a-running-interface).
  - Check: HOT01 passes, as [cases](specification/cases.md) describes.
  - From: proposed

## 4. Platforms and constraints

| What | First release | Later |
|---|---|---|
| The toolchain runs on | Fedora 45 or later, x86-64 | Windows 11 (gate 11) |
| Programs run on | x86-64 Linux with glibc 2.34 or later, Windows 11 or later | Freestanding x86-64 in the Core profile (milestone C) |
| Compute | CPU from `x86-64-v2`, NVIDIA from compute capability 7.5 on Linux | AMD, Vulkan and Direct3D 12 |
| Editor and website | The current VS Code. The two latest versions of Firefox, Chrome, Edge and Safari (proposed) | the same |

- **Reference machine:** Ryzen 7 5800X (8 cores, 16 threads), 32 GB memory, NVIDIA RTX 3060 with 12 GB and driver 620.85, Fedora 45 with KDE Plasma on Wayland. All figures refer to it.
- **Lowest machine:** four cores and 8 GB for the toolchain (proposed). A compiled program needs only what its manifest names.
- **Other machines:** a Windows 11 virtual machine without GPU passthrough exists and runs the Windows cases. An AMD laptop is used from gate 5 on. [12.2.1](specification/gates.md#1221-development-environments-and-evidence) says what each can prove.
- **Fixed by the draft:** Rust for the front end, planner, tools and runtime, C++ for MLIR and LLVM lowering, LLVM and MLIR 23.1, DXC for shaders, `Medusa.toml` and `Medusa.lock`. The user fixed `.dusa` as the extension of source files ([D-32](#d-32-source-files-end-in-dusa)).
- **Licence:** MIT. Record the licences of LLVM, MLIR and every dependency before distribution (11.4).
- **Place of the project:** the working folder stays on a Windows-formatted drive that Linux mounts (D-12).
- **Accessibility laws:** the website and the extension are free, open-source and come from a private project. Whether a law applies is a lawyer's question. The measure is WCAG 2.2 AA in any case.
- **Promises to old files and callers:** none before 1.0.0. From the first release on, an edition in `Medusa.toml` fixes the source rules, and every incompatible change to files, JSON or commands stands in the changelog.

## 5. Main flows and rules

### Install and learn

1. The user downloads the archive from GitHub, checks its sum, unpacks it and puts `medusa` on the path (FR-55). A wrong sum means: do not unpack, download again.
2. The website leads from the first program to the reference (FR-53). Every example on it was accepted by the released compiler, otherwise the site is not published.

### Write and run a program

1. `medusa new demo` creates a package that builds as it is (FR-50).
2. The author writes `.dusa` files and runs `medusa run`. A single file needs no package (FR-56). The compiler resolves modules, checks everything and builds only when nothing is wrong (FR-3, FR-9, FR-39).
3. The program runs. Its exit status is passed on. A trap says what failed and where, and gives 134 on Linux (FR-38).

A source error ends with exit 1, a wrong command or manifest with 2, a fault of the compiler itself with 3. Nothing is written to `target/` as finished before it was validated (FR-35).

What the author can rely on at step 2, and what happens otherwise:

| The compiler keeps | Requirements | Otherwise |
|---|---|---|
| The grammar, one layout, exact ranges | FR-1, FR-2 | Error at the place, the rest of the file is still checked |
| Number types, overflow, floating-point mode | FR-4, FR-6 | Error when it is known at compile time, a trap or `Err` at run time |
| Text, collections, indexing, equality, statistics | FR-25, FR-41 | The same |
| Tensor shapes and bounds | FR-8 | Error, or a guard before the access that traps |
| Moves, loans, sharing, cleanup on every path | FR-11, FR-12, FR-13 | Error that names both places. Cleanup also runs after `?` and `break` |
| Members, overloads, generics, dynamic handles | FR-14, FR-15 | Error that names the candidates |
| No data race, unchecked operations only in `unsafe` | FR-36 | Error |

### Look after a package

`medusa lint` names suspicious constructs, `doc` writes API pages, `bench` measures marked functions (FR-51). A finding or a broken example is reported at its place. `doc` writes the page and names the broken example.

### Correct a rejected program

The message names the operation, the rule, the conflicting place and often a suggestion, as in [B.4](specification/programs.md#b4-diagnostics). In VS Code the same message appears while typing (FR-52). `inspect --compiler` shows which checks were proven, which stay as guards and which are assumed at unsafe boundaries. A construct of a later release is named as unsupported (FR-54).

### Test a package

`medusa test` runs marked functions (FR-38). For a `@property` it makes the inputs and gives back a small one that fails, with a file that repeats it (FR-60). It can hold a function to a number of allocations and copies (FR-61), and try an `async` test in many orders (FR-62). These results are samples. Only `check --prove` says `proven`.

### Prove a property

The author writes a helper with `assert` and runs `medusa check --prove NAME`. The verdict is `proven`, `counterexample` with an input that can be replayed, or `inconclusive` with the reason (FR-10). An ordinary build never depends on it.

### Compute on the GPU

`launch` checks grid, image and capabilities, puts the work into the queue of the runtime, and returns an event. Awaiting it gives the outcome (FR-16, FR-17, FR-20). An entry policy such as `target=cpu` excludes every launch, and a launch below it is an error (FR-18). When something goes wrong:

| What happens | What the program sees |
|---|---|
| No usable GPU | `DeviceError.TargetUnavailable` before any work |
| The device has no memory left or refuses the work | `DeviceError.OutOfMemory` or `SubmissionFailed` from the event, nothing was written |
| The driver fails for another reason | `DeviceError.ExecutionFailed` with its code, the output is discarded |
| A check inside the kernel fails | `DeviceError.KernelFault` with operation, place and index, the output is discarded |
| The task is cancelled | The output is discarded, the loan ends after the device has stopped |
| The kernel does not stop within 30 s of a cancellation or fault | `DeviceError.DeviceLost`, the storage is quarantined and traps on access |

[Device protocol](specification/device-protocol.md) has the sequence, a table of every state against every event, and the model.

### Record evidence for a device

The maintainer runs the device cases on the workstation. Each result is stored with its level, machine and commit (FR-42). A result that is too weak or out of date leaves the case open, and the release waits.

### Build for Windows

With `x86_64-windows` under `host`, `medusa build` on Linux makes a Windows program. A missing SDK library, linker or runtime is a configuration error that names what is missing (FR-40).

### Rules by subject

| Subject | Chapter |
|---|---|
| Source, names, numbers, strings, collections, closures, builders | [syntax](specification/syntax.md), [grammar](specification/grammar.md) |
| Types, refinements, tensors, inference, automatic checks | [types](specification/types.md), [why the checks look like this](specification/automatic-checks.md) |
| Access, borrowing, moves, sharing, unsafe code, destruction | [ownership](specification/ownership.md) |
| Records, components, traits, dispatch, specialization | [objects](specification/objects.md) |
| Traps, results, cleanup | [errors](specification/errors.md) |
| Tasks, threads, cancellation, atomics, channels | [concurrency](specification/concurrency.md), [device protocol](specification/device-protocol.md) |
| Placement, plans, fallback, JIT | [routing](specification/routing.md) |
| Kernels, shaders | [kernels](specification/kernels.md) |

### Invariants and protocols

1. Safe code has no data race, no use after move and no access outside its bounds.
2. A fact counts only when it holds on every path to the operation. Incomplete analysis never removes a check.
3. The body of a function never changes its public contract.
4. Checks exist in every build profile. No setting turns overflow checks off.
5. Every required cleanup runs exactly once, in the prescribed order. A trap aborts and promises no cleanup.
6. Each finalized device operation releases each loan exactly once. A quarantined one never does.
7. Output of a device operation is published once or discarded once, never both, and never replayed.
8. Rust owns the plan. A native artifact that drops a guard, changes access or needs an unplanned capability is rejected before it is published.
9. A lower evidence level is never reported as a higher one.
10. No dependency code runs during resolution. Content is verified before it is unpacked.
11. The same source gives the same diagnostics and public interfaces on every host platform.

**Handing work to the native backend:** negotiate versions, submit an immutable module, receive an artifact with metadata, compare it with the plan, publish or reject ([12.1.1](specification/compiler.md#1211-compiler-interface-and-verification)). **Stopping device work:** [device protocol](specification/device-protocol.md), checked with TLC before the runtime is built. **Range iteration:** the index bound of `0 to N`, also for `N = 0` and the largest `int`, may be proved in Lean once the rule is stable (12.3.1).

## 6. System overview

```mermaid
flowchart TB
    author(["Package author"]) -->|Writes source and runs commands| med[["Medusa toolchain and runtime"]]
    user(["Application user"]) -->|Interacts with a compiled program| med
    ci["Build and test system"] -->|Runs checks and reads reports| med
    med -->|Resolves declared dependencies| registry["Package registry or Git repository"]
    host["C or Python host"] -->|Calls an exported library| med
    med -->|Requests platform services and device work| platform["Operating system and device drivers"]
    med -->|Exchanges collective metadata and data| peers["Peer ranks on the distributed transport"]
```

Medusa owns language checking, artifact validation and runtime coordination. Application policy, driver behavior, foreign code and external repositories lie outside.

```mermaid
flowchart TB
    source[("Project files · .dusa, manifest, lockfile")]
    subgraph system["Medusa build and deployed program"]
        cli["medusa · Rust CLI and native compiler"]
        outputs[("target/ · host artifacts and device images")]
        app["Host program · x86-64 with linked runtime"]
        cli -->|Writes validated artifacts| outputs
        app -->|Loads packaged code| outputs
    end
    cli -->|Reads declared inputs| source
    cli -->|Resolves packages| repo["External package source"]
    app -->|Submits compatible images| driver["External device driver"]
```

The build and the program can run on different machines. No connection to the compiler is needed at run time. The language server is the same front end, started by the editor as `medusa lsp`. The website is static and built from checked examples.

Two rules hold this together. Everything is checked against declared contracts before a plan is made, and costs are compared only among legal plans. The part that makes the plan (Rust) is never the part that lowers it (C++), so that each result can be checked against an independent expectation.

## 7. Parts and interfaces

```mermaid
flowchart TB
    cli["Rust · commands and resolution"] -->|Resolved sources| front["Rust · front end and safety checks"]
    front -->|Typed IR and obligations| planner["Rust · optimizer and planner"]
    front -->|Selected helper and callees| proof["Rust · optional property checker"]
    proof -->|Verdict and evidence| reports["Rust · diagnostics and reports"]
    front -->|Conditions and source spans| reports
    planner -->|Plan and guards via versioned C ABI| native["C++ · MLIR and LLVM lowering"]
    planner -->|Expected contract| validator["Rust · validation and packaging"]
    native -->|Object or image and metadata| validator
    validator -->|Artifact status| reports
```

| Part | Its one job | Owns | Uses | Offers |
|---|---|---|---|---|
| Front end (Rust) | Turn source into checked, typed IR | Syntax tree, names, types, loans, obligations | Nothing below it | Typed IR, diagnostics, interface metadata |
| Property checker (Rust) | Decide one requested property | Verdict and evidence | Typed IR, evaluator | `proven`, `counterexample`, `inconclusive` |
| Planner (Rust) | Choose legal plans and keep the expected contract | Plans, guards, cost model | Typed IR | Plan for the backend, contract for the validator |
| Native backend (C++) | Lower a plan through MLIR and LLVM | Its own buffers until released | Plan through the C ABI | Object or device image with metadata |
| Validator and packager (Rust) | Compare the result with the plan and publish it | `target/` | Contract, metadata | Finished artifacts |
| Runtime (Rust) | Tasks, memory, device queue, traps | Loans of submitted work, device contexts | Drivers through one device interface | Services for compiled programs |
| Standard library (Medusa, Rust) | Numbers, collections, tensors | Nothing global | Runtime | Modules under `std` |
| Tools (Rust) | Commands, formatter, tests, language server, documentation | Command line, manifest, lockfile | All of the above | `medusa` |
| Website and extension | Teach and show | Their own pages | Checked examples, `medusa lsp` | Guide, Reference, Examples |

- A part uses only parts above it in the table, the tools excepted. The front end knows neither LLVM nor a device.
- One device interface and one window interface hide vendors and platforms. Backends, the linker and the driver binding are replaceable behind them.
- Lowering runs in a child process of `medusa`, where Rust calls C++. The allocating side frees. Exceptions and panics stay on their side.
- Compiled programs meet drivers on one worker thread for each device. Another thread keeps the time. The owner of a loan is the task until submission and the completion record afterwards.

| Concept | Established at | Preserved through | Where to inspect |
|---|---|---|---|
| Access and lifetime | Function contracts (3.2) | Reborrows, task captures, dispatch, cleanup | `inspect --types`, `--memory-plan` |
| Shape and layout | Tensor typing (2.4) | Views, fusion, materialization, dispatch | `inspect --execution-plan`, `--memory-plan` |
| Numerical policy | Arithmetic modes (1.2.7) | Calls, reductions, device lowering and collectives | Interface metadata and the numerical cases |
| Failure order | Failure categories (4.1) | Propagation, scheduling, fallback and foreign calls | Source diagnostics and completion events |
| Proof scope | Safety conditions (2.12) | Specialization, backend validation and cache reuse | `inspect --compiler` and property verdicts |

**Layout of the repository.** Each line may use only those above it.

| Folder | Content |
|---|---|
| `crates/report` | Spans, diagnostics, codes, text and JSON output |
| `crates/syntax` | Lexer, lossless tree with recovery, formatter |
| `crates/check` | Names, types, shapes, flow IR, ownership, facts, checked interfaces |
| `crates/eval` | Evaluator over the flow IR |
| `crates/prove` | Property checker |
| `crates/plan` | Specialization, plans, guards, MLIR text |
| `native/` | C++ library behind the C ABI |
| `crates/backend` | Call of the native library in the child process, validator, linking |
| `crates/runtime` | Library that is linked into programs, drivers |
| `std/` | The standard library in Medusa |
| `crates/lsp`, `crates/cli` | Language server, the program `medusa` |
| `crates/conformance`, `cases/` | Runner and cases, evidence |
| `grammar/`, `editors/vscode/`, `site/` | Coloring rules used by both, the extension, the website |
| `packaging/`, `tools/` | Archive and sysroot, commands for development |

**Calls between the parts.** All are plain functions. Each gets its inputs as arguments and keeps no global table, so that a later release can add memory between the steps.

| Call | Input | Result | Errors |
|---|---|---|---|
| `syntax::decode` | Name and bytes of one file | Source text | Not UTF-8, larger than 16 MiB |
| `syntax::parse` | Source text | Lossless tree, diagnostics | None: a broken place becomes an error node |
| `syntax::format` | Tree without errors | Text | Refuses a tree with errors |
| `check::check` | Trees of a package, manifest, checked library | Checked package: interfaces, flow IR for each function, conditions, diagnostics | A broken function gets an error type, the others are still checked |
| `eval::run` | Checked package, function, arguments, step limit | Value or trap with its place | Limit reached, unsupported operation |
| `prove::check` | Checked package, function name, limits | Verdict with evidence | Unknown or ambiguous name |
| `plan::plan` | Checked package, targets, profile | Plan: MLIR text and expected contract for each artifact | Unsupported construct or target |
| `backend::build` | Plan, profile, place of the installation | Program in its place, and the opened file of exactly this build | Native diagnostics, mismatch, crash of the child, missing library or linker, place that cannot be written |

**The checking core.** A function body becomes a graph of simple statements on places, the flow IR, with explicit edges for `?`, `break`, `defer`, drops and traps. One engine runs analyses over it to a fixed point, forward and backward: initialization and moves, live loans, facts. At loop heads it widens integer intervals, so that it always ends. Every node keeps its source span. The evaluator and the planner read the same graph.

[Formats and interfaces](specification/contracts.md) has the C ABI, the driver interface and the language server.

## 8. Data

| Data | Where | Written by | Kept |
|---|---|---|---|
| Source and manifest | `src/`, `tests/`, `examples/`, `benches/`, `Medusa.toml` | The author, `new`, `init`, `fmt` | By the author |
| Resolved dependencies | `Medusa.lock` | The tools, never with `--locked` | In version control for applications |
| Artifacts and caches | `target/` | The packager | Until deleted, can always be rebuilt |
| Evidence of checks | In `target/`, bound to IR, contracts, target, mode and checker version | The front end and the property checker | Until one of these changes |
| Device results of the project itself | One record for each result: case, level, environment, commit, date | The conformance runner | In version control |

Programs store nothing on their own. The toolchain keeps no personal data. When the form of an artifact or cache changes, its version changes and it is rebuilt, never migrated.

| Record | Identified by | Links | Version |
|---|---|---|---|
| Typed operation | Function, specialization, number in the flow IR | Source span | With the compiler, never stored outside of a build |
| Condition (obligation) | Operation and kind of check | Facts, guard | `condition` report, schema 1 |
| Guard | Function, specialization, number | Condition | Metadata, schema 1 |
| Plan | Hash of its MLIR text and contract | Checked package, targets | IR version 1 |
| Artifact | Hash of plan, versions, flags | Plan | Metadata, schema 1 |
| Checked library | Version of the release | Its sources | With the compiler |
| Evidence result | Case, commit, date | Inputs | Schema 1 |

`target/<profile>/<host>/` holds finished programs, `target/cache/` everything that can be used again, named by its hash. A file is written beside its place and renamed, so that it is complete or absent. Two builds at once wait for each other through a lock file. The cache may grow to 2 GB, then the oldest entries go. [Exact forms](specification/contracts.md).

## 9. Security and privacy

Worth protecting are the developer's machine, from code in dependencies, and the memory of the running program, from mistakes. There are no accounts, no personal data and no telemetry. `publish` needs a registry token only in a later release.

| Threat | Where it enters | What stops it | Tested by |
|---|---|---|---|
| Memory corruption by safe code | Source | Ownership, bounds and shape checks, traps | OWN, TNS and SAF cases |
| A backend drops a guard | Native library | The validator compares with the plan | ABI02 |
| A device writes after a loan ended | Driver | Release only after a confirmed stop, quarantine | ASY cases, TLC |
| A source file or manifest crashes or hangs the compiler or language server | Any opened file | Limits on nesting (128), file size (16 MiB) and work, errors instead of panics | LSP03, fuzzing of lexer, parser and manifest |
| Changed dependency content | Package source, later release | Hash checked before unpacking, no path outside the root | PKG01 |
| Dependency code runs during a build | Macros and extensions, later release | Allowlist with digests, isolation or refusal | MAC02 |
| A changed download of Medusa | GitHub release | Published SHA-256 sums and build provenance | INS01 |

Unsafe and foreign code is trusted as it declares. `inspect` lists these assumptions apart from what was proven.

## 10. Operation

- **Build of Medusa:** Cargo builds the Rust workspace, CMake the native libraries, against the pinned LLVM and MLIR 23.1 of Fedora 45. Build output lies outside of the working folder (D-12).
- **Install:** download an archive from GitHub, check its sum, unpack it, put `medusa` on the path. Removing the folder removes it. An update replaces the folder, and going back means unpacking the older one.
- **Settings:** `Medusa.toml` ([11.1](specification/tools.md#111-project-format)), `MEDUSA_DEVICES` for the device map and `MEDUSA_EVIDENCE` for test runs. `MEDUSA_WINDOWS_SDK` names the Windows libraries. A release has no other settings. The test build has two more ([cases as files](specification/contracts.md#conformance-cases-as-files)).
- **Finding a problem:** diagnostics with codes, `--json`, `inspect`, runtime traces. An internal fault exits with 3 and prints what a report needs, without source text.
- **After a crash or with a full disk:** an unfinished artifact is never taken as finished. `target/` may be deleted at any time.
- **Without a network:** everything in the first release works offline.
- **Undoing a release:** mark it as withdrawn on GitHub, name the older one, repair it in a new version. A tag is never moved.
- **Deployment of programs:** [targets](specification/targets.md#deployment) shows the machines and what each needs.
- **Development:** `python3 tools/dev.py <build|test|run|cases|evidence|site|package>` sets the output folder of D-12 and calls Cargo, CMake and the others. Rust comes from rustup in the version of `rust-toolchain.toml`, since the runtime is also built for `x86_64-pc-windows-msvc`.
- **Continuous integration** on GitHub: format, lint, unit tests and cases in a Fedora 45 container, the model with TLC, dependency audit, the website, and the Windows programs on a Windows runner. Cases that need the RTX 3060 run on the workstation, and their results are committed as evidence.
- **Kernels on a GPU that also drives the display** are stopped by the driver after some seconds. The guide says so, and [formats](specification/contracts.md#between-runtime-and-driver) says how it is reported.

## 11. Decisions

D-1 to D-11 come from the draft (D01 to D11). D-12 to D-17 were made at intake, D-18 to D-25 in the design. Later ones name their module.

Decisions from D-33 on stand in files of their own:

- [D-33](specification/decisions/D-33.md): Linear types are an attribute, for chosen types only
- [D-34](specification/decisions/D-34.md): `errdefer` for cleanup after a failure
- [D-35](specification/decisions/D-35.md): Generated tests stand beside proofs and never replace them
- [D-36](specification/decisions/D-36.md): Budgets are measured in tests first
- [D-37](specification/decisions/D-37.md): One recorded order of tasks for each run
- [D-38](specification/decisions/D-38.md): Replaceable services are ordinary parameters
- [D-39](specification/decisions/D-39.md): `medusa fmt` leaves read-only files alone
- [D-40](specification/decisions/D-40.md): Values that must agree give a literal its type
- [D-41](specification/decisions/D-41.md): A number takes its default at the end of its statement
- [D-42](specification/decisions/D-42.md): A step may have any integer type
- [D-43](specification/decisions/D-43.md): A gap in the checker is an internal fault, never a pass
- [D-44](specification/decisions/D-44.md): A comprehension is a loop, and its item may never run
- [D-45](specification/decisions/D-45.md): The first evidence decides an open item type, also through a value that passes the items on
- [D-46](specification/decisions/D-46.md): A type that is found holds as if it were written, and only a use that allows one type decides it
- [D-47](specification/decisions/D-47.md): A use decides each empty list inside a value on its own
- [D-48](specification/decisions/D-48.md): A loop lends its elements, unless it was given the collection
- [D-49](specification/decisions/D-49.md): A call that takes a value over says `move`, an insertion does not
- [D-50](specification/decisions/D-50.md): Ownership is checked when the types of a function are settled
- [D-51](specification/decisions/D-51.md): The shared engine comes with its second analysis
- [D-52](specification/decisions/D-52.md): The type of a function value says what a call takes
- [D-53](specification/decisions/D-53.md): A view has the permission of its source or of its type
- [D-54](specification/decisions/D-54.md): A replacement keeps its place in the order of clean-up

### D-1 Infer routine facts, keep properties optional

- Problem: Safety should not need proof scripts.
- Choice: The compiler uses types and control flow ([2.12](specification/types.md#212-automatic-verification)). A property is an assertion in a helper.
- Rejected, and why: General pre- and postconditions: existing types and assertions express the known examples.
- Cost: Some facts stay unproven, and their guards run.
- Look at it again when: repeated examples cannot be expressed.

### D-2 Rust owns the plan, C++ lowers it

- Problem: One contract has to hold for all backends.
- Choice: The planner and validator are Rust, MLIR and LLVM lowering is C++ behind a versioned C ABI.
- Rejected, and why: All in C++, or LLVM bindings from Rust: the first loses the independent check, the second does not reach MLIR dialects and passes well.
- Cost: A boundary to version, also for programs that use only the CPU.
- Look at it again when: MLIR has a stable interface that covers the dialects.

### D-3 Choose among legal plans before work begins

- Problem: The cheapest device changes with size and residency.
- Choice: Guards select a verified plan before anything observable happens, with a baseline kept.
- Rejected, and why: Replaying after a late failure: effects could happen twice.
- Cost: Guards and a second variant in the program.
- Look at it again when: measured programs show the baseline to be useless.

### D-4 Separate cancellation from finalization

- Problem: A driver can start before the host learns of it.
- Choice: Loans end at a safe finalization only.
- Rejected, and why: Releasing on request: the model shows the early release.
- Cost: Quarantine can hold resources for the rest of the process.
- Look at it again when: a driver confirms aborts reliably.

### D-5 Bind UI actions by identity

- Problem: A component can disappear before its event arrives.
- Choice: Check the mount identity at delivery and acquire access then.
- Rejected, and why: Holding a reference: it would block every other change.
- Cost: A check for each event.
- Look at it again when: the UI milestone begins.

### D-6 Keep queued device work in the runtime

- Problem: A driver may not remove or stop work.
- Choice: Limit the submissions in flight, so that most cancellations reach work that was not submitted.
- Rejected, and why: Handing everything to the driver: cancellation would always wait.
- Cost: Slightly less overlap of short kernels.
- Look at it again when: measurements show idle time between kernels.

### D-7 Compile shaders with DXC

- Problem: Two shader formats are needed, developed on Linux.
- Choice: Emit HLSL, compile it with a pinned DXC to SPIR-V and DXIL, validate both.
- Rejected, and why: The LLVM backends: they do not cover every stage yet.
- Cost: One external compiler decides the output.
- Look at it again when: the LLVM backends cover all stages of 7.6.

### D-8 Develop on Linux first

- Problem: There is one workstation with one NVIDIA GPU.
- Choice: Simulators, software devices and a virtual machine check most behavior.
- Rejected, and why: All platforms at once: hardware is missing.
- Cost: Windows and AMD faults show late.
- Look at it again when: other hardware is there all the time.

### D-9 Report a lost device instead of waiting

- Problem: A stuck driver would block tasks and windows forever.
- Choice: Complete the event with `DeviceLost` after a timeout, never reuse the storage.
- Rejected, and why: Waiting without a limit: the model shows the task that never ends.
- Cost: Each loss leaks its memory.
- Look at it again when: drivers offer a safe teardown.

### D-10 Offer Vulkan compute

- Problem: Linux has otherwise only the two native backends.
- Choice: Add Vulkan, and allow `standard` code to flush subnormals there.
- Rejected, and why: Requiring preservation: many drivers do not report it.
- Cost: Extremely small numbers can differ.
- Look at it again when: common drivers report preservation.

### D-11 Release gates 1 to 4 first

- Problem: The edition is too large for one release.
- Choice: CPU programs and NVIDIA compute come first.
- Rejected, and why: The whole edition at once.
- Cost: Later features wait, and are reported as unsupported.
- Look at it again when: gate 4 closes.

### D-12 The working folder stays on the Windows-formatted drive

- Problem: The draft asked for a native Linux file system. The user develops on Linux, on a drive with a Windows format.
- Choice: Sources stay there. All build output (`CARGO_TARGET_DIR`, CMake, `target/` of tests) goes to `~/.cache/medusa-build` on the Linux file system.
- Rejected, and why: Moving the project: the user decided against it. Building on that drive: slow, and without reliable file permissions.
- Cost: Two places, and scripts must set executable rights themselves.
- Look at it again when: builds or tests fail because of the drive.

### D-13 Simulated evidence is enough for driver faults

- Problem: EVD01 and the quality table asked for hardware, but a hanging or resetting driver cannot be produced on demand.
- Choice: ASY04, ASY05, ASY06, ASY09, ASY10, PLN03 and GPU22 (a refused submission, added later) need `simulated`. Each is also tried on the RTX 3060, and the result is published without blocking.
- Rejected, and why: Hardware for all: some could block the release forever. Simulation without an attempt: real behavior would stay unknown.
- Cost: The release says openly what only a simulator has shown.
- Look at it again when: a way is found to produce these faults on hardware.

### D-14 More than the gates in the first release

- Problem: People need a way in: the draft gave no gate to `new`, `init`, `lint`, `doc`, `bench`, an editor or a website.
- Choice: All of them come with the first release ([gates](specification/gates.md#122-implementation-sequence)).
- Rejected, and why: Later: the user wants them now.
- Cost: A larger first release.
- Look at it again when: the release grows beyond what one can keep in view.

### D-15 Gates 1 to 4 are one milestone, and nothing is cut

- Problem: Four milestones would give a version after each gate.
- Choice: One release with everything. Modules inside it are signed off one by one.
- Rejected, and why: A milestone for each gate, or cutting the website or Windows first: the user chose the whole.
- Cost: No finished release for a long time. Pre-releases show the state.
- Look at it again when: the number of finished cases stops growing.

### D-16 One front end for command line, editor and website

- Problem: Messages in the editor could differ from those of the build.
- Choice: `medusa lsp` is the same front end. The extension only starts it and colors the text. The site is static, on GitHub Pages, in the colors of the [style guide picture](style-guide-original.png), and its examples are checked when it is built.
- Rejected, and why: A separate parser for the editor: it would drift. A site with a server: nothing needs one.
- Cost: The front end must keep going after an error and answer in short time, from the first module on.
- Look at it again when: another editor needs more than the protocol gives.

### D-17 Only `launch` uses the GPU in the first release

- Problem: 6.1 promises GPU placement for tensor code, but the planner comes with gate 5.
- Choice: `hybrid` runs everything but launches on the CPU. Other GPU placement is reported as unsupported ([what runs where](specification/first-release.md#what-runs-where)). Programs without an operating system wait for milestone C.
- Rejected, and why: Tensor code on the GPU on request: it pulls a part of gate 5 forward.
- Cost: Tensor code does not become faster by a GPU yet.
- Look at it again when: milestone B begins.

### D-18 The program crosses to C++ as MLIR text

- Problem: each language feature touches the format between Rust and C++.
- Choice: MLIR in its generic text form with a small dialect `medusa`, written by one part of the planner at the very end ([format](specification/contracts.md#between-rust-and-c)).
- Rejected, and why: An own binary format: a second IR with two codecs. Calls into MLIR's C interface: C++ objects would be owned across the border.
- Cost: Rust writes the syntax of upstream dialects, so a new LLVM version reaches one Rust module.
- Look at it again when: writing and reading the text takes more than a tenth of a build.

### D-19 Guards are compared before anything is optimized

- Problem: a correct compiler folds and copies checks, so counting them at the end rejects correct programs.
- Choice: Rust removes proven checks first. MLIR only converts. The guards, and which access depends on which, are read from the LLVM IR before LLVM optimizes it. The set of guards must equal the plan, and each access must depend at least on the guards planned for it. LLVM is trusted after that.
- Rejected, and why: Marks that survive into the final bytes: they slow every loop.
- Cost: An error inside LLVM is found only by differential tests.
- Look at it again when: such an error is found, or loops need optimization in MLIR to reach their speed goal.

### D-20 Ownership and facts are checked on a flow graph

- Problem: loans, moves, cleanup and facts depend on every path through loops, `?` and `defer`.
- Choice: one flow IR for each function and one engine for all analyses, also read by the evaluator and the planner.
- Rejected, and why: Walking the syntax tree: it fails when a loan goes around a loop (OWN17).
- Cost: Every message has to be led back to the source.
- Look at it again when: never planned, since everything rests on it.

### D-21 No incremental engine in the first release

- Problem: the editor needs messages within 1 s.
- Choice: check the whole package again, with the trees of unchanged files kept and the library checked beforehand. Each step gets its inputs as arguments.
- Rejected, and why: A query system as in rust-analyzer: no case needs it, and it shapes all code.
- Cost: Large packages will be slow in the editor.
- Look at it again when: a package of 20,000 lines takes more than 1 s.

### D-22 Lowering runs in a child process

- Problem: LLVM ends the whole process on some faults.
- Choice: `medusa` starts itself as a child for each build and calls the C ABI there.
- Rejected, and why: A handler for fatal errors in the same process: it does not catch a crash.
- Cost: Some milliseconds, and the module text passes through a file or pipe.
- Look at it again when: the JIT comes in milestone F.

### D-23 The archive brings its own linker and system stubs

- Problem: a fresh Fedora has no compiler, and programs must run with glibc 2.34.
- Choice: `lld`, and a sysroot of glibc 2.34 made from AlmaLinux 9 packages, in the archive. Windows programs link the C runtime statically.
- Rejected, and why: The compiler and libraries of the user's system: programs would need its newer glibc.
- Cost: About 300 MB unpacked, and the licences of these parts.
- Look at it again when: the baseline changes.

### D-24 The website is made with Astro, without a UI library

- Problem: pages of text with one control, whose examples are checked.
- Choice: Astro with TypeScript and plain CSS from the style guide. Coloring rules are one TextMate grammar, used by the site and the extension.
- Rejected, and why: React: nothing on the pages needs it.
- Cost: Another toolchain, Node.
- Look at it again when: the site gets a playground.

### D-25 A launch never waits for the driver

- Problem: any call of the driver may block, and a blocked `launch` would stop the executor.
- Choice: `launch` checks what it knows and returns an event. Memory and submission errors come from the event.
- Rejected, and why: Waiting for the driver at the call: one hanging driver would stop all tasks.
- Cost: A program learns of a refusal only when it awaits. A program with a launch opens the device before `main`, which costs time at the start.
- Look at it again when: never planned, since it is part of the public behavior.

### D-26 The child loads the native library when it starts

Module: M1. Ask the user: no, it is how the parts find each other inside one installation.

- Problem: D-22 puts the call of C++ in a child process, but not how `medusa` finds the library. A linked library would be loaded by every command, also by `check` and the language server.
- Choice: Only the child opens `libmedusa_backend.so`, by its path relative to `medusa` (`../lib`). The development build puts its files into the same layout as the release archive, so there is one rule. The test build opens `libmedusa_backend_testing.so`, the only one that contains planted faults.
- Rejected, and why: Linking: measured on the reference machine, loading LLVM and MLIR takes 20 to 28 ms from the disk cache, of 0.5 s for `check`. A setting for the path: a release has no such settings.
- Cost: A missing library is noticed at the first build, not at the start.
- Look at it again when: the JIT comes in milestone F.

### D-27 Until source can be compiled, a fixed program is named openly

Module: M1. Ask the user: no, no release contains it.

- Problem: M1 has to prove the whole way before there is a front end, and `build` and `run` need something to build.
- Choice: `medusa build --thin INDEX` and `medusa run --thin INDEX` build the one program that is written down in `crates/plan/src/thin.dusa`. Without the option both say that source cannot be compiled yet and exit with 2. M5 removes the option when the front end compiles the same file.
- Rejected, and why: Building it without an option: a `build` that ignores the package in the folder would mislead. Only tests without a command: the way through the command line, the child and the linker is the risk.
- Cost: One option that is thrown away.
- Look at it again when: M5 begins.

### D-28 The backend offers one call from plan to program

Module: M1. Ask the user: no, it is an interface between two crates of the compiler.

- Problem: Section 7 listed `backend::compile` and `backend::link` as two calls. Then a caller could link an object that was never compared with its plan, and FR-35 would rest on every caller doing it right. `run` also needs the file that was linked, not only its name.
- Choice: `backend::build` lowers in the child, validates, links and publishes. The steps are private. It returns the public path together with the opened file.
- Rejected, and why: Two public calls with a type that only validation can make: it keeps the rule as well, but nobody needs the steps apart yet.
- Cost: Whoever needs an object without a program has to add a call.
- Look at it again when: a kernel is compiled apart from its host program (M20), or the cache keeps single objects (M9).

### D-29 The tree keeps every byte, in a form of our own

Module: M2. Ask the user: no, it is an interface inside the compiler.

- Problem: the checker, the formatter and the editor need one tree with every comment and every mistake in it (D-16), and a file with 50,000 links in a chain must not end in a stack overflow.
- Choice: `crates/syntax` has its own tree without a dependency. Tokens and nodes lie flat in the order of the text, and a node knows its kind and its length. Operators of one rank are one node with many operands, read from the left, `??` from the right. Nesting deeper than 128 is a mistake in the source.
- Rejected, and why: The crate `rowan`: it is made for trees that are edited in place, which D-21 rules out, and brings its own way to count references. A typed tree for each construct: the formatter would need a second one that keeps the comments.
- Cost: Whoever reads the tree asks for children by kind. An operator inside a flat chain has no node of its own, so later parts name it by node and number of the operand.
- Look at it again when: the editor has to keep parts of a tree between two versions of a text.

### D-30 The formatter prints from the tree and never repairs code

Module: M2. Ask the user: no.

- Problem: a formatter that changes the meaning of a program or loses a comment is worse than none.
- Choice: it walks the tree once and writes lines. Tokens stay as they are, except a comma before a closing bracket. It refuses a tree with errors, and formatting twice gives the same text.
- Rejected, and why: A general algebra of documents as in Prettier: comments and strings of several lines need exceptions in it that are as large as the direct way. Formatting around mistakes: it moves code whose structure is only guessed.
- Cost: An expression that is too long and has no bracket stays long until the author adds one.
- Look at it again when: people often complain about long conditions.

### D-31 One layout without settings

Module: M2. Answers Q-2. Ask the user: no, the layout can still change before the first release.

- Problem: 1.1 and 1.2.2a fix only indentation and the annotation colon.
- Choice: the layout of [1.N3](specification/syntax.md#1n3-layout-of-medusa-fmt).
- Rejected, and why: Settings for each project: every reader would have to learn several layouts. Keeping the line breaks of the author in brackets: then two people get two layouts.
- Cost: A table that was aligned by hand loses its columns.
- Look at it again when: the user or the newcomers of FR-55 stumble over it.

### D-32 Source files end in `.dusa`

Module: M2. Ask the user: yes, it changes the name of every source file. The user asked for this change on 2026-12-23, before the signoff of M2.

- Problem: the old draft named source files `.med`. The user wants `.dusa`.
- Choice: `.dusa`, in lower case, is the only extension of a source file, for every command, for modules and for tests. A file with another extension is refused with M8002 before it is read. No other name changes: `Medusa.toml`, `Medusa.lock` and the names inside programs stay.
- Rejected, and why: Accepting `.med` as well, or reading it with a warning: nothing was released, so no file of a user has that name, and two extensions would need a rule for `a.med` beside `a.dusa` in one package.
- Cost: The old draft (`docs/Medusa_Technical_Specification.md`) and the records of finished work still say `.med`.
- Look at it again when: never planned, since it is part of the public interface.

The structure of the draft follows [arc42](https://arc42.org/overview/) and [C4](https://c4model.com/diagrams). [Rattle](https://github.com/anthropics/rattle/blob/main/rattle/README.md), [TLA+](https://lamport.azurewebsites.net/tla/tools.html) and [Lean](https://lean-lang.org/doc/reference/latest/Tactic-Proofs/) are the sources of the checking approach.
Approved by the agent on 2026-12-23 (approval of 3-plan is auto): its choice stands. <!-- overlord:agreed 4b7c6bb6 -->


## 12. Exact contracts

| Contract | Where |
|---|---|
| Grammar, tokens and context checks | [grammar](specification/grammar.md), [1.1](specification/syntax.md#11-block-structure) |
| Number formats, rounding, conversions, overflow | [1.2.3 to 1.2.8](specification/syntax.md#123-numeric-types-and-literals), [10.1](specification/library.md#101-reductions-and-statistics) |
| Host names, baselines and profiles | [0.2 to 0.4](specification/targets.md#02-target-platforms) |
| What the first release leaves out | [first release](specification/first-release.md) |
| `Medusa.toml`, commands, exit statuses, tests | [11.1 to 11.2](specification/tools.md#111-project-format) |
| Lockfile, versions and reproducible builds | [11.3](specification/tools.md#113-resolution-and-reproducibility) |
| Interface between Rust and C++ | [12.1.1](specification/compiler.md#1211-compiler-interface-and-verification) |
| Kernel dispatch and device errors | [7.2](specification/kernels.md#72-compute-entry-points), [device protocol](specification/device-protocol.md) |
| C ABI, C types, exported functions | [9.1](specification/interop.md#91-native-boundary) |
| Modules, macros and evaluation | [modules](specification/modules.md) |
| User interfaces | [ui](specification/ui.md) |
| Evidence levels and environments | [12.2.1](specification/gates.md#1221-development-environments-and-evidence) |
| Diagnostics, codes, C ABI, layouts and calls of the runtime, driver interface, evidence, case files, language server, archive | [formats and interfaces](specification/contracts.md) |
| Public names of the standard library | [names](specification/standard-library.md) |

## 13. Performance and capacity

These are goals. Nobody has measured them yet.

| Situation | Machine and settings | Goal | How it is measured |
|---|---|---|---|
| `medusa check` on B.1 | Reference machine, files in the disk cache, no cache of Medusa | At most 0.5 s | Median of 20 runs, process start to exit |
| `medusa build` on B.1 | The same, development profile | At most 3 s | The same, with linking |
| Compiled loops: the sum of 10,000,000 `f64`, the product of two 512 × 512 `f64` matrices, and `train` of B.2 on 100,000 elements | Release profile, `standard` mode, one thread | Each at most 1.5 times C++ | Time of the loop alone without start and input, median of 20 runs, against the same algorithm in C++ from Clang 23.1 with `-O2` and the same bounds and overflow checks. The sizes are proposed |
| A message in the editor after a change | B.1 in VS Code | At most 1 s (proposed) | Last key to visible message, median of 20 |

Report cold and incremental checking with and without property checks, and compiler time apart from code generation. Device figures report build, startup and steady state apart, include transfers and the final synchronization, and name median, tail latency, throughput, peak memory and spread ([12.3](specification/compiler.md#123-verification-and-performance)). The numbers in [6.4](specification/routing.md#64-worked-placement-example) are made up for an example and set no goal.

| Share of the time (goals, all proposed) | `check`, 0.5 s | `build`, 3 s |
|---|---|---|
| Start, load the checked library | 0.1 s | – |
| Parse, names, types | 0.1 s | – |
| Flow IR and analyses | 0.1 s | 0.5 s with the rows above |
| Plan, MLIR and LLVM in the child process | – | 1.5 s |
| Link | – | 0.5 s |
| Reserve | 0.2 s | 0.5 s |

The compiler needs at most 1 GB of memory for B.1. The bodies of the standard library are checked when Medusa is built, not at each run.

## 14. Verification

| Kind of test | What it has to prove |
|---|---|
| Unit and property tests | Each rule of a part, also with random input |
| Conformance cases | Each row of [cases](specification/cases.md): accepted programs give the output, rejected ones the message at the right place |
| Differential tests | Compiled code equals a scalar evaluator in `strict` mode, in both profiles, across shapes and layouts |
| Interface tests | Wrong versions, damaged metadata and dropped guards are rejected |
| Fault injection and replay | Every trace of the device model, on the simulated driver |
| Models | TLC finds no violation, and finds each planted defect |
| Hardware runs | The cases that need `hardware` on the RTX 3060 |
| Virtual machine runs | The Windows programs |
| Fuzzing | No input crashes lexer, parser, formatter, manifest or language server |

Required results of this release. An evidence level stands only where a device is involved.

| Requirement | Gate | Cases | Evidence level |
|---|---|---|---|
| FR-1 | 1, 2 | [SYN01](specification/cases.md#syn01) to SYN02, [SYN05](specification/cases.md#syn05) to SYN07, [SYN10](specification/cases.md#syn10) to SYN11 | – |
| FR-2 | 2 | [SYN03](specification/cases.md#syn03) to SYN04, [SYN08](specification/cases.md#syn08) to SYN09 | – |
| FR-3 | 2 | [TYP01](specification/cases.md#typ01) to TYP06, [TYP07](specification/cases.md#typ07), [TYP08](specification/cases.md#typ08) | – |
| FR-4 | 2, 3 | [NUM01](specification/cases.md#num01) to NUM07, [NUM13](specification/cases.md#num13) to NUM15, [NUM19](specification/cases.md#num19) to NUM21 | – |
| FR-6 | 3, 4 | [NUM16](specification/cases.md#num16) to NUM18, [GPU20](specification/cases.md#gpu20) | `hardware` for GPU20 |
| FR-8 | 3 | [TNS01](specification/cases.md#tns01) to TNS05 | – |
| FR-9 | 3 | [VER01](specification/cases.md#ver01), [VER08](specification/cases.md#ver08) to VER09 | – |
| FR-10 | 3 | [VER02](specification/cases.md#ver02) to VER07, [VER10](specification/cases.md#ver10) to VER11 | – |
| FR-11 | 2, 3 | [OWN01](specification/cases.md#own01) to OWN04, [OWN06](specification/cases.md#own06), [OWN08](specification/cases.md#own08), [OWN11](specification/cases.md#own11), [OWN15](specification/cases.md#own15), [OWN16](specification/cases.md#own16), [OWN17](specification/cases.md#own17), [OWN18](specification/cases.md#own18) | – |
| FR-12 | 2, 3 | [OWN09](specification/cases.md#own09) to OWN10, [OWN12](specification/cases.md#own12) to OWN14, [OBJ02](specification/cases.md#obj02) | – |
| FR-13 | 2, 3 | [OWN05](specification/cases.md#own05), [OWN07](specification/cases.md#own07), [ERR01](specification/cases.md#err01) | – |
| FR-14 | 2, 3 | [OBJ01](specification/cases.md#obj01), [OBJ03](specification/cases.md#obj03) to OBJ08 | – |
| FR-15 | 3 | [OBJ14](specification/cases.md#obj14), [OBJ17](specification/cases.md#obj17), [OBJ18](specification/cases.md#obj18), [OBJ19](specification/cases.md#obj19) | – |
| FR-16 | 4 | [ASY02](specification/cases.md#asy02) to ASY03, [ASY07](specification/cases.md#asy07) | – |
| FR-17 | 4 | [ASY01](specification/cases.md#asy01), [ASY04](specification/cases.md#asy04) to ASY06, [ASY08](specification/cases.md#asy08) to ASY10, [PLN03](specification/cases.md#pln03) | `hardware` for ASY01 and ASY08, `simulated` for the others, each also tried on hardware (D-13) |
| FR-18 | 4 | [PLN04](specification/cases.md#pln04) | – |
| FR-20 | 4 | [GPU01](specification/cases.md#gpu01) to GPU02, [GPU21](specification/cases.md#gpu21) to GPU23, [GPU24](specification/cases.md#gpu24) | `hardware` for GPU02 and GPU23, `simulated` for GPU22. The others need no device |
| FR-25 | 2, 3 | [LIB01](specification/cases.md#lib01) to LIB03, [LIB05](specification/cases.md#lib05), [LIB06](specification/cases.md#lib06) | – |
| FR-35 | 2 | [ABI01](specification/cases.md#abi01) to ABI02, [CLI16](specification/cases.md#cli16) | – |
| FR-36 | 3, 4 | [SAF01](specification/cases.md#saf01) to SAF03, [SAF04](specification/cases.md#saf04), [SAF05](specification/cases.md#saf05) to SAF06 | – |
| FR-38 | 2, 4 | [CLI01](specification/cases.md#cli01) to CLI06 | – |
| FR-39 | 2 | [MOD02](specification/cases.md#mod02) to MOD03 | – |
| FR-40 | 2, 3 | [TGT01](specification/cases.md#tgt01), [TGT03](specification/cases.md#tgt03) to TGT04 | – |
| FR-41 | 2, 3 | [VAL01](specification/cases.md#val01) to VAL07 | – |
| FR-42 | 4 | [EVD01](specification/cases.md#evd01) to EVD02 | – |
| FR-50 | 2 | [CLI07](specification/cases.md#cli07) to CLI08 | – |
| FR-51 | 3 | [CLI09](specification/cases.md#cli09) to CLI11 | – |
| FR-52 | 3 | [LSP01](specification/cases.md#lsp01) to LSP04, [LSP05](specification/cases.md#lsp05) | – |
| FR-53 | 4 | [WEB01](specification/cases.md#web01) to WEB03 | – |
| FR-54 | 2, 4 | [CLI12](specification/cases.md#cli12), [CLI13](specification/cases.md#cli13) to CLI14 | – |
| FR-55 | 4 | [INS01](specification/cases.md#ins01) | – |
| FR-56 | 2 | [CLI15](specification/cases.md#cli15) | – |
| FR-58 | 2, 4 | [LIN01](specification/cases.md#lin01) to LIN05, [LIN06](specification/cases.md#lin06) | – |
| FR-59 | 2 | [ERR02](specification/cases.md#err02) to ERR04 | – |
| FR-60 | 3 | [TST01](specification/cases.md#tst01) to TST05 | – |
| FR-61 | 3, 4 | [TST06](specification/cases.md#tst06) to TST08 | – |
| FR-62 | 4 | [TST09](specification/cases.md#tst09) to TST10 | – |
| FR-63 | 4 | [ASY11](specification/cases.md#asy11) to ASY12 | – |
| NFR-1 | 2, 3 | B.1 and B.2 unchanged in both profiles | – |
| NFR-2 | 1 to 4 | Every case above that expects a rejection, in text and JSON | – |
| NFR-3 | 4 | TLC with [DeviceLoan](specification/models/DeviceLoan.tla), its eight planted defects, replay, 1,000 random cancellations | `simulated`, then `hardware` |
| NFR-4 | 4 | The four rows of section 13, published | `hardware` |
| NFR-5 | 4 | Automatic and manual check of every page and of the extension | – |
| NFR-6 | 4 | The test with three people, published, not blocking | – |

Wrong input and limits are cases of their own, such as SYN02, SYN04, NUM01, VER07, CLI01, CLI12, LSP03 and TGT04. An unsupported construct is FR-54.

## 15. Risks and open questions

### Risks

| Risk | How likely | What is done | How one notices early |
|---|---|---|---|
| The link between Rust, C++ and MLIR costs more than planned | High | A thin program goes through the whole chain first, before the language grows | The first native module takes more than twice its plan |
| The ownership rules reject ordinary code or need annotations | High | B.1, B.2 and a growing set of ordinary programs are checked from the first ownership module on | A sample program needs an annotation that B.1 and B.2 do not |
| The first release is large, and nothing is to be cut | High | Small modules, each usable and signed off. The time is open, the scope is not | The number of finished cases stops growing |
| An optimized variant reuses invalid evidence | Medium | Bind evidence to IR and assumptions, change callees in tests | VER03, VER08 |
| The queue model misses a driver behavior | Medium | Replay on the simulated driver, then cancel at random moments on hardware | NFR-3 |
| Proof search makes checking unpredictable | Medium | Only on request, with published limits | Checking time in every release |
| Work on Linux hides faults on Windows or AMD | Medium | Virtual machine for each Windows case, AMD in a later milestone | TGT03 |
| Fedora updates LLVM away from 23.1 | Medium | Pin the version, change it only with a full conformance run | The build checks the version |
| A foreign owner breaks a lifetime | Low now | Validate at import, document the rest | FFI cases |

### Assumptions

- LLVM and MLIR 23.1 stay available for Fedora 45. Otherwise the project builds its own copy.
- The Windows virtual machine can be reached from Linux by script. Otherwise its cases are run by hand and recorded.
- The NVIDIA driver API can load PTX at run time and report completion. Otherwise gate 4 needs another way into the driver.
- The working folder on the Windows-formatted drive is only used from Linux while it is being worked on. Otherwise file locks and line endings need care.
- LLVM keeps the meaning of checked code after MLIR hands it over, for objects and PTX. The guard comparison ends there. Otherwise a dropped check would show only in the differential tests.
- The evaluator reads the same flow IR as the planner. A mistake in building that graph shows only in the expected output of the cases, so every rule needs at least one case that runs.

### Open questions

- **Q-3**: How large are the published limits of the property check? Until then: 10 s and 1,000,000 evaluated states for each helper. Decide by: the module for property checks.
- **Q-4**: On which Linux systems does the download run besides Fedora 45? Programs that it builds need only glibc 2.34, the toolchain itself needs LLVM. Until then: Fedora 45 only. Decide by: the module for the installable build.
- **Q-5**: Where do the Windows SDK libraries for cross-building come from, and what does their licence permit? Until then: the user supplies them in the folder of `MEDUSA_WINDOWS_SDK`, Medusa never distributes them. Decide by: the module for Windows programs.
- **Q-6**: Does the extension also go to the VS Code Marketplace, which needs an account of the user? Until then: a `.vsix` file on the GitHub release. Decide by: the module for editor support.
- **Q-7**: What does `lint` report in the first release? Until then: unused imports, unused locals, names that hide a prelude entry. Decide by: the module for the remaining commands.

### Answered questions

The user accepted Q-8 to Q-10 on 2026-12-23 with the requirements, and Q-1, Q-11 and Q-12 on the same day with the design. The words "provisional" in FR-56 and NFR-6 refer to them and no longer apply.

| Question | Answer |
|---|---|
| Q-8: Does `medusa` work on one file without a package? | Yes, for `check`, `build`, `run`, `fmt` and `lint` |
| Q-9: Does the test with newcomers hold up the release? | No, its result is published |
| Q-10: Which parts of the standard library come first? | The split in [what the first release leaves out](specification/first-release.md#standard-library) |
| Q-1: Are the public names of the standard library right? | Yes, as in [the names](specification/standard-library.md) |
| Q-11: Which public operations does `ptr[T]` have? | Those under [raw memory](specification/standard-library.md#raw-memory). `offset` needs `unsafe`, and `bitcast` may change the type of a pointer |
| Q-2: Which layout does `medusa fmt` give beyond 1.1 and 1.2.2a? | The one of [D-31](#d-31-one-layout-without-settings): 100 columns, one element in each line of a broken bracket, comments stay where they are |
| Q-12: What may a kernel of the first release take as parameters? | Tensors, numbers and `bool` ([row 7.2](specification/first-release.md#later-constructs)) |

## 16. Milestones

Each milestone is a release. The modules are in the roadmap. The gates and their exit criteria stand in [12.2](specification/gates.md#122-implementation-sequence).

| Milestone | What one can do afterwards | Builds on | Check that ends it |
|---|---|---|---|
| A: CPU programs and NVIDIA compute | Write, check, prove, test and run CPU programs on Linux and Windows and kernels on NVIDIA, with editor support and a website | None | Gates 1 to 4 closed fully, every row of [section 14](#14-verification) |
| B: AMD and hybrid planning | Let the compiler choose between CPU, NVIDIA and AMD | A | Gate 5, repeated on the AMD laptop |
| C: Libraries and bridges | Packages, specialization, differentiation, dataframes, Python and C | A | Gate 6 |
| D: Vulkan and FP8 | Shaders and compute through Vulkan on Linux, FP8 numbers | B | Gate 7a |
| E: Direct3D 12 | The same through Direct3D 12 on Windows | D | Gate 7b |
| F: Code at compile time and run time | Macros, evaluation, JIT | C | Gate 8 |
| G: Distributed training | Train on several machines | B, C | Gate 9 |
| H: User interfaces on Linux | Windows, widgets, plots, node graphs | D | Gate 10a |
| I: User interfaces on Windows | The same on Windows | E, H | Gate 10b |
| Omega: The toolchain on Windows | Build on Windows as on Linux, everything in this document done | all | Gate 11 and all deferred checks |

Inside A the two largest risks come first: a thin program through Rust, C++, MLIR and LLVM, then the ownership checker on ordinary programs.

## 17. Words

| Word | Meaning here |
|---|---|
| ABI | Application binary interface between separately compiled code |
| AOT / JIT | Compilation ahead of time / optional specialization at run time |
| Baseline | The checked variant that always remains legal |
| Budget | A limit on what a function may use, counted while a test runs (11.2.5) |
| Case | A row of [cases](specification/cases.md) with an ID such as OWN06, one required result |
| Commit | The decision that makes the output of an operation available or discards it, separate from a checkpoint or channel commit |
| Component | A language construct with behavior (OOP.1), not a part of the compiler |
| Contract | What a signature promises: access, lifetimes, effects, errors, numerical mode |
| Evidence level | Whether a result came from a simulator, a software device or physical hardware |
| Gate | A step of the implementation sequence (12.2), closed provisionally or fully |
| Guard | A condition checked at run time before a dependent action |
| IR | Intermediate representation of the checked program |
| Kernel | A function that runs on a device for each index of a grid |
| Linear type | A type whose values must be consumed and are never dropped automatically (3.13) |
| Loan | Permission to access storage for a bounded time |
| Obligation | A condition attached to one operation |
| Plan | The chosen schedule with its devices, transfers and guards |
| Profile | Core, Host or Device (0.4), or a build profile (11.1) |
| Property test | A test with generated inputs. It samples, while a property check (11.2.1) proves |
| Quarantine | Permanent isolation of storage that a device may still access |
| Quiescence | Confirmation that an operation can no longer access its storage |
| Record | A language construct that holds data |
| Refinement | A type limited by a predicate |
| Software device | A real graphics API implemented on the CPU, such as llvmpipe or WARP |
| TLC | The checker that explores the finite TLA+ model |
| Trap | Abort of the process at a failed mandatory check |
| Visibility | The memory ordering and cache state that a consumer needs to see completed writes |

## 18. History

| Date | What changed | Why |
|---|---|---|
| 2026-12-23 | First version, made from draft 0.7.5 and the verification review. The history of the drafts stays in the original. | Standard form for the project |
| 2026-12-23 | Added D-12 to D-17, FR-50 to FR-56, NFR-2, NFR-4 to NFR-6 and the cases CLI07 to CLI15, GPU20 to GPU23, LIB06, TYP07, TYP08, OBJ17 to OBJ19, OWN16, SAF04, SAF05, PLN07, TGT05, LSP, WEB and INS, and FR-57 for a later release. Split seven requirements into this release and later (FR-43 to FR-49). Resolved the contradiction between EVD01 and the simulated device cases. | Answers of the user at intake |
| 2026-12-23 | Named every `DeviceError`, required a message from each trap, listed what the first release leaves out, gave the device model a configuration for each planted defect, and corrected late timeouts in the table of device states. CLI02, CLI04, PLN03 and TGT03 ask for more than in the draft. | The second reader. Single files and the newcomer test are provisional, since the user was not there |
| 2026-12-23 | Wrote part 2: layout, interfaces, formats, names of the standard library, D-18 to D-24. Added the flows of section 5 and the cases OWN17, OWN18, LSP05, CLI16 and GPU24. | The design, after a second agent argued against it |
| 2026-12-23 | Added the interface between program and runtime, the fault record of kernels, the test build and more fields for cases. Errors of the driver always come from the event. SAF06 is split from SAF04, and ABI02, ASY02, CLI14 and GPU22 are more exact. | The second reader of part 2 |
| 2026-12-23 | A guard counts for an access only when it dominates it, each kernel is its own module, runtime functions take only simple values, devices are opened before `main`. | The second look at part 2 |
| 2026-12-23 | The driver's answer moves an operation to Submitted, and loans of queued work end only after a confirmed removal, also when another operation is lost. Guards count within one function and for every copy of an access. Proposals for raw memory (Q-11) and for the parameters of kernels (Q-12). | A fresh reader of the last corrections |
| 2026-12-23 | Added D-26 (the child loads the native library) and D-27 (a fixed program until M5). The formats now fix the text of `progress`, the signature in the metadata, the message of a trap, and that IDs stand on operations of the `llvm` dialect. | The plan of M1, after a trial of the whole way with LLVM 23.1.8 |
| 2026-12-23 | Added D-28: `backend::build` replaces `backend::compile` and `backend::link` in section 7. | The review of M1 found that the code offers one call |
| 2026-12-23 | Added D-29, D-30 and D-31, which answer Q-2, and `syntax::decode`. Settled what the grammar left open: `??` in brackets, `shared[T]`, numbers beside a point, fields of interpolated strings, documentation of variants, a comma after the last assigned value, byte order marks and lone carriage returns. The formats now fix the text form of long lists of messages and how the runner calls Medusa. | The plan of M2, after a trial of parser, formatter, commands and runner on every example |
| 2026-12-23 | 1.11 says what `\u{...}` holds: one or more hexadecimal digits, with leading zeros allowed. | The dispute about the test of M2.2.2 |
| 2026-12-23 | 1.1 says that a field, parameter or variable cannot be named `to`. The rule itself is unchanged. | The disputes about the tests of M2.2.5 and M2.2.6 |
| 2026-12-23 | Appendix A and 1.N3 say that a space before the bracket does not decide whether `shared` and `weak` begin a type. Their place does. | The dispute about the test of M2.3.1 |
| 2026-12-23 | Appendix A says when an access word or `copy` is a name. 1.N3 adds the target policy and the index after `on` to the brackets without a last comma. The grammar is unchanged. | The first bug hunt in M2 |
| 2026-12-23 | Appendix A says that `write (` in an index has the tree of a call, and that name resolution finds the access before a type in parentheses. The grammar is unchanged. | The second bug hunt in M2 |
| 2026-12-23 | 1.N3 says which of several equally long brackets breaks, and which empty lines around comments and documentation stay. Appendix A says that `(p)` in a pattern is a group. The grammar is unchanged. | The review of M2 |
| 2026-12-23 | Added D-32: source files end in `.dusa` instead of `.med`, everywhere and without an alias. This changes FR-56, 8.1, 9.1, 11.1, 11.2, the formats, the cases and the examples. | The user's decision before the signoff of M2 |
| 2026-12-23 | 1.N3 says how deep a comment line before a closing bracket stands, that it is no element, and that an added comma counts for the length of its line. | The second review of M2 |
| 2026-12-30 | Added linear types (3.13), `errdefer` (4.4), racing and time limits (5.1.1), generated tests, budgets, repeatable orders of tasks (11.2.4 to 11.2.6), and for later releases comparing targets, device budgets, replaceable services, affected tests and changing a running interface. FR-58 to FR-68, D-33 to D-38, the cases LIN, TST, CMP, BUD, SVC, SEL and HOT, ERR02 to ERR04, ASY11 and ASY12. No earlier requirement changed. | The user asked for the features of Blood that help Medusa |
| 2027-01-01 | Added D-40: a literal takes the type of a value that it must agree with, also outside of arithmetic (1.2.3). D-39 belongs to M23 and comes with it. | The quality check and the review of M3 |
| 2027-01-01 | 1.N3 says when a comment is on its own line, where an added comma counts, that a line is measured with the bracket that breaks, that spaces at the end of a `#` comment go, and that `fmt` leaves the comma of `write(...)` in an index alone. 1.1 says what a level of nesting is. Appendix A says which `write (` in an index can hold a type. The grammar is unchanged. | The plan of M23, from the findings of M2 |
| 2027-01-01 | Added D-39: `medusa fmt` reports a file that the user may not write and leaves it as it is (11.2). | The plan of M23 |
| 2027-01-01 | Added D-41: a number without a context takes its default type at the end of its statement, and later uses do not change it (1.2.3, 2.10). An empty list can also be settled as a part of a tuple, a dictionary or another value (2.10). | Planning of M26: the two clauses left open which of them holds |
| 2027-01-01 | Added D-42: the step of a range may have any integer type, and a literal step does not take its type from the bounds (1.7.1). | The quality check of M26: an older test and the plan read 1.7.1 differently |
| 2027-01-01 | Added D-43: a value that `check` cannot decide is an internal fault with M9002 and exit status 3, in every build. Two planted faults test it. | The second review of M26: a released `medusa` passed wrong programs in silence |
| 2027-01-01 | Added D-44: a comprehension is a loop, so the code behind it is reachable even when its item never completes, and such an item gives no element type (1.16). | The third review of M26: a missing `return` behind such a comprehension passed |
| 2027-01-01 | Added D-45: when two uses of an open list disagree, the first one decides, also through a loop variable, a slice, a copy or a plain comprehension (2.10). | Two tests of M27 blamed different lines of the same program |
| 2027-01-01 | Added D-46: a type that is found holds as if it were written, and only a use that allows exactly one type decides it (2.10). | The quality check and the review of M27: right programs were refused because of `a == 1` or `k: int? = a` |
| 2027-01-01 | Added D-47: a use decides each empty list inside a value on its own, also inside a tuple, and the key of a dictionary decides (2.10). | The second review of M27: a list of tuples with one empty list inside was refused |
| 2027-01-01 | Added D-48, D-49 and D-50: what a loop does with elements that move, where `move` has to stand, and that ownership is checked after the types (3.1, 3.2, 3.6). | Planning of the ownership checker: 3.2 and 3.6 left these open |
| 2027-01-02 | Added D-51 and D-52: the engine is taken out of the move check with the loans, and a function that takes a value over without saying so is no function value (1.20, 3.2). A conditional argument carries `move` in each arm, and a loop over one lends unless each arm is handed over (3.2, 3.6). | Quality check and review of the ownership checker: 16 urgent findings with four roots |
| 2027-01-02 | Added D-53 and D-54: what may be changed through a slice (1.15), and what a second value does to the order of clean-up (3.12). D-51 names two walks that move onto the shared engine too. | Second review of the ownership checker: a parameter could be changed through a slice, and an order of clean-up was wrong |
