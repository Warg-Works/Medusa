# Roadmap

Version: 0.1.0-2

<!--
Work has names: milestones A to Z, then AA, AB; modules M1, M2; features M1.1; tasks M1.1.1. A name never changes and says nothing about the version.
Module:  ### [ ] M<N> <title> | depends: <names or none>
Feature: - [ ] M<N>.F F <title>
Task:      - [ ] M<N>.F.K T <title> | test: <path>
Evaluation:  - [ ] M<N>.F.K E <title> | report: <path>   (a comparison ending in a decision the user approves; no test:)
Optional feature field: look: empty, filled, dark, small window   (what the user sees; the check saves one picture of each, and the agent looks at them)
Module field, with a specification: covers: FR-1, NFR-2   (the requirements that it builds)
Module field, at technical: parts: jobs, api   (the parts of section 7 that it builds; their proofs have to pass)
Optional field of a feature or task: issue: 12   (the reported issue on GitHub that it takes care of; it is answered and closed after the merge into dev)
Optional module field: platforms: win32, linux   (sys.platform names; the module needs a passing check from each)
Modules tested together stand under one heading `## Milestone <letters> <title>`. The last one, the final checking of everything, is `## Milestone Omega <title>`.
All milestones stand here from the first design on. One whose turn has not come has only its heading and below it one line: what one can do when it is finished.
N goes on over milestones. A defect in a module that is signed off becomes a feature of that module, titled `F Fix: <problem>`.

Versions follow Semantic Versioning (semver.org). Each milestone is a release, MAJOR.MINOR.PATCH, given at its handoff. It raises MINOR,
PATCH with `| fixes` after its title (it only repairs), MAJOR with `| breaks: D-<n>` (that decision changes what users have, and waits for their yes; below 1.0.0 MINOR).
Omega is 1.0.0. `| release: <version>` is a version that the user chose. Each signed-off module, and each fix after a signoff, is a pre-release
of the release that it goes into: 0.4.0-1, 0.4.0-2, then 0.4.0. Version is the latest of them, Released the last release. Versions from before v0.13 stay as they are.
Only `work.py` ticks a box, writes evidence fields and changes the versions.
Evidence fields: gate: <id> | gate-<platform>: <id> | red: <id> green: <id> | decided: <date> | signoff: <date> | version: <its pre-release>
Written by `work.py wait`: waits: <user, outside or a name> since <date>: <why> | answer: <the question and what the user said> | merged: <date>
| unseen: <date>: <what changed for people, with both pictures; the release waits until the user saw it>. Several are parted by “ // ”.
A repair in the Backlog that the user agreed to ends with (agreed): it is done when everything else waits.
Also written by tools: planned: <date> | was: <its number before v0.7.1>
-->

## Milestone A CPU programs and NVIDIA compute

### [x] M1 A thin program through the whole compiler | depends: none | covers: FR-35, NFR-2 | deviates: D-26, D-27, D-28 | ui: none | path: full | hunts: 2 | failed hunts: 1 | hunted: 2026-12-23 f02a7da0ba43 a87eb237a3d1 | docs: 2026-12-23 | gate: 3f9b49b98c07 | inspected: 2026-12-23 2a2176059ca0 | signoff: 2026-12-23 | version: 0.1.0-1 | review: pending

A fixed small program with one bounds check goes from Rust as MLIR text through C++, LLVM and the linker, and runs. Wrong versions, a dropped check and a crash of LLVM are caught. First, because it is the largest risk. It brings a small `build` and `run` for both profiles, which M9 completes. Its cases are Rust tests until M2 has the runner.

Cases: [ABI01](../../docs/specification/cases.md#abi01), [ABI02](../../docs/specification/cases.md#abi02), [CLI16](../../docs/specification/cases.md#cli16)

- [x] M1.1 F The native library compiles a module or refuses it | gate: e7464ffa4902
  - [x] M1.1.1 T Another ABI or IR version is refused before anything else is read | test: native/tests/versions_test.cpp | red: 410447d3bc16 | green: 7f8a52385fdd
  - [x] M1.1.2 T A valid module becomes an object with its metadata | test: native/tests/compile_test.cpp | red: bbac71e9a01a | green: 0f44d965e88f
  - [x] M1.1.3 T A broken or unsupported module gives a message and no artifact | test: native/tests/refusals_test.cpp | red: df21dd0e3e3e | green: 2f7638d771bf
  - [x] M1.1.4 T An access lists exactly the guards that hold on every path to it | test: native/tests/guards_test.cpp | red: 82e85f644d66 | green: cdc1416064a5
- [x] M1.2 F Rust knows what it asked for | gate: fc3baef6a265
  - [x] M1.2.1 T A message without a place in a file is written as text and as JSON | test: crates/report/tests/unplaced.rs | red: 58a97ae44a03 | green: 82328d1da0dc
  - [x] M1.2.2 T The plan of the thin program holds its contract, places and settings | test: crates/plan/tests/thin.rs | red: 844b6e476e2c | green: b5f99a807852
  - [x] M1.2.3 T Metadata that differ from the contract or are damaged are rejected | test: crates/backend/tests/validate.rs | red: 3cef0d82dc69 | green: 9fa65ee56273
- [x] M1.3 F medusa builds and runs the program | gate: 092f634a5036
  - [x] M1.3.1 T The runtime writes output, and a trap names check, values and place | test: crates/runtime/tests/runtime.rs | red: 79dc0fa9f236 | green: d36409d878d5
  - [x] M1.3.2 T medusa build makes a working program in both profiles | test: crates/cli/tests/build.rs | red: fce0174f2f97 | green: aa0def9b0ea5
  - [x] M1.3.3 T medusa run passes on the exit status and reports a signal | test: crates/cli/tests/run.rs | red: 1c0bcddad4a8 | green: 17a58d157e75
  - [x] M1.3.4 T A wrong command line and a missing part of the installation are named | test: crates/cli/tests/refusals.rs | retest: 8bf278c795c4769328f3932f4a297e01d81ced455af6cda710c8785dc7c3f7e8 | red: 9131c339bf26 | green: c57f003bdf73
- [x] M1.4 F A faulty native library is caught | gate: df0fbc77ada7
  - [x] M1.4.1 T A library of another version is refused | test: crates/cli/tests/abi01.rs | red: 383f7052b9d3 | green: 365f956fa2f2
  - [x] M1.4.2 T A dropped guard and a detached access are refused | test: crates/cli/tests/abi02.rs | red: 71615e455030 | green: c1e915d30c34
  - [x] M1.4.3 T A crash of the library is an internal fault that names the function | test: crates/cli/tests/cli16.rs | red: 37f3d622e40e | green: 9172a11eee92
  - [x] M1.4.4 T The ordinary build contains no planted faults | test: tools/release_build_test.py | red: d95b0e8291e3 | green: fb46f9a29806
- [x] M1.5 F Fix: each concurrent run executes its own build | gate: 28488049d4ad
  - [x] M1.5.1 T medusa run starts the program it built while others build in the same folder | test: crates/cli/tests/overlap.rs | red: 4afa4c2099ed | green: 1c79da8e551f

### [x] M2 Source text and messages | depends: none | covers: FR-1, NFR-2 | deviates: D-29, D-30, D-31, D-32 | ui: none | path: full | hunts: 3 | failed hunts: 3 | hunted: 2026-12-23 0394acc88022 671379e666d8 | leftovers: M23 | docs: 2026-12-23 | gate: 5e4df21030ab | inspected: 2026-12-23 b2ae344ae281 | signoff: 2026-12-23 | version: 0.1.0-2 | review: pending

Lexer, tree that keeps everything, recovery after errors, `medusa fmt`, messages as text and JSON, the runner for cases, and a small `check` for one file, which M9 completes. Settles Q-2.

Cases: [SYN01](../../docs/specification/cases.md#syn01), [SYN02](../../docs/specification/cases.md#syn02), [SYN06](../../docs/specification/cases.md#syn06), [SYN10](../../docs/specification/cases.md#syn10), [SYN11](../../docs/specification/cases.md#syn11)

- [x] M2.1 F A message points at its place in the source | gate: 3ba9877626f9
  - [x] M2.1.1 T A message with a place is written as text and as JSON | test: crates/report/tests/placed.rs | red: 44f11815dd5e | green: ed19024b4d4f
  - [x] M2.1.2 T Messages come in one order, at most 100 of a kind, and the summary counts all | test: crates/report/tests/order.rs | red: deec4e5bb712 | green: 4ed2c43a4b92
- [x] M2.2 F Source text becomes a tree that keeps every byte | gate: 635d5bec28ab
  - [x] M2.2.1 T Every byte is kept, and what is no Medusa text is named | test: crates/syntax/tests/characters.rs | red: 0842c57dbe6a | green: e17fed857387
  - [x] M2.2.2 T Strings, escapes and the fields of interpolated strings | test: crates/syntax/tests/strings.rs | retest: c94f8f39b81f3a86ffd7be7103106f155efac1c86105df2625afdf3a0ba37fcf | red: b7d60966f82f | green: a18e202d25d8
  - [x] M2.2.3 T Lines, blocks, brackets, comments and documentation | test: crates/syntax/tests/lines.rs | red: 35417b13a1f8 | green: 36b5465eb106
  - [x] M2.2.4 T Every operator binds as in 1.9 and every expression has its node | test: crates/syntax/tests/expressions.rs | red: fd898b6d582c | green: 3e12eed5a5c5
  - [x] M2.2.5 T Every declaration and type has its node, and every example parses | test: crates/syntax/tests/declarations.rs | retest: f4dc4de65be8ca94a4b18439a6ae88e30fddd5d67ee491899cf590e4bfe43167 | red: 4bdff3903ad7 | green: 76155b4b4984
  - [x] M2.2.6 T Every statement and pattern has its node | test: crates/syntax/tests/statements.rs | retest: 7a27adec15f297ea0ed25aa281d7b9195d436edbb4cdddbadb6d524a72b2a0de | red: 508a0a88164d | green: 97767f0ac715
  - [x] M2.2.7 T One mistake gives one message, and no input crashes or hangs the parser | test: crates/syntax/tests/recovery.rs | red: 848e0e0bf37e | green: 87f6b9fa6ffe
  - [x] M2.2.8 T The list of codes shows the real messages | test: crates/syntax/tests/codes.rs | red: f3edeb975eb8 | green: 030a85ae6803
- [x] M2.3 F Formatting gives one layout | gate: 0cbe603be4e5
  - [x] M2.3.1 T Spaces, indentation and empty lines | test: crates/syntax/tests/layout.rs | red: 1d1c13fa1ea8 | green: e435b1795cec
  - [x] M2.3.2 T A line of more than 100 columns is broken in its brackets | test: crates/syntax/tests/breaking.rs | red: aa94dbb203c8 | green: 9d55da8135aa
  - [x] M2.3.3 T Every comment stays, at its place | test: crates/syntax/tests/comments.rs | red: e5c6d8b6634c | green: cf20300a0579
- [x] M2.4 F medusa check and medusa fmt work on one file | gate: 191098a6642d
  - [x] M2.4.1 T check reports every mistake as text and as JSON, and a wrong command line is named | test: crates/cli/tests/check.rs | red: 79f748f94e33 | green: 348a46a04535
  - [x] M2.4.2 T fmt writes the layout without damaging a file, and fmt --check only reports | test: crates/cli/tests/fmt.rs | red: 658471aeff24 | green: 8912deb174ba
- [x] M2.5 F Cases run from files | gate: 09415cbeeb09
  - [x] M2.5.1 T The runner finds out whether Medusa does what a case asks for | test: crates/conformance/tests/runner.rs | red: ee5949a21f8b | green: c1f6d38694fb
  - [x] M2.5.2 T tools/dev.py cases runs the syntax cases and those of M1 | test: tools/cases_test.py | red: 8dcb5cd5b183 | green: dc63f265edb5
- [x] M2.6 F Fix: Expected test failures do not swamp the host crash reporter | gate: 40cc9806f9d1
  - [x] M2.6.1 T Container and native test children inherit a one-byte core limit | test: tools/core_limit_test.py | red: e3d061877f00 | green: 6d1e04c096f8
- [x] M2.7 F Fix: What the first hunt found in check and fmt | gate: a0ed1fe31296
  - [x] M2.7.1 T The target policy of main is read the same on one line and on several | test: crates/syntax/tests/policy.rs | red: 49fbf842c42b | green: c99b51bfed8e
  - [x] M2.7.2 T Access words and copy are names where nothing follows that they describe | test: crates/syntax/tests/binders.rs | red: 0c33f8b03902 | green: 9debb3df806a
  - [x] M2.7.3 T check accepts what fmt writes, also where a bracket takes no last comma | test: crates/cli/tests/round_trip.rs | red: 4f969e7cea47 | green: 0fd85a79d4d4
- [x] M2.8 F Fix: What the second hunt found in check and fmt | gate: 36d29c0c188a
  - [x] M2.8.1 T An index can call write, and a type in parentheses stays readable | test: crates/syntax/tests/write_call.rs | red: ed0c29790680 | green: 9a31e2be0c01
- [x] M2.9 F Fix: What the review found in fmt | gate: 80f3ca9a12f0
  - [x] M2.9.1 T A comma from the formatter does not choose another bracket | test: crates/syntax/tests/ties.rs | red: e207263a66b3 | green: 172057790d5d
  - [x] M2.9.2 T Only the empty line at the start of a block or before a branch goes | test: crates/syntax/tests/gaps.rs | red: 6344b26759ec | green: 81dc7142a75a
  - [x] M2.9.3 T Formatting neither attaches nor detaches documentation | test: crates/syntax/tests/detached.rs | red: 6f2e2df4ec98 | green: 65a06b835add
  - [x] M2.9.4 T A pattern in parentheses is a group and gets no comma | test: crates/syntax/tests/pattern_group.rs | red: d942701b25f5 | green: 74a00c7bda8e
- [x] M2.10 F Source files end in .dusa | gate: 313ac458460a
  - [x] M2.10.1 T check and fmt read a .dusa file and refuse every other extension | test: crates/cli/tests/extension.rs | red: ee8c6dc9ab93 | green: fb8aee09fbd1
- [x] M2.11 F Fix: What the second review found in fmt | gate: 53bdaa76a55d
  - [x] M2.11.1 T A comment line before a closing bracket is no element | test: crates/syntax/tests/last_comment.rs | red: e1b364e3a70a | green: 6f6ed0f9993d
  - [x] M2.11.2 T An added comma counts for its line, also with a comment behind it | test: crates/syntax/tests/comma_width.rs | red: 67c614127809 | green: f710b05b6eb2
  - [x] M2.11.3 T A comment line before an operator stands as deep as the operator | test: crates/syntax/tests/operator_comment.rs | red: ad2d9f8fde35 | green: 9beb501b8804

### [ ] M3 Names and types | depends: M2 | covers: FR-3, FR-4, FR-54, NFR-2

Names, numbers, inference and function signatures, a broken function does not stop the others, constructs of later releases are named.

Cases: [TYP01](../../docs/specification/cases.md#typ01), [TYP02](../../docs/specification/cases.md#typ02), [TYP06](../../docs/specification/cases.md#typ06), [NUM01](../../docs/specification/cases.md#num01), [NUM04](../../docs/specification/cases.md#num04), [CLI12](../../docs/specification/cases.md#cli12)

### [ ] M4 Ownership checker | depends: M3 | covers: FR-11, FR-12, NFR-1, NFR-2

Flow graph of each function and the engine on it: moves, initialization, loans, cleanup. A growing set of ordinary programs has to pass without annotations. The second large risk, so it comes before most of the language. Until M8 the checker knows the signatures of `list`, `slice`, `str` and `print` as built in.

Cases: [OWN02](../../docs/specification/cases.md#own02), [OWN03](../../docs/specification/cases.md#own03), [OWN06](../../docs/specification/cases.md#own06), [OWN08](../../docs/specification/cases.md#own08), [OWN09](../../docs/specification/cases.md#own09), [OWN15](../../docs/specification/cases.md#own15), [OWN17](../../docs/specification/cases.md#own17), [OWN18](../../docs/specification/cases.md#own18)

### [ ] M5 Numbers, control flow and traps | depends: M1, M4 | covers: FR-1, FR-2, FR-4, FR-38

Functions, loops, ranges and checked arithmetic run, and a trap says what failed and where. The evaluator gives the reference for the differential tests.

Cases: [SYN03](../../docs/specification/cases.md#syn03), [SYN04](../../docs/specification/cases.md#syn04), [SYN07](../../docs/specification/cases.md#syn07), [SYN09](../../docs/specification/cases.md#syn09), [NUM05](../../docs/specification/cases.md#num05), [NUM07](../../docs/specification/cases.md#num07), [NUM13](../../docs/specification/cases.md#num13), [NUM15](../../docs/specification/cases.md#num15), [NUM19](../../docs/specification/cases.md#num19), [NUM20](../../docs/specification/cases.md#num20), [NUM21](../../docs/specification/cases.md#num21), [CLI01](../../docs/specification/cases.md#cli01)

### [ ] M6 Records, components and matching | depends: M5 | covers: FR-1, FR-3, FR-4, FR-12, FR-13, FR-14, NFR-2

Records, enums, unions, refinements, components, options, results, `?`, `defer`, and the arithmetic and conversions that return `Err`. Until M11 the checker knows the signature of `cell` as built in.

Cases: [SYN05](../../docs/specification/cases.md#syn05), [TYP04](../../docs/specification/cases.md#typ04), [TYP05](../../docs/specification/cases.md#typ05), [TYP08](../../docs/specification/cases.md#typ08), [NUM02](../../docs/specification/cases.md#num02), [NUM03](../../docs/specification/cases.md#num03), [NUM06](../../docs/specification/cases.md#num06), [OWN10](../../docs/specification/cases.md#own10), [OWN13](../../docs/specification/cases.md#own13), [OBJ01](../../docs/specification/cases.md#obj01), [ERR01](../../docs/specification/cases.md#err01)

### [ ] M7 Generic types and raw memory | depends: M6 | covers: FR-3, FR-15, FR-36, NFR-2

Generic types and functions, the built-in bounds such as `Numeric` and `Ordered`, `ptr[T]` with the operations for [raw memory](../../docs/specification/standard-library.md#raw-memory), and `unsafe`. The library is written with them.

Cases: [TYP03](../../docs/specification/cases.md#typ03), [TYP07](../../docs/specification/cases.md#typ07), [OBJ14](../../docs/specification/cases.md#obj14), [SAF02](../../docs/specification/cases.md#saf02)

### [ ] M8 Text, lists and statistics | depends: M7 | covers: FR-2, FR-11, FR-13, FR-25, FR-38, FR-41, NFR-1

The first part of the library, written in Medusa. B.1 runs unchanged. Library functions that take a function, such as `map` and `sort_by`, come with M10.

Cases: [SYN08](../../docs/specification/cases.md#syn08), [VAL01](../../docs/specification/cases.md#val01), [VAL04](../../docs/specification/cases.md#val04), [VAL05](../../docs/specification/cases.md#val05), [VAL06](../../docs/specification/cases.md#val06), [VAL07](../../docs/specification/cases.md#val07), [OWN04](../../docs/specification/cases.md#own04), [OWN05](../../docs/specification/cases.md#own05), [LIB01](../../docs/specification/cases.md#lib01), [LIB02](../../docs/specification/cases.md#lib02), [CLI02](../../docs/specification/cases.md#cli02)

### [ ] M9 Packages and commands | depends: M8 | covers: FR-38, FR-39, FR-40, FR-50, FR-56, NFR-2

`Medusa.toml`, modules, `new`, `init`, `check`, `build`, `run`, `test`, `inspect`, single files, the cache. Closes gates 1 and 2.

Cases: [MOD02](../../docs/specification/cases.md#mod02), [MOD03](../../docs/specification/cases.md#mod03), [TGT04](../../docs/specification/cases.md#tgt04), [CLI03](../../docs/specification/cases.md#cli03), [CLI05](../../docs/specification/cases.md#cli05), [CLI06](../../docs/specification/cases.md#cli06), [CLI07](../../docs/specification/cases.md#cli07), [CLI08](../../docs/specification/cases.md#cli08), [CLI15](../../docs/specification/cases.md#cli15)

### [ ] M10 Traits, overloads and closures | depends: M9 | covers: FR-11, FR-12, FR-14, FR-15, NFR-2

Traits, delegation, inheritance, own bounds, operators, `dyn`, closures, and the library functions that take one.

Cases: [OBJ02](../../docs/specification/cases.md#obj02), [OBJ03](../../docs/specification/cases.md#obj03), [OBJ04](../../docs/specification/cases.md#obj04), [OBJ05](../../docs/specification/cases.md#obj05), [OBJ06](../../docs/specification/cases.md#obj06), [OBJ07](../../docs/specification/cases.md#obj07), [OBJ08](../../docs/specification/cases.md#obj08), [OBJ17](../../docs/specification/cases.md#obj17), [OBJ18](../../docs/specification/cases.md#obj18), [OBJ19](../../docs/specification/cases.md#obj19), [OWN11](../../docs/specification/cases.md#own11), [OWN12](../../docs/specification/cases.md#own12), [OWN14](../../docs/specification/cases.md#own14)

### [ ] M11 Collections, memory and files | depends: M10 | covers: FR-11, FR-40, FR-41

Dictionaries, sets, shared ownership, `cell`, arenas, files, time, the environment, the Core profile.

Cases: [VAL02](../../docs/specification/cases.md#val02), [OWN16](../../docs/specification/cases.md#own16), [TGT01](../../docs/specification/cases.md#tgt01)

### [ ] M12 Tensors on the CPU | depends: M10 | covers: FR-4, FR-6, FR-8, FR-11, FR-25, FR-41, NFR-1, NFR-4

Shapes, views, broadcasting, reductions, numerical modes, mathematics. B.2 runs unchanged.

Cases: [TNS01](../../docs/specification/cases.md#tns01), [TNS02](../../docs/specification/cases.md#tns02), [TNS03](../../docs/specification/cases.md#tns03), [TNS04](../../docs/specification/cases.md#tns04), [TNS05](../../docs/specification/cases.md#tns05), [NUM14](../../docs/specification/cases.md#num14), [NUM16](../../docs/specification/cases.md#num16), [NUM17](../../docs/specification/cases.md#num17), [NUM18](../../docs/specification/cases.md#num18), [VAL03](../../docs/specification/cases.md#val03), [LIB03](../../docs/specification/cases.md#lib03), [LIB05](../../docs/specification/cases.md#lib05), [OWN01](../../docs/specification/cases.md#own01)

### [ ] M13 Proven checks and properties | depends: M12 | covers: FR-9, FR-10, NFR-2

Checks that are proven disappear, `inspect --compiler` says why, `check --prove` decides a property. Settles Q-3.

Cases: [VER01](../../docs/specification/cases.md#ver01), [VER02](../../docs/specification/cases.md#ver02), [VER03](../../docs/specification/cases.md#ver03), [VER04](../../docs/specification/cases.md#ver04), [VER05](../../docs/specification/cases.md#ver05), [VER06](../../docs/specification/cases.md#ver06), [VER07](../../docs/specification/cases.md#ver07), [VER08](../../docs/specification/cases.md#ver08), [VER09](../../docs/specification/cases.md#ver09), [VER10](../../docs/specification/cases.md#ver10), [VER11](../../docs/specification/cases.md#ver11)

### [ ] M14 Threads, locks and parallel loops | depends: M11, M12 | covers: FR-13, FR-25, FR-36, NFR-2

Threads, atomics, locks, `parallel for`.

Cases: [SAF01](../../docs/specification/cases.md#saf01), [SAF03](../../docs/specification/cases.md#saf03), [SAF04](../../docs/specification/cases.md#saf04), [LIB06](../../docs/specification/cases.md#lib06), [OWN07](../../docs/specification/cases.md#own07)

### [ ] M15 Programs for Windows | depends: M11, M12 | covers: FR-40

`medusa build` on Linux makes programs that give the same output in the Windows virtual machine. Settles Q-5.

Cases: [TGT03](../../docs/specification/cases.md#tgt03)

### [ ] M16 Editor support | depends: M9 | covers: FR-52, NFR-2, NFR-4, NFR-5

`medusa lsp` and the VS Code extension. Settles Q-6.

Cases: [LSP01](../../docs/specification/cases.md#lsp01), [LSP02](../../docs/specification/cases.md#lsp02), [LSP03](../../docs/specification/cases.md#lsp03), [LSP04](../../docs/specification/cases.md#lsp04), [LSP05](../../docs/specification/cases.md#lsp05)

### [ ] M17 Lint, documentation and benchmarks | depends: M10 | covers: FR-51

`medusa lint`, `doc` and `bench`. Settles Q-7. With M10 to M16 this closes gate 3.

Cases: [CLI09](../../docs/specification/cases.md#cli09), [CLI10](../../docs/specification/cases.md#cli10), [CLI11](../../docs/specification/cases.md#cli11)

### [ ] M18 Tasks and channels | depends: M14 | covers: FR-16, FR-36

`async`, `spawn`, cancellation and channels.

Cases: [ASY02](../../docs/specification/cases.md#asy02), [ASY03](../../docs/specification/cases.md#asy03), [ASY07](../../docs/specification/cases.md#asy07), [SAF05](../../docs/specification/cases.md#saf05), [SAF06](../../docs/specification/cases.md#saf06)

### [ ] M19 Device work on a simulated driver | depends: M18 | covers: FR-17, FR-20, FR-42, NFR-3

The extended TLA+ model first, then queue, cancellation and quarantine against a driver that hangs, refuses and resets on demand, and the records of evidence. Its cases are Rust tests of the runtime, since kernels in source come with M20.

Cases: [ASY04](../../docs/specification/cases.md#asy04), [ASY05](../../docs/specification/cases.md#asy05), [ASY06](../../docs/specification/cases.md#asy06), [ASY09](../../docs/specification/cases.md#asy09), [ASY10](../../docs/specification/cases.md#asy10), [PLN03](../../docs/specification/cases.md#pln03), [GPU22](../../docs/specification/cases.md#gpu22), [EVD01](../../docs/specification/cases.md#evd01), [EVD02](../../docs/specification/cases.md#evd02)

### [ ] M20 NVIDIA kernels | depends: M12, M19 | covers: FR-6, FR-17, FR-18, FR-20, FR-38, FR-54, NFR-2, NFR-3

Kernels as PTX, the real driver, faults with place and index, 1,000 random cancellations on the RTX 3060. ABI02 is repeated with a kernel. Its plan adds a case for a rejected record parameter.

Cases: [ASY01](../../docs/specification/cases.md#asy01), [ASY08](../../docs/specification/cases.md#asy08), [PLN04](../../docs/specification/cases.md#pln04), [GPU01](../../docs/specification/cases.md#gpu01), [GPU02](../../docs/specification/cases.md#gpu02), [GPU20](../../docs/specification/cases.md#gpu20), [GPU21](../../docs/specification/cases.md#gpu21), [GPU23](../../docs/specification/cases.md#gpu23), [GPU24](../../docs/specification/cases.md#gpu24), [CLI04](../../docs/specification/cases.md#cli04), [CLI13](../../docs/specification/cases.md#cli13), [CLI14](../../docs/specification/cases.md#cli14)

### [ ] M21 Website | depends: M17, M20 | covers: FR-53, NFR-5

Guide, reference and examples in the style of the style guide. Every example is checked.

Cases: [WEB01](../../docs/specification/cases.md#web01), [WEB02](../../docs/specification/cases.md#web02), [WEB03](../../docs/specification/cases.md#web03)

### [ ] M22 Installable release | depends: M13, M15, M16, M21 | covers: FR-55, NFR-4, NFR-6

The archive with everything it needs, tried on a fresh Fedora 45, the published speed measurements and the test with newcomers. Settles Q-4 and closes gate 4.

Cases: [INS01](../../docs/specification/cases.md#ins01)
### [ ] M23 M2 leftovers | depends: M2 | findings: overlord/docs/reviews/M2.md

## Milestone B AMD and hybrid planning

The compiler chooses between CPU, NVIDIA and AMD, and shows its plan.

## Milestone C Libraries and bridges

Packages, linear algebra, dataframes, random numbers, differentiation, Python, C and programs without an operating system.

## Milestone D Vulkan and FP8

Shaders and compute through Vulkan on Linux, and FP8 numbers.

## Milestone E Direct3D 12

The same shaders and compute on Windows.

## Milestone F Code at compile time and run time

Macros, evaluation of source and a JIT.

## Milestone G Distributed training

Train a model on several machines.

## Milestone H User interfaces on Linux

Windows, widgets, plots and node graphs.

## Milestone I User interfaces on Windows

The same interfaces on Windows.

## Milestone Omega The toolchain on Windows

Build on Windows as on Linux, and everything in the specification is done and checked.

## Backlog

- (M1) `native/lib/evidence.cpp:134–140` — an optimizer-only definition can be listed as an entry despite not being emitted; use LLVM's declaration-for-linker predicate and compare metadata with defined ELF symbols. Independently checked this distinction in the installed LLVM header; the fixed program does not use that linkage.
- (M1) `native/lib/evidence.cpp:186` — the capability record repeats the requested CPU. Before broader IR is emitted, verify effective function requirements against the plan or reject unsupported overrides. Code-inspection finding; no discrepant native artifact was established for the fixed program.
- (M1) `crates/backend/src/validate.rs:146–153,232–234` — parsing a wrongly typed field of a known access discards its ID and place. Assert that both diagnostic formats preserve them while rejecting the malformed record. The artifact is already refused.
- (M1) `crates/backend/src/driver.rs:240–242,271–272` — if a directory occupies the final output, M8003 names only its parent. Confirmed independently in text and JSON; test that it names `thin` too.
- (M1) `crates/backend/src/driver.rs:58–60` — test that a dev-profile abort during emission names `emit`. The existing assertion permits `optimize` in both profiles.
- (M1) `native/lib/evidence.cpp:118–119` — assert the exact signature for a variadic entry with a fixed argument; the fixed fixture uses no variadic entries.
- (M1) `crates/runtime/src/lib.rs:60–81` — assert that a one-byte write succeeds and emits exactly the byte; the existing runtime cases use empty or longer writes.
- (M1) `crates/report/src/lib.rs:54–60` — assert that a CRLF-terminated diagnostic has no trailing line break in text; the existing terminal line-break test uses LF in a cause.
- (M1) `crates/backend/src/driver.rs:279` — a linker producing an execute-only ELF now yields M8003 in `build` and `run`, before replacing the previous output. Confirmed in both profiles against the prior and current CLI using a fixture that removes read permission. The bundled linker and ordinary restrictive umask still work.
- (M1) `crates/cli/tests/overlap.rs:53–58` — make the publisher stop during unwinding. Confirmed with a test-only spawn failure: the test panicked as expected but its publisher kept the scope open until the probe timed out.
- (M1) `crates/cli/src/main.rs:118–119` — Linux reports the descriptor number as the process name for `run`; direct launch reports `thin`. Confirmed in both profiles. `argv[0]` and diagnostics still use the published path.
- (M1) `crates/backend/src/driver.rs:287` — add a regression for a directory occupying the destination: require M8003, preservation of the directory and contents, and no staging left behind after `build` or `run`. This extends the diagnostic case from the first hunt; the mutation that ignored the rename result survived.
- (M1) `crates/cli/src/main.rs:119` — test with a stand-in ELF that checks its `argv[0]` against the published path. Omitting the argument survived mutation testing.
- (M1) `crates/cli/src/main.rs:121–125` — test exec failure on a `noexec` output filesystem and require the published path in text and JSON. Omitting the path survived mutation testing.
- (M1) `crates/cli/src/main.rs:85` — `medusa build main.med`, `run main.med` and `build .` say only `Invalid argument "main.med"`. D-27 promises that without `--thin` both commands say that source cannot be compiled yet. Exit status 2 is right.
- (M1) `crates/cli/src/main.rs:58–60` — no production code calls `with_help`, though the brief promises a next step where something can be done. `--help`, `help`, an unknown command and a missing part of the installation give none.
- (M1) `native/lib/dialect.cpp:46–62` — an unknown `medusa.` attribute on a function argument (`arg_attrs = [{medusa.x = 1 : i32}, {}, {}]`) compiles with `MD_OK` and is lost; the brief makes it `MD_INVALID_IR`. Add the case to `native/tests/refusals_test.cpp`. Rust never writes such an attribute in M1.
- (M1) `crates/backend/src/driver.rs:202–206` — a build ended by SIGINT or SIGTERM can leave `target/<profile>/x86_64-linux/.thin-<pid>-<n>` behind, and no later build removes it. 14 of 60 interrupted builds did; the published program stayed intact.
- (M1) `crates/cli/src/main.rs:16,36,46` — when standard output or standard error cannot be written, `println!` and `eprintln!` panic with exit 101, an undocumented status. Seen with `/dev/full`.
- (M1) `crates/cli/src/main.rs:71–84` — `build --thin --release` and `run --thin --json` blame the valid option instead of the missing index.
- (M1) `crates/cli/src/main.rs:69–85` — a repeated `--thin`, `--release` or `--json` is called invalid, not repeated.
- (M1) `crates/backend/src/driver.rs:128`, `crates/cli/src/main.rs:22` — the child's standard error and its own error are dropped, so M9001 cannot show LLVM's last message or a pipe error. Section 10 of the specification wants what a report needs.
- (M1) `crates/cli/tests/abi01.rs:10` — does not prove that M6001 names both ABI versions: `1` also matches `IR 1`. Compare the whole phrases.
- (M1) `crates/report/codes.toml` — the examples of M6002, M8001, M8002, M8003 and M9001 are worded differently from the real messages. Correct them before M21 shows the list, best with a test.
- (M2) `crates/syntax/src/format.rs:108` — `RESULT = left @ right` formats as `RESULT = left @right`; assert normal binary space on both sides of `@`.
- (M2) `crates/syntax/src/format/wrap.rs:212` — a standalone `#[ first ]#` inside a short list becomes inline; assert it stays on its own line before the next element.
- (M2) `crates/syntax/src/lex.rs:349` — a bare CR in the format specifier of `$"{value:\r>5}"` is accepted despite §1.1.
- (M2) `crates/syntax/src/parse.rs:170` — `record R:\n    $[ a ]$\n` exits 0 with only M1014; detached documentation should not prevent M1006 for an empty block.
- (M2) `crates/syntax/src/parse/declaration.rs:355` — `fn f(*, /, x: int):` is accepted despite §1.5 requiring `/` before `*`.
- (M2) `crates/syntax/src/parse/expression.rs:214` — `alias T = int + str` is accepted though Appendix A does not allow `+` in a type expression.
- (M2) `crates/syntax/src/parse.rs:262` — 127 nested parentheses pass, but exactly 128 signal M1013 at the literal even though the stated limit permits 128.
- (M2) `crates/syntax/src/lib.rs:78` — `X = ! !` reports two M1003 diagnostics on one line despite the first-message-per-line rule in M2.
- (M2) `crates/cli/src/main.rs:84` — `build entry-policy.med` correctly exits 2 and suggests `--thin`, but neither text nor JSON names the rejected filename.
- (M2) `crates/conformance/src/case.rs:99` — unknown `machine` reports the case and value but gives no line or column; the runner has no JSON form for this rejection.
- (M2) `crates/conformance/src/main.rs:170` — a case with `codes = []` gets an unexpected invocation error if the case command already requests `--json`.
- (M2) `crates/conformance/src/observe.rs:99` — an exit-0 command with a schema-1 JSON summary reporting exit 1 passes an `exit = 0, codes = []` case. Compare the summary with the observed child result.
- (M2) `crates/conformance/src/observe.rs:29` — mutation that ignores trailing whitespace survived; add expected `"ready"` vs actual `"ready\n"`. The unmutated runner rejects this exact mismatch.
- (M2) `crates/syntax/src/format/wrap.rs:60` — mutation permitting a break inside `is not` survived; long-input wrapping coverage does not assert that the two words stay together.
- (M2) `crates/cli/src/source_file/replace.rs:30–36` — the identity check and atomic rename are separate; do not claim they guarantee an editor's intervening write is preserved. Defensive code inspection only; no race was exercised.
- (M2) `crates/syntax/src/parse/statement.rs`, path after `on` — `on gpu[0,]:` is accepted though `path_index` in Appendix A has no comma. Require M1012 at the comma. `on gpu[write T]:` and other types are accepted there too.
- (M2) `crates/syntax/src/parse/declaration.rs`, contract — `where effects borrows a.b` is rejected at `a`, though a parameter can be named `effects`.
- (M2) `crates/syntax/src/parse/declaration.rs`, associated type — `type A: extern` in a trait is rejected, though `extern` is a contextual word and can name a type.
- (M2) `crates/syntax/src/parse/statement.rs`, assignment — `(a, b=c) = d` is rejected at `=`, though `target` in Appendix A allows a named target without a path. Decide first whether the grammar should require the path.
- (M2) `crates/syntax/src/parse/declaration.rs:332` — The policy tests assert M1012 and its span for a multiline `target=tpu`, but not the expected policy in the message. “Expected a name” survived; asserting “Expected a target policy, found "tpu"” in text and JSON caught it. The unmutated CLI points to `2:12–2:15`.
- (M2) `crates/syntax/src/parse/statement.rs`, statement — an expression statement that begins with a variable `on` before an operator that is a word, such as `on is b`, is read as an `on` block and rejected. `(on is b)` works.
- (M2) `crates/syntax/src/parse/expression.rs:380–407` — `check --json` accepts `a[write(k=dyn T)]` and `a[write(dyn T, 0)]` without a diagnostic, though neither argument list can be a single unnamed type. A bare generic default, `alias A[T=write(dyn Trait)] = T`, is also accepted; the previous parser refused it at `dyn`.
- (M2) `crates/syntax/src/parse/expression.rs:181` — Removing the first-postfix guard in scratch left all seven existing `write_call` tests green. Require M1012 at `dyn` in `X = a[write(b)(dyn T)]` and `X = a[write.b(dyn T)]`. The unmodified CLI rejects them with JSON spans `1:16–1:19` and `1:15–1:18`, respectively; both were accepted by the mutated parser.
- (M2) `crates/syntax/src/format/wrap.rs:401` — `alias A = G[write(dyn T  # c` with `)]` on the next line gets a comma after `dyn T`, though a parenthesized type takes none in Appendix A. Belongs with M23.
- (M2) `crates/syntax/src/parse/expression.rs:514–518` — a function can be named `to`, but `from a import to`, `use Tensor.to` and `rename Tensor.to as move_to` give M1017.
- (M2) `crates/syntax/src/parse/expression.rs:135` — `x: extern = ...` in a function is rejected at `=` with “Expected an ABI string”, though `extern` can name a type. Another place than `type A: extern`.
- (M2) `crates/syntax/src/parse/expression.rs:94–102` — `X = a[shared]` gives M1012 at `]`, though `type_name` in Appendix A allows `shared` and `weak` without arguments.
- (M2) `crates/syntax/src/parse/expression.rs:169–200` — types accept what `type_atom` does not have: `list[int][3]`, `int?[3]`, `a[]`, `(int).x`, `dyn dyn T`, `dyn fn() -> int`.
- (M2) `crates/syntax/src/parse/expression.rs`, `group` — `a[x for x in y]` is accepted, though `indices` in Appendix A has no comprehension.
- (M2) `crates/syntax/src/parse.rs:83` — a line with 3 spaces after a body with 4 says “Unexpected indentation without a block header”, though it is less indented.
- (M2) `crates/syntax/src/parse/declaration.rs:17` — `@a`, `@b`, empty line, end of file marks `4:1`; M1012 should mark the place after `@b`.
- (M2) `crates/cli/src/main.rs:108` — `medusa` without arguments names `build`, `run` and `--version`, but not `check` or `fmt`.
- (M2) `crates/cli/src/source_file/replace.rs:25,36` — `fmt` rewrites a file with mode 0444 and exits 0, and a second hard link keeps the old text. Decide both and document them.
- (M2) `crates/syntax/src/format.rs` — spaces at the end of a `#` comment stay, and `fmt --check` accepts them. 1.N3 does not say which is right.
- (M2) `crates/syntax/src/format/wrap.rs`, `paint` — the part of a line before a bracket that breaks is measured without this bracket, so a line can have 101 columns although an earlier bracket in it could break. Test a first part of exactly 100 columns.
- (M2) `crates/syntax/src/format.rs`, end of a declaration — a comment at the end of the file or detached documentation directly behind a block gets no empty line before it, though 1.N3 asks for one after each declaration with a block.
- (M2) `crates/syntax/src/format/wrap.rs:223` — `(k=b)` in a pattern is a tuple of one. Broken by a comment it gets a comma, which then counts for the width, so a line of exactly 100 columns around it can break only on the next run. 1.N3 says that an added comma does not count.
- (M2) `crates/syntax/src/format.rs:285–291` — a block comment before code on the same line hides the start of a block, `else` and a declaration: `fn f():`, empty line, `    #[ a ]# x = 1` keeps the empty line, so does `#[ a ]# else:`, and `#[ a ]# fn g():` gets none before it. Stable, but against 1.N3.
- (M2) `crates/syntax/src/format/wrap.rs:319–322` — new with M2.11.3: two or more block comments, each on its own line, before an operator at which a long element breaks are joined on one line. The first `fmt` gives a line of 117 columns, `fmt --check` then gives M1019, and the second `fmt` moves the comments behind the operand before them. Fix it first: look back over the whole run of comments to the first one with `own_line`. In the reviewer's scratch copy this removed every failure.
- (M2) `crates/syntax/src/format/wrap.rs:319–322` — one block comment on its own line before such an operator is joined to the operator's line, here 131 columns wide. Stable, but 1.N3 keeps it on its own line. The same as the item for `wrap.rs:212`, in another place.
- (M2) `crates/syntax/src/format/wrap.rs:300–306` — older than M2.11: the added comma counts for the widest line of an element, not for the line where it stands. With `name + """sss…` of exactly 100 columns, `end"""` on the next line and no last comma, the first `fmt` breaks before `+` and the second joins it again. Add the comma to the last line of the element.
- (M2) `crates/syntax/tests/last_comment.rs`, `crates/syntax/tests/operator_comment.rs` — no case has a block comment on its own line. Limiting the search for `own_line` to `#` comments survived at `wrap.rs:320` and `wrap.rs:414`.
