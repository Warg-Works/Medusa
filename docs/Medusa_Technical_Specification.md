# Medusa Language Technical Specification

**0.7.5 draft** · Edition 2026 · 2026-12-23

Medusa is a statically typed systems language for host applications, native user interfaces, numerical computing and shaders. The compiler checks ownership, shapes and device access before scheduling work.

| Document control | Value |
|---|---|
| Identifier | MEDUSA-SPEC · Language, toolchain and runtime |
| Status | Draft for technical review · [Changes since 0.7.4](#appendix-c-revision-history) |
| Baseline | [Language conformance](#01-scope-and-conformance) · [Reference compiler gates](#122-implementation-sequence) |
| Evidence | [Conformance cases](#b3-required-test-outcomes) describe expected outcomes. [Model results](Medusa_Verification_Review.md#a-runtime-experiment) cover one device protocol. [Evidence levels](#1221-development-environments-and-evidence) separate simulated results from hardware results. |

| Part | Reader task |
|---|---|
| [I. Architecture and design](#part-i-architecture-and-design) | Locate system boundaries, responsibilities, decisions and risks |
| [II. Requirements and traceability](#part-ii-requirements-and-traceability) | Trace an obligation to its detailed rule and acceptance cases |
| [III. Language and platform contracts](#part-iii-language-and-platform-contracts) | Look up syntax, safety, execution, libraries, UI and tools |
| [IV. Implementation and conformance](#part-iv-implementation-and-conformance) | Inspect the compiler interface, release gates, grammar, tests and revision history |

**Verification path** · [Automatic checks](#212-automatic-verification) → [Property checks](#1121-checking-a-property) → [Inspection](#1122-inspecting-safety-conditions) → [Evidence](#1213-verification-evidence) → [Acceptance cases](#verification-cases)

## Part I. Architecture and design

[Goals](#ar1-introduction-and-goals) · [Constraints](#ar2-constraints) · [Context](#ar3-context-and-scope) · [Strategy](#ar4-solution-strategy) · [Building blocks](#ar5-building-block-view) · [Runtime](#ar6-runtime-view) · [Deployment](#ar7-deployment-view) · [Shared rules](#ar8-crosscutting-concepts) · [Decisions](#ar9-architecture-decisions) · [Quality](#ar10-quality-requirements) · [Risks](#ar11-risks-and-technical-debt) · [Glossary](#ar12-glossary)

### AR1. Introduction and goals

A Medusa program should express what it computes, which values it may change and which devices it requires. A programmer can leave placement open and still rely on the same access rules. The compiler must explain a rejected operation at its source. The runtime must protect borrowed storage even when device work outlives its caller.

| Stakeholder | Concern | Design view | Acceptance example |
|---|---|---|---|
| Application and library authors | Can the compiler establish safety from ordinary code? | [Evidence](#ar5-building-block-view) | [R09](#r09), [R10](#r10) |
| Compiler and backend maintainers | Does lowering preserve the selected plan? | [Components](#ar5-building-block-view), [ABI](#1211-compiler-interface-and-verification) | [R35](#r35) |
| Numerical and graphics developers | Which devices, arithmetic modes and layouts are legal? | [Strategy](#ar4-solution-strategy), [deployment](#ar7-deployment-view) | [R06](#r06), [R18](#r18), [R21](#r21) |
| Runtime and UI maintainers | Who owns outstanding work during cancellation and window closure? | [Runtime](#ar6-runtime-view) | [R17](#r17), [R33](#r33) |
| Integrators and release engineers | Which interfaces, dependencies and failure modes cross the boundary? | [Context](#ar3-context-and-scope), [quality](#ar10-quality-requirements) | [R24](#r24), [R34](#r34) |

#### Design viewpoints and notation

The C4 diagrams use Mermaid. Follow arrows in the direction of the labeled interaction. The sequence diagram orders events, the class diagram describes logical records and the tables give interface and acceptance conditions. Medusa blocks illustrate source programs. Appendix A uses EBNF for the grammar.

| Viewpoint | What to read in the view | Consistency check |
|---|---|---|
| Context and interfaces | AR3 uses people, systems and a table of exchanged values. | Each external exchange has a named boundary and failure rule. |
| Composition and dependencies | AR5 identifies processes and stores, then decomposes the compiler into components. Arrows name calls or data transfers. | Every compiler handoff has a producer, consumer and validation point. |
| Logical structure and data | AR5 links typed operations to source, obligations and guards. Part III defines values, layouts and lifetimes. | A proof must refer to the same operation and assumptions as the optimized code. |
| Interaction, state and resources | AR6 uses ordered messages and the state transitions in §5.3. | Publication, release and quarantine must agree with the device protocol. |
| Deployment and execution | AR7 locates software instances on hosts and adapters. | Each dispatched operation needs compatible code and a legal target. |
| Algorithms and rationale | AR8–AR10 connect rules, choices and acceptance measures. | Trace each choice to a constraint and an observable outcome. |

The architecture follows the [arc42 section structure](https://arc42.org/overview/) and uses [C4 views](https://c4model.com/diagrams). [IEEE Std 1016-2009](https://standards.ieee.org/ieee/1016/4502/) informs the design viewpoints and rationale. [ISO/IEC/IEEE 29148:2018](https://www.iso.org/standard/72089.html) informs requirement identification and traceability. This is a tailored format. Formal standards conformance has not been assessed.

### AR2. Constraints

| Constraint | Design consequence | Controlling rule |
|---|---|---|
| Core can run without host services. | Keep scheduling, allocation, device drivers and UI services out of code that does not require them. | [Profiles](#04-runtime-profiles) |
| Deployment targets differ in precision, address spaces and synchronization. | Filter plans by capabilities before comparing latency. | [Targets](#02-target-platforms), [placement](#61-selection-policy) |
| Public contracts must survive changes to function bodies. | Resolve access at the interface. A body cannot silently acquire write permission. | [Access](#32-function-parameter-access-contracts) |
| The reference compiler crosses a Rust/C++ boundary. | Exchange versioned data, keep ownership explicit and reject mismatches before transfer. | [Compiler interface](#1211-compiler-interface-and-verification) |
| Development starts on Linux with one NVIDIA GPU. | Order the gates so that Linux, simulators and software devices carry most of the work. Record what still needs other hardware. | [Environments](#1221-development-environments-and-evidence) |

### AR3. Context and scope

**C4 level 1 · Medusa development and execution environment.** Rounded nodes are people. The double border marks Medusa. Rectangles are external systems. Each arrow names an interaction.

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

Medusa owns language checking, artifact validation and runtime coordination. Application policy, driver behavior, foreign code and the contents of external repositories lie outside that boundary.

| Interface | Exchange | Failure boundary |
|---|---|---|
| Command line | Source, manifests and lockfiles in. Artifacts, diagnostics and versioned JSON out. | [§11.2](#112-command-contract) separates source and property failures from invocation and internal faults. |
| Package source | Resolved identity, content and hash | [§11.3](#113-resolution-and-reproducibility) rejects mismatched content before extraction. |
| Native or Python host | ABI values, handles, callbacks and array descriptors | [§9](#9-interoperability) defines ownership transfer. A trap aborts the host process. |
| Device driver | Images, dispatch parameters, transfers, events and completion reports | [§7.2](#72-compute-entry-points) distinguishes submission failure from completion failure. |
| Distributed peer | Generation, sequence, operation metadata and payload | [§10.6](#106-distributed-training) fails a mismatched group before payload transfer. |

### AR4. Solution strategy

Check the source against declared contracts. Build a dependency graph that includes failure order and storage lifetimes. Compare costs only among legal schedules. Validate each backend artifact against its submitted plan. At runtime select a compatible plan before observable work begins.

For example, the [energy reduction](#64-worked-placement-example) may move between CPU and GPU as its input grows. The [explicit scale kernel](#72-compute-entry-points) requires a GPU even when a CPU would be cheaper. Both retain bounds, precision and loan obligations. A proof request can examine a helper independently without changing either execution plan.

### AR5. Building block view

#### Processes and stores

**C4 level 2 · Build and execution.** Rectangles are running programs. Cylinders are file stores. The enclosing box identifies the reference toolchain and the application it produces. Arrows name the operation performed by the source.

```mermaid
flowchart TB
    source[("Project files · .med, manifest, lockfile")]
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

The build and application can run on different machines. Deploy the packaged artifacts to the target host. No persistent connection to the compiler is required. An exported library runs inside its host process. A freestanding build uses the Core profile. Optional untrusted source evaluation requires its own isolated process under [§8.5](#85-runtime-source-evaluation).

#### Compiler components

**C4 level 3 · Inside the build process.** Each box is an in-process component. Arrows label the data exchanged. The proof branch returns a verdict without generating a program.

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

The planner owns the expected contract. The validator compares returned guard dependencies, capabilities and bindings against that independent input. A backend that drops the final workgroup bounds check fails [ABI02](#abi02). The native library also participates in CPU-only builds.

#### Evidence for one operation

**C4 level 4 · Logical records in the safety checker.** This design sketch names the data required by [§12.1.3](#1213-verification-evidence). An arrow is a reference. Multiplicities count records. The sketch leaves field encoding and native layout to the implementation.

```mermaid
classDiagram
    class TypedOperation {
        operationId
        sourceSpan
        specialization
    }
    class Obligation {
        condition
        disposition
    }
    class Fact {
        origin
        validityScope
    }
    class RuntimeGuard {
        checkedPredicate
        failureEdge
    }
    TypedOperation "1" --> "0..*" Obligation : requires
    Obligation --> "0..*" Fact : depends on
    Obligation --> "0..*" RuntimeGuard : protected by
```

In [§7.2](#72-compute-entry-points), the source branch supplies the fact `i < N` for one indexed write. Removing a redundant bounds validation inside that branch still leaves the branch itself in force. A separate obligation covers physical disjointness. The [inspection report](#1122-inspecting-safety-conditions) identifies the relevant body or specialization.

### AR6. Runtime view

**Device dispatch and cancellation · One call to `scale_device`.** The sequence runs from top to bottom. Solid arrows are requests or actions. Dotted arrows return information. The alternatives show mutually exclusive outcomes for a submitted operation.

```mermaid
sequenceDiagram
    participant T as Calling task
    participant R as Host runtime
    participant D as Driver and GPU
    T->>R: Launch scale_kernel on 257 elements
    R->>R: Retain exclusive access to x
    R->>D: Submit two groups of 256
    D->>D: Guard writes with i below 257
    opt Task observes cancellation while work is outstanding
        T->>R: Stop dependent submissions
        R->>D: Request a supported abort or await completion
    end
    alt Driver does not confirm a stop in time
        R->>R: Disable the context and quarantine storage
        R-->>T: Complete the event with DeviceLost
    else Access has stopped
        D-->>R: Confirm stop and report outcome
        R->>R: Apply required visibility operations
        alt Failure or effective cancellation at commit
            R->>R: Discard and invalidate affected writes
        else Success with no effective cancellation at commit
            R->>R: Publish visible output
        end
        R->>R: Release the retained loan once
        R-->>T: Complete the event or finish draining
    end
```

| Boundary | Observable outcome | Acceptance |
|---|---|---|
| Before submission | Validate grid, image and capabilities. A failed `launch` returns an error without a live event. | [§7.2](#72-compute-entry-points), [R20](#r20) |
| During execution | The final group has one valid lane. Exactly 257 elements are written on success. | [GPU02](#gpu02), [GPU10](#gpu10) |
| Start races with removal | Until queue removal is confirmed, treat the operation as submitted. | [ASY04](#asy04) |
| Finalization | A pending request alone leaves a successful publication intact. Observed cancellation before commit suppresses it. | [ASY05](#asy05) |
| Device failure | Drain and invalidate affected output. Never replay partial work. If a stop cannot be established, quarantine the storage and complete the event with `DeviceLost`. | [PLN03](#pln03), [ASY06](#asy06), [ASY09](#asy09) |

The [state rules](#53-cancellation-transfers-and-buffers) govern these paths. The [TLA+ model](verification/DeviceLoan.tla) isolates the queue race and the lost-device path for one loan. In the model a cancelled task always completes, even if the driver hangs. The model does not establish hardware behavior or correctness of multiple concurrent submissions.

### AR7. Deployment view

**C4 deployment · Hosted AOT build with optional acceleration.** Groups represent machines or adapters. Boxes represent deployed software or files. Arrows label deployment or runtime interactions.

```mermaid
flowchart TB
    subgraph build["Build host"]
        tools["medusa · Rust and C++ with pinned LLVM, MLIR and DXC"]
    end
    subgraph target["Target host · x86-64 Linux or Windows"]
        bundle["Packaged host code and compatible device images"]
        process["Application instance and reachable Host services"]
        drv["Installed device driver"]
        bundle -->|Starts| process
        process -->|Optional dispatch and transfers| drv
    end
    subgraph adapter["Optional NVIDIA or AMD adapter"]
        gpu["Device kernel or shader instance"]
    end
    tools -->|Produces| bundle
    drv -->|Loads image and schedules work| gpu
    gpu -->|Signals completion| drv
```

| Deployment | Required services | Variations |
|---|---|---|
| Freestanding Core | Entry and nonreturning abort handler | The application supplies any allocator it uses. |
| CPU Host | Compatible x86-64 host and linked services | JIT, runtime evaluation and distribution default to off. A UI links its window services on demand. |
| Accelerated Host | Host runtime plus a compatible driver and image | Native NVIDIA or AMD compute, Vulkan compute or graphics, or Direct3D 12 on Windows. A hard GPU pin prevents CPU substitution. |
| Distributed training | Host instances with declared transport and group membership | Each rank selects devices locally. The group orders collectives and recovers from a committed checkpoint. |

See [target platforms](#02-target-platforms), [routing](#6-hardware-routing), [distributed training](#106-distributed-training) and [project settings](#111-project-format).

### AR8. Crosscutting concepts

| Concept | Established at | Preserved through | Where to inspect |
|---|---|---|---|
| Access and lifetime | [Function contracts](#32-function-parameter-access-contracts) | Reborrows, task captures, dispatch, cleanup | `inspect --types`, `--memory-plan` |
| Shape and layout | [Tensor typing](#24-tensor-shape-typing) | Views, fusion, materialization, dispatch | `inspect --execution-plan`, `--memory-plan` |
| Numerical policy | [Arithmetic modes](#127-floating-point-arithmetic) | Calls, reductions, device lowering and collectives | Interface metadata and [numerical fixtures](#numerical-cases) |
| Failure order | [Failure categories](#41-failure-categories) | Propagation, scheduling, fallback and foreign calls | Source diagnostics and completion events |
| Proof scope | [Safety conditions](#212-automatic-verification) | Specialization, backend validation and cache reuse | `inspect --compiler` and [property verdicts](#1121-checking-a-property) |

### AR9. Architecture decisions

These records explain choices in this draft. The linked clauses define their behavior.

| ID | Decision and rationale | Consequence |
|---|---|---|
| D01 | [Infer routine facts](#212-automatic-verification) and keep user properties optional. Existing type and control-flow information often suffices. | Ordinary applications need no proof scripts. A requested property uses an assertion in a helper. |
| D02 | [Keep plan authority in Rust](#1211-compiler-interface-and-verification) while C++ supplies target lowering. The planner needs one contract across backends. | Version the boundary and validate returned metadata even for CPU-only builds. |
| D03 | [Select among legal plans](#62-plan-construction) before observable work begins. Candidate costs can change with residency. | Maintain guards and a baseline. A late failure cannot justify replay. |
| D04 | [Separate cancellation from finalization](#53-cancellation-transfers-and-buffers). A driver can start before the host sees acknowledgment. | Retain loans until safe release. Quarantine can retain resources indefinitely. |
| D05 | [Bind UI actions by identity](#ui4-events-and-ownership). A component can disappear before an event arrives. | Revalidate delivery and acquire mutable access at dispatch. |
| D06 | [Keep queued device work in the runtime](#53-cancellation-transfers-and-buffers) until submission. A driver may offer no way to remove or stop it. | Bound the submissions in flight. Cancellation after submission waits for completion, a confirmed abort or the stop timeout (D09). |
| D07 | [Compile shaders with DXC](#121-hybrid-reference-compiler). It runs on Linux and produces both SPIR-V and DXIL. | Emit HLSL for graphics and for Vulkan and Direct3D 12 compute. Pin the DXC version and validate its output. |
| D08 | [Develop on Linux first](#1221-development-environments-and-evidence). Simulators, software devices and a virtual machine can check most behavior. | A gate can close provisionally. Release still requires hardware evidence. |
| D09 | [Report a lost device](#53-cancellation-transfers-and-buffers) instead of waiting for it. A stuck driver would otherwise block the task, its group and window closure forever. | Complete the event with `DeviceLost` after a timeout. Never free or reuse the storage, so each loss leaks memory. |
| D10 | [Offer Vulkan compute](#111-project-format). Linux otherwise has only the native NVIDIA and AMD backends. | Let `standard` code flush subnormals there, because some drivers do not report that they preserve them. Results can differ for extremely small numbers. |
| D11 | [Release gates 1 to 4 first](#122-implementation-sequence). This edition is too large for one release. | The first release covers CPU programs and NVIDIA compute. Later gates follow in later releases. |

D09 to D11 settle the questions that the 0.7.0 draft listed as O01 to O03.

### AR10. Quality requirements

| Quality goal | Stimulus and environment | Required response and measure | Check |
|---|---|---|---|
| Usability | Compile both reference programs in development and release profiles. | Zero additional proof annotations and unchanged expected output. | [B.1](#b1-gradebook), [B.2](#b2-linear-regression-with-a-held-out-set) |
| Diagnostic precision | A developer replaces the complement with the input value and runs `check --prove check_remaining`. | Produce a replayable failing input, the failed assertion and exit 1. | [VER03](#ver03) |
| Memory safety | The driver starts before cancellation reaches the queue. | Zero early releases. Release once at finalization or retain during quarantine. | [ASY04](#asy04), [ASY06](#asy06), [ASY08](#asy08) |
| Portability | Dispatch the guarded 257-element example on each supported compute path. | Exactly 257 valid writes and zero out-of-bounds accesses. | [GPU02](#gpu02), [GPU10](#gpu10), [GPU18](#gpu18) |
| Recovery | A rank fails before checkpoint commit. | Resume at the prior committed step in a new generation. | [DST03](#dst03) |
| UI consistency | An action is delivered after its target is replaced. | Zero invocations on the replacement, even when the key is reused. | [UI03](#ui03) |
| Evidence | A case passes only on a simulator or software device. | Report that level and keep the case deferred until hardware confirms it. | [EVD01](#evd01) |

Performance reports separate build, startup, specialization and steady-state costs under [§12.3](#123-verification-and-performance). The synthetic placement example sets no production latency target.

### AR11. Risks and technical debt

| Risk | Owner by role | Control and remaining evidence |
|---|---|---|
| An optimized variant reuses invalid evidence. | Compiler maintainer | Bind evidence to IR and assumptions. Exercise changed callees and stride guards in [VER03](#ver03) and [JIT02](#jit02). |
| A finite queue model misses a driver behavior. | Runtime maintainer | Replay failed traces with a simulated driver, then exercise noncoherent memory and cancellation on hardware. |
| Proof search makes the edit cycle unpredictable. | Tooling maintainer | Keep deeper checks opt-in. Measure cold and incremental times before choosing a release budget. |
| A foreign owner violates a lifetime assumption. | Bridge maintainer | Validate descriptors and transfer state at import. Document the obligations that remain with the foreign caller. |
| The edition covers more than a first release can deliver. | Project lead | Limit the first release to gates 1 to 4 (D11). Keep later gates from blocking earlier ones. |
| Linux-first work hides faults that appear only on Windows or AMD hardware. | Backend maintainer | Keep the [deferred checks](#1221-development-environments-and-evidence) current and confirm them on hardware before release. |
| Shader output depends on one external compiler. | Backend maintainer | Pin DXC, validate its output and compare results on two Vulkan implementations. |

### AR12. Glossary

| Term | Meaning in this specification |
|---|---|
| ABI | Application binary interface between separately compiled code. |
| AOT / JIT | Ahead-of-time compilation and optional just-in-time specialization. |
| C4 component | A responsibility inside a running program. A Medusa `component` is a language construct defined by [the object model](#object-model). |
| Commit | The decision that makes an operation's output available or discards it. A device commit is separate from a checkpoint or channel commit. |
| Evidence level | Whether a result came from a simulator, a software device or physical hardware ([§12.2.1](#1221-development-environments-and-evidence)). |
| Guard | A condition checked at runtime before a dependent action. |
| IR | Intermediate representation of the checked program. MLIR and LLVM support further lowering. |
| Loan | Permission to access storage for a bounded lifetime. |
| Obligation | A condition attached to one operation. A property can involve many obligations. |
| Quarantine | Permanent isolation of storage that a device may still access. |
| Quiescence | Confirmation that an operation can no longer access its storage. |
| Software device | A real graphics API implemented on the CPU, such as llvmpipe for Vulkan or WARP for Direct3D 12. |
| TLC | The model checker used to explore the finite TLA+ device protocol. |
| Visibility | The memory ordering and cache state needed for a consumer to observe completed writes. |

## Part II. Requirements and traceability

Each **R** identifier names one high-level requirement. The linked clauses supply its preconditions, exceptions and failure behavior. R01–R34 and R36–R41 apply within the declared profiles and targets. R35 and R42 apply to the reference compiler. Sections 0.1 and OOP.N1 only define terms and have no requirement. A clause remains binding even when it has no dedicated example. The assignment of an implementation language in Part IV applies to the reference compiler only.

Read a row from left to right to find the controlling rule and its acceptance cases. In [Appendix B.3](#b3-required-test-outcomes), follow the requirement link back to this register. Ranges include both endpoints. Each case has one primary requirement and can exercise additional clauses.

**Verification method.** Compare the specified result against execution, a compile-time diagnostic or an inspection report as directed by each case. Use fault injection for error paths and the model checks in [§12.3.1](#1231-checking-compiler-rules-and-runtime-protocols) for the device protocol. Case IDs identify acceptance criteria. They carry no test-run status.

**Change control.** Keep IDs stable across revisions. When changing a requirement, review its clauses, affected interfaces under [§11.4](#114-compatibility-and-distribution) and acceptance cases together. Record the change in [Appendix C](#appendix-c-revision-history).

[Source and values](#source-and-values) · [Verification and access](#verification-and-access) · [Objects and task lifetimes](#objects-and-task-lifetimes) · [Execution and devices](#execution-and-devices) · [Extensions and interoperability](#extensions-and-interoperability) · [Numerical and distributed computing](#numerical-and-distributed-computing) · [Applications and delivery](#applications-and-delivery) · [Reference compiler interface](#reference-compiler-interface) · [Boundaries and tools](#boundaries-and-tools)

### Source and values

| ID | Requirement | Clauses | Acceptance cases |
|---|---|---|---|
| <a id="r01"></a>R01 | The front end shall parse source according to the grammar and contextual rules. | [1.1](#11-block-structure), [1.2.2](#122-type-annotations)–[1.2.2a](#122a-annotation-syntax), [1.3](#13-function-declarations), [1.5](#15-arguments-and-defaults), [1.8](#18-pattern-matching)–[1.9](#19-operators), [1.12](#112-comments-and-documentation), [1.15](#115-indexing-and-slicing), [A](#appendix-a-core-grammar) | [SYN01](#syn01)–[SYN02](#syn02), [SYN05](#syn05)–[SYN07](#syn07), [SYN10](#syn10)–[SYN11](#syn11) |
| <a id="r02"></a>R02 | The compiler shall generate only the values admitted by the integer range, including at type limits. | [1.7.1](#171-ranges) | [SYN03](#syn03)–[SYN04](#syn04), [SYN08](#syn08)–[SYN09](#syn09) |
| <a id="r03"></a>R03 | The compiler shall preserve binding and type constraints through assignment, control flow and explicit conversion. | [1.2](#12-variables-and-constants), [1.2.1](#121-type-transitions), [1.4](#14-returns), [1.6](#16-scope-and-shadowing)–[1.7](#17-control-flow), [1.13](#113-destructuring), [1.17](#117-optional-values), [2.1](#21-aliases-and-distinct-types)–[2.3](#23-enumerations-and-unions), [2.8](#28-casting-and-reflection), [2.10](#210-inference) | [TYP01](#typ01)–[TYP06](#typ06) |
| <a id="r04"></a>R04 | The compiler shall apply each operator's specified numeric type and failure policy. | [1.2.3](#123-numeric-types-and-literals)–[1.2.6](#126-implicit-numeric-promotion), [1.9](#19-operators)–[1.10](#110-division-and-modulo) | [NUM01](#num01)–[NUM07](#num07), [NUM13](#num13)–[NUM15](#num15), [NUM19](#num19)–[NUM21](#num21) |
| <a id="r05"></a>R05 | The numeric library shall interpret FP8 values according to their declared format and scale. | [1.2.8](#128-fp8-formats-and-arithmetic), [10.1](#101-reductions-and-statistics), [10.3.1](#1031-scaled-fp8-conversion) | [NUM08](#num08)–[NUM12](#num12) |
| <a id="r06"></a>R06 | The compiler shall preserve the effective floating-point mode across calls and reductions. | [1.2.7](#127-floating-point-arithmetic), [3.2.1](#321-explicit-contracts), [7.7](#77-graphics-backends), [10.1](#101-reductions-and-statistics) | [NUM16](#num16)–[NUM18](#num18), [GPU19](#gpu19) |
| <a id="r07"></a>R07 | The front end shall lower each declarative block to the builder operations for its selected path. | [1.21](#121-declarative-blocks), [3.12](#312-destruction-and-outstanding-work) | [BLD01](#bld01)–[BLD07](#bld07) |

### Verification and access

| ID | Requirement | Clauses | Acceptance cases |
|---|---|---|---|
| <a id="r08"></a>R08 | The compiler shall enforce tensor shape and storage constraints before dependent access. | [2.4](#24-tensor-shape-typing)–[2.7](#27-device-aware-types), [3.5](#35-disjoint-access) | [TNS01](#tns01)–[TNS05](#tns05) |
| <a id="r09"></a>R09 | The compiler shall justify each safety decision with facts valid on every path to the operation. | [2.12](#212-automatic-verification), [11.2.2](#1122-inspecting-safety-conditions), [12.1.3](#1213-verification-evidence) | [VER01](#ver01), [VER08](#ver08)–[VER09](#ver09) |
| <a id="r10"></a>R10 | The tool shall report a selected property as proven only when it meets the full-domain and reachability rules. | [4.1](#41-failure-categories), [11.2.1](#1121-checking-a-property), [11.3](#113-resolution-and-reproducibility), [12.1.3](#1213-verification-evidence) | [VER02](#ver02)–[VER07](#ver07), [VER10](#ver10)–[VER11](#ver11) |
| <a id="r11"></a>R11 | The compiler shall allow storage access only while ownership and all live loans permit it. | [1.20](#120-closures), [3.1](#31-assignment), [3.3](#33-borrowing)–[3.6](#36-partial-moves), [3.8](#38-rebinding-captures-and-invariants), [3.10](#310-storage-allocation-and-pinning) | [OWN01](#own01)–[OWN04](#own04), [OWN06](#own06), [OWN08](#own08), [OWN11](#own11), [OWN15](#own15) |
| <a id="r12"></a>R12 | The compiler shall enforce the effective access contract of each parameter and receiver. | [3.2](#32-function-parameter-access-contracts), [3.2.1](#321-explicit-contracts), [OOP.3](#oop3-construction), [OOP.6](#oop6-instance-methods), [OOP.10](#oop10-traits-and-capability-interfaces)–[OOP.11](#oop11-access-for-required-trait-methods) | [OWN09](#own09)–[OWN10](#own10), [OWN12](#own12)–[OWN14](#own14), [OBJ02](#obj02) |
| <a id="r13"></a>R13 | The implementation shall perform each required cleanup exactly once in the prescribed order. | [2.11](#211-initialization), [3.7](#37-shared-ownership), [3.12](#312-destruction-and-outstanding-work), [OOP.4](#oop4-cleanup), [4.2](#42-propagation-and-matching)–[4.3](#43-failure-boundaries) | [OWN05](#own05), [OWN07](#own07), [ERR01](#err01) |

### Objects and task lifetimes

| ID | Requirement | Clauses | Acceptance cases |
|---|---|---|---|
| <a id="r14"></a>R14 | The front end shall resolve members according to the declared inheritance, override and delegation rules. | [OOP.1](#oop1-foundational-model)–[OOP.2](#oop2-record-backed-component-state), [OOP.5](#oop5-encapsulation)–[OOP.5.1](#oop51-visibility-syntax), [OOP.7](#oop7-type-associated-methods)–[OOP.9](#oop9-field-conflicts-and-projection), [OOP.12](#oop12-overrides-and-independent-trait-implementations)–[OOP.13](#oop13-composition-and-delegation) | [OBJ01](#obj01), [OBJ03](#obj03)–[OBJ08](#obj08) |
| <a id="r15"></a>R15 | The front end shall select a trait implementation or specialization only when its bounds and precedence determine a unique choice. | [1.19](#119-overloads), [2.9](#29-generics-and-polymorphism), [OOP.14](#oop14-dispatch-and-type-values)–[OOP.16](#oop16-user-defined-specialization-precedence) | [OBJ09](#obj09)–[OBJ16](#obj16) |
| <a id="r16"></a>R16 | The task system shall enforce transfer and failure rules within the owning task group. | [5.1](#51-tasks-and-scopes)–[5.2](#52-threads-and-parallelism) | [ASY02](#asy02)–[ASY03](#asy03), [ASY07](#asy07) |
| <a id="r17"></a>R17 | The runtime shall retain device loans until safe finalization, quarantining storage while a stop cannot be confirmed. | [5.3](#53-cancellation-transfers-and-buffers), [6.5](#65-fallback-and-failure), [7.3](#73-memory-synchronization-and-hazards) | [ASY01](#asy01), [ASY04](#asy04)–[ASY06](#asy06), [ASY08](#asy08)–[ASY10](#asy10), [PLN03](#pln03) |

### Execution and devices

| ID | Requirement | Clauses | Acceptance cases |
|---|---|---|---|
| <a id="r18"></a>R18 | The planner shall select the preferred legal plan under the active placement and capability constraints. | [0.2](#02-target-platforms)–[0.3](#03-compilation-and-execution), [6.1](#61-selection-policy)–[6.5](#65-fallback-and-failure), [11.1](#111-project-format) | [PLN01](#pln01)–[PLN02](#pln02), [PLN04](#pln04)–[PLN06](#pln06), [GPU11](#gpu11) |
| <a id="r19"></a>R19 | The JIT shall preserve the checked baseline contract across specialization and fallback. | [0.3](#03-compilation-and-execution), [6.6](#66-just-in-time-specialization) | [JIT01](#jit01)–[JIT03](#jit03) |
| <a id="r20"></a>R20 | The compute backend shall preserve the bounds and synchronization requirements of each dispatch. | [0.2](#02-target-platforms), [5.4](#54-shared-memory-and-channels), [7.1](#71-shared-device-subset)–[7.4](#74-device-diagnostics) | [GPU01](#gpu01)–[GPU02](#gpu02), [GPU10](#gpu10), [GPU16](#gpu16)–[GPU18](#gpu18) |
| <a id="r21"></a>R21 | The graphics backend shall accept only pipelines satisfying the target's stage, linkage and precision requirements. | [0.2](#02-target-platforms), [1.2.7](#127-floating-point-arithmetic), [7.5](#75-graphics)–[7.7](#77-graphics-backends), [11.1](#111-project-format) | [GPU03](#gpu03)–[GPU09](#gpu09), [GPU12](#gpu12)–[GPU15](#gpu15) |

### Extensions and interoperability

| ID | Requirement | Clauses | Acceptance cases |
|---|---|---|---|
| <a id="r22"></a>R22 | The compiler shall accept compile-time results only within authorized limits and after checking expanded code. | [8.2](#82-compile-time-operations-and-reflection), [8.4](#84-procedural-macros), [11.3](#113-resolution-and-reproducibility) | [MOD01](#mod01), [MAC01](#mac01)–[MAC02](#mac02) |
| <a id="r23"></a>R23 | The evaluator shall publish session definitions only after the entire fragment passes checking. | [8.5](#85-runtime-source-evaluation) | [EVL01](#evl01)–[EVL03](#evl03) |
| <a id="r24"></a>R24 | The Python bridge shall preserve the declared ownership and failure contracts of each exchange. | [4.1](#41-failure-categories), [9.2](#92-python-and-array-exchange) | [FFI01](#ffi01)–[FFI02](#ffi02) |

### Numerical and distributed computing

| ID | Requirement | Clauses | Acceptance cases |
|---|---|---|---|
| <a id="r25"></a>R25 | The statistics library shall reduce the selected axes using the specified count and failure rules. | [10.1](#101-reductions-and-statistics) | [LIB01](#lib01)–[LIB03](#lib03), [LIB05](#lib05) |
| <a id="r26"></a>R26 | The optimizer shall preserve each logical random draw when fusing or splitting operations. | [6.2](#62-plan-construction), [10.3](#103-arrays-tables-and-random-streams) | [LIB04](#lib04) |
| <a id="r27"></a>R27 | The differentiation library shall sum gradient contributions along broadcast axes. | [10.4](#104-automatic-differentiation) | [AD01](#ad01) |
| <a id="r28"></a>R28 | The distributed library shall deliver each rank's defined result for the matching group, generation and sequence. | [10.1](#101-reductions-and-statistics), [10.6](#106-distributed-training) | [DST02](#dst02), [DST05](#dst05)–[DST08](#dst08) |
| <a id="r29"></a>R29 | The training library shall use only globally valid steps for synchronized updates and committed checkpoints for recovery. | [10.5](#105-training-and-evaluation)–[10.6](#106-distributed-training) | [DST01](#dst01), [DST03](#dst03)–[DST04](#dst04) |

### Applications and delivery

| ID | Requirement | Clauses | Acceptance cases |
|---|---|---|---|
| <a id="r30"></a>R30 | The UI runtime shall bind state and action delivery to the identity of the mounted component. | [UI.2](#ui2-declarative-hierarchy)–[UI.4](#ui4-events-and-ownership), [UI.7](#ui7-standard-widgets), [UI.14](#ui14-accessibility-and-internationalization) | [UI01](#ui01)–[UI04](#ui04), [UI12](#ui12), [UI15](#ui15)–[UI17](#ui17) |
| <a id="r31"></a>R31 | The renderer shall present frames according to the selected rendering, animation and visualization contracts. | [UI.5](#ui5-layout-and-positioning)–[UI.6](#ui6-styles-and-themes), [UI.8](#ui8-windows-and-displays)–[UI.11](#ui11-scientific-visualization), [UI.15](#ui15-custom-widgets-and-shaders) | [UI05](#ui05)–[UI08](#ui08), [UI13](#ui13), [UI20](#ui20)–[UI21](#ui21) |
| <a id="r32"></a>R32 | The graph editor shall invalidate changed computations and their dependents while preserving valid results on layout-only moves and rejected edits. | [UI.12](#ui12-visual-node-graphs) | [UI09](#ui09)–[UI10](#ui10) |
| <a id="r33"></a>R33 | The UI runtime shall retain resources until dependent work finishes, including during window closure. | [5.3](#53-cancellation-transfers-and-buffers), [7.3](#73-memory-synchronization-and-hazards), [UI.8](#ui8-windows-and-displays), [UI.13](#ui13-asynchronous-work-and-priorities), [UI.16](#ui16-resource-lifetime-and-performance) | [UI11](#ui11), [UI14](#ui14), [UI18](#ui18)–[UI19](#ui19) |
| <a id="r34"></a>R34 | The package manager shall reject dependency content with a mismatched lockfile hash before extraction. | [11.3](#113-resolution-and-reproducibility) | [PKG01](#pkg01) |

### Reference compiler interface

| ID | Requirement | Clauses | Acceptance cases |
|---|---|---|---|
| <a id="r35"></a>R35 | The reference compiler shall validate target artifacts against the negotiated Rust/C++ interface and submitted plan before publication. | [12.1](#121-hybrid-reference-compiler)–[12.1.3](#1213-verification-evidence) | [ABI01](#abi01)–[ABI03](#abi03) |

### Boundaries and tools

| ID | Requirement | Clauses | Acceptance cases |
|---|---|---|---|
| <a id="r36"></a>R36 | Safe code shall be free of data races, and unchecked operations shall appear only in `unsafe` regions. | [3.9](#39-interior-mutation-and-synchronization), [3.11](#311-representation-pointers-and-unsafe-operations), [5.4](#54-shared-memory-and-channels) | [SAF01](#saf01)–[SAF03](#saf03) |
| <a id="r37"></a>R37 | The implementation shall validate foreign calls in both directions and imported model files against their declared types, sizes and contracts. | [9.1](#91-native-boundary)–[9.1.1](#911-exported-functions), [9.3](#93-model-exchange) | [FFI03](#ffi03)–[FFI06](#ffi06) |
| <a id="r38"></a>R38 | The command line shall report each program, test and tool outcome with the specified exit status. | [8.1](#81-packages-imports-and-visibility), [11.2](#112-command-contract), [11.2.3](#1123-declaring-tests-and-benchmarks) | [CLI01](#cli01)–[CLI06](#cli06) |
| <a id="r39"></a>R39 | The compiler shall resolve modules and compare public interfaces with the same result on every host platform. | [1.N2](#1n2-prelude), [8.1](#81-packages-imports-and-visibility), [8.3](#83-attributes-and-documentation), [11.4](#114-compatibility-and-distribution) | [MOD02](#mod02)–[MOD05](#mod05) |
| <a id="r40"></a>R40 | The toolchain shall build only for declared targets and profiles and link only the services they permit. | [0.2](#02-target-platforms), [0.4](#04-runtime-profiles), [10.2](#102-library-boundaries), [UI.1](#ui1-architecture), [11.1](#111-project-format) | [TGT01](#tgt01)–[TGT04](#tgt04) |
| <a id="r41"></a>R41 | Built-in values shall follow the specified text, collection, indexing and equality rules. | [1.N1](#1n1-built-in-names), [1.11](#111-strings), [1.14](#114-collections)–[1.16](#116-comprehensions), [1.18](#118-equality-and-identity) | [VAL01](#val01)–[VAL07](#val07) |
| <a id="r42"></a>R42 | The reference project shall record the evidence level of each device result and require hardware evidence before release. | [12.2](#122-implementation-sequence)–[12.3.1](#1231-checking-compiler-rules-and-runtime-protocols) | [EVD01](#evd01)–[EVD02](#evd02) |

## Part III. Language and platform contracts

| Area | Sections |
|---|---|
| Source | [Syntax](#1-source-and-syntax) · [Types and tensors](#2-types-and-tensors) · [Grammar](#appendix-a-core-grammar) |
| Safety | [Ownership](#3-ownership-and-memory) · [Contracts](#321-explicit-contracts) · [Object model](#object-model) · [Errors](#4-errors-and-cleanup) · [Concurrency](#5-concurrency-and-memory-ordering) |
| Execution | [Targets](#0-targets-and-execution) · [Routing](#6-hardware-routing) · [Kernels and shaders](#7-kernels-and-shaders) |
| Packages | [Modules](#8-modules-and-compile-time-code) · [Interoperability](#9-interoperability) · [Libraries](#10-standard-library-and-machine-learning) · [Tools](#11-projects-and-tools) |
| Numerical computing | [FP8](#128-fp8-formats-and-arithmetic) · [Quantization](#1031-scaled-fp8-conversion) · [Distributed training](#106-distributed-training) |
| Shaders | [Stages](#76-shader-stages) · [Vulkan and DirectX 12](#77-graphics-backends) |
| Language extensions | [Trait implementations](#oop15-external-and-conditional-trait-implementations) · [Macros](#84-procedural-macros) · [Runtime evaluation](#85-runtime-source-evaluation) |
| UI | [Declarative blocks](#121-declarative-blocks) · [User interfaces](#user-interfaces) · [Counter](#ui2-declarative-hierarchy) · [Event ownership](#ui4-events-and-ownership) · [Background jobs](#ui13-asynchronous-work-and-priorities) · [Plots](#ui11-scientific-visualization) · [Node graphs](#ui12-visual-node-graphs) |
| Compilation | [Hybrid Rust/C++ compiler](#121-hybrid-reference-compiler) · [Compiler interface](#1211-compiler-interface-and-verification) · [UI compilation](#1212-ui-compilation-example) · [JIT](#66-just-in-time-specialization) |
| Verification | [Automatic checks](#212-automatic-verification) · [Property checks](#1121-checking-a-property) · [Compiler evidence](#1213-verification-evidence) · [Release gates](#12-implementation-and-release-gates) · [Evidence levels](#1221-development-environments-and-evidence) · [Conformance](#appendix-b-examples-and-conformance) · [Revision history](#appendix-c-revision-history) |

### 0. Targets and execution

Requirements · [R18](#r18) · [R19](#r19) · [R20](#r20) · [R21](#r21) · [R40](#r40)

#### 0.1 Scope and conformance

Chapters 0–11, the object model, user interfaces and Appendix A define this edition. Part I explains the design. Part II indexes the requirements. The detailed clauses govern if a summary or diagram differs. Imperatives, **shall** and **must** specify requirements. **May** permits a choice. Implementations must declare supported profiles and targets, and diagnose unsupported constructs. Safe code relies on the contracts of unsafe and foreign operations.

Chapter 12 specifies the Rust/C++ reference compiler and its release criteria. Appendix B gives examples and expected test outcomes. Examples are fragments unless marked as programs. The first release covers part of this edition (12.2).

#### 0.2 Target platforms

| Target | Contract |
|---|---|
| Intel and AMD x86-64, Linux and Windows | Little-endian, 64-bit pointers. Guard optional instructions against CPU and OS capabilities. |
| NVIDIA and AMD compute | Package separate device images. Check each operation's device and driver requirements. |
| Vulkan on Linux and Windows | Emit validated SPIR-V for compute and graphics in the selected Vulkan environment on supported NVIDIA and AMD GPUs. |
| DirectX 12 on Windows | Emit validated DXIL for Direct3D 12 compute and graphics on supported NVIDIA and AMD GPUs. |

| Host name | Platform and baseline |
|---|---|
| `x86_64-linux` | `x86_64-unknown-linux-gnu` with glibc 2.34 or later |
| `x86_64-windows` | `x86_64-pc-windows-msvc` on Windows 11 or later |
| `x86_64-none` | Freestanding code in the Core profile |

A packaged program must not require system symbols newer than its baseline.

#### 0.3 Compilation and execution

Compile host code, device images, schedules and guards ahead of time (AOT) by default. The runtime selects a legal plan under 6.1–6.5. An opt-in just-in-time compiler (JIT) can specialize checked code under 6.6. Runtime source evaluation has a separate entry point (8.5). Driver translation of a packaged image requires neither option.

```medusa
fn main(target=hybrid):
    on cpu:
        prepare()
    on gpu.nvidia[0]:
        evaluate()
```

The entry's `target` setting is a compile-time policy. It adds no runtime parameter. Section 6.1 defines placement. Section 11.1 defines build defaults. The hybrid compiler architecture is specified in 12.1.

#### 0.4 Runtime profiles

- **Core** supports fixed storage, borrowing, control flow and traps. Freestanding builds supply an entry, abort handler and any allocator they use. No implicit OS, heap, scheduler or reference-counting dependency.
- **Host** adds allocation, I/O, processes, tasks and optional device drivers. Link only reachable services. Enable JIT, source evaluation and distributed execution independently under 11.1. UI services link on demand under UI.1.
- **Device** restricts compute and graphics code to chapter 7, including transitively called functions.

### 1. Source and syntax

Requirements · [R01](#r01) · [R02](#r02) · [R03](#r03) · [R04](#r04) · [R05](#r05) · [R06](#r06) · [R07](#r07) · [R11](#r11) · [R15](#r15) · [R21](#r21) · [R39](#r39) · [R41](#r41)

#### 1.1 Block structure

Use UTF-8. Normalize CRLF to LF. A block header ends with `:` and a logical newline. Indent each block four spaces. Dedent to a previous level. Reject indentation tabs, semicolon separators and empty blocks. Use `pass` for an empty operation.

Ignore blank and comment-only lines for indentation. Inside balanced delimiters, physical newlines continue the statement. Backslash continuation is invalid. At EOF close the last logical line, then emit outstanding dedents.

Identifiers match ASCII `[A-Za-z_][A-Za-z0-9_]*` and are case sensitive. Leading underscores have no visibility effect. A standalone `_` discards a value.

Reserve `alias`, `and`, `as`, `async`, `await`, `borrow`, `break`, `case`, `component`, `comptime`, `continue`, `defer`, `delegate`, `discard`, `dyn`, `elif`, `else`, `enum`, `fn`, `for`, `from`, `if`, `implements`, `import`, `in`, `inherit`, `is`, `launch`, `loop`, `match`, `move`, `not`, `or`, `parallel`, `pass`, `record`, `requires`, `return`, `shared`, `spawn`, `task_group`, `trait`, `unsafe`, `use`, `weak`, `where`, `while` and `with`. Treat `to` as a range keyword except in function names and member access. `step` is a range keyword only directly after `to` or `to+`, or after a completed stop bound. Elsewhere it is an ordinary identifier. Write `(step)` to use such a variable as a stop bound. Other word terminals are contextual keywords or literals (Appendix A).

#### 1.2 Variables and constants

After leading underscores, a lowercase initial denotes a mutable binding. A constant name contains at least one uppercase letter and otherwise only uppercase letters, digits or underscores. Reject other value names. Use `snake_case` for variables, functions, fields and modules, `UPPER_SNAKE_CASE` for constants and PascalCase for user-defined types, traits and variants. Generic parameters have a separate naming context. Formatting preserves identifiers.

```medusa
name = "Stacy"
NAME = "Stacy"
num: int = 7
num = f32(num)
num = num + 0.5
NUM: int = 7
converted = f32(NUM)
```

Initialize a constant once. Module constants require compile-time values with no mutable storage. Local constants allow runtime initialization. Reject reassignment, retyping, shadowing and writes through a constant, including interior writes. Independent handles can still modify shared storage. Moving a noncopyable local constant consumes it permanently.

##### 1.2.1 Type transitions

Only a direct, explicit conversion assigned to a mutable local can change its static type. In `num = f32(num)` evaluate the right side under the old type. End temporary reads and check that no live loan prevents replacement (3.8). Commit the new binding only after conversion succeeds. An unconsumed source survives a failed conversion.

Each reachable predecessor of a control-flow join must supply the same type for each surviving binding. Check loop entry, back edges, `continue` and exits. Assigning a member to an explicit union preserves its union type. Fields, elements, parameters, captured storage and module bindings have fixed types. An alias cannot retype its referent.

##### 1.2.2 Type annotations

Infer local types under 2.10. Annotate named function parameters and non-unit returns. An omitted return type means `unit`. Closures may use an expected signature.

##### 1.2.2a Annotation syntax

Whitespace on either side of the annotation colon is optional. Format `id:u32`, `id :u32`, `id: u32` and `id : u32` as `id: u32`. Section 2.2.1 defines constraint blocks.

##### 1.2.3 Numeric types and literals

| Kind | Types |
|---|---|
| Integers | `i8`, `i16`, `i32`, `i64`, `u8`, `u16`, `u32`, `u64`. `int` and `isize` alias `i64`. `usize` aliases `u64` and matches C `size_t`. Lengths and dimensions are `int`. |
| Floating point | `f8e4m3fn`, `f8e5m2` (1.2.8), `f16`, `bf16`, `f32` and `f64`. `float` aliases `f64`. |
| Extended integers | `i128` and `u128` on the host. Device execution requires a supporting variant. |

Parse decimal numbers and `0x`, `0b`, `0o` integers exactly. Allow underscores only between digits. Decimal fractions or exponents denote floating literals. Apply the sign before checking the signed minimum.

1. A numeric conversion receives the exact mathematical value of a direct literal argument (1.2.5).
2. Otherwise use an expected scalar type. In arithmetic a typed operand supplies context to an untyped literal of the same kind or to an integer literal paired with a float. An integer literal must fit exactly. A floating literal rounds once to the expected floating format, nearest with ties to even. Reject overflow and implicit float-to-integer conversion.
3. Without a determining context, default integers to `int` and floats to `float`. An enclosing result annotation cannot turn two integer literals into floating operands of `/`.

##### 1.2.4 Integer overflow

Check every build profile. Reject a statically known violation on a reachable path. Trap on a dynamic violation. For addition, subtraction and multiplication, `checked.add` and its counterparts return `result[T, ArithmeticError]`, `wrapping.add` reduces modulo `2**width`, and `saturating.add` clamps to the type limits. These explicit policies also apply to constant operands.

Require `0 <= shift < width`. Left shift checks overflow. Right shift sign-extends signed values and zero-fills unsigned values. Bitwise operations use two's complement.

##### 1.2.5 Numeric conversions

`T(x)` converts a numeric value. Reject known failure and trap on dynamic failure. `T.try_from(x)` returns `result[T, ConversionError]` and succeeds only if `T` holds the exact value, including for failure known statically. Conversions between `char` and integers follow 1.11.

| Plain `T(x)` | Semantics |
|---|---|
| Any number to a floating type | Round once to nearest, ties to even. Fail on overflow. |
| Integer to integer | Preserve the value. Fail outside the destination range. |
| Floating to integer | Require an explicit mode unless the operand is a constant with an integral value. |

Thus `v: f32 = 0.1` and `f32(0.1)` give the same value, `f32(16777219)` yields `16777220` and `f32.try_from(0.1)` returns `Err`.

| Explicit mode | Semantics |
|---|---|
| `round` | Nearest representable value, ties to even. Reject overflow. |
| `floor`, `ceil`, `truncate` | Round toward negative infinity, positive infinity or zero before checking the integer destination. |
| `wrap` | Integer to integer only. For a destination of `w` bits, reduce modulo `2**w`. |
| `saturate` | Clamp finite values to the destination range. Within it, round to a floating type and require an exact value for an integer type. |

Name the mode in the call, as in `i32(x, mode=floor)`. Reject NaN and infinities for integer destinations. Float casts preserve signed zero and NaN classification. A cast of infinity preserves its sign if the destination supports infinity and fails otherwise. NaN payloads are unspecified.

##### 1.2.6 Implicit numeric promotion

For arithmetic, widen FP8 inputs under 1.2.8 before contextual literal typing. After literal typing, leave equal types unchanged. Choose the least common type that represents every value of each typed operand. Two integers require an integer. A floating operand requires a floating result with sufficient precision, range and subnormal support. Never introduce a type that no operand has if it is 128 bits wide or, in device code, `f64`. If no unique least type remains, require a cast. Promotion never changes a source binding.

When a tensor, vector or matrix meets a scalar of the same kind, integer or floating, convert the scalar to the element type under 1.2.5 instead. An `f64` learning rate thus scales an `f32` tensor without widening it. Comparisons between integer types compare mathematical values and need no common type. Other comparisons use the common type.

| Operands | Common type |
|---|---|
| `i8` and `u8` | `i16` |
| `i32` and `f32` | `f64` on the host, none in device code |
| `f16` and `bf16` | `f32` |
| `i64` and `f32` | None |
| `int` and `float` variables | None. `count * 0.5` also fails for an `int` variable `count`. Write `f64(count) * 0.5`. |
| `i64` and `u64` | None |
| `f32` tensor and `f64` scalar | `f32` elements |

##### 1.2.7 Floating-point arithmetic

| Function mode | Contract |
|---|---|
| `standard`, default | Follow `strict` except in `@`, floating reductions and floating collectives (10.6). Those may use any order, fused operations and wider intermediates within their published error bounds. Vulkan compute may also flush subnormals (7.7). |
| `strict` | Round basic operations to nearest, ties to even. Preserve subnormals, signed zero, expression order and the reduction tree in 10.1. Prohibit implicit contraction. Prohibit implicit precision reduction except for the scalars in 1.2.6. `fma` requests one rounding. |
| `deterministic` | Apply strict rules and fix algorithm, schedule and random stream for the same build, target and inputs. Reject nondeterministic operations. |
| `relaxed` | Permit reassociation, contraction and alternative reduction trees. |
| `fast` | Also permit documented approximations and subnormal flushing. |
| `shader`, default in shader stages | Follow the precision, rounding and subnormal rules that the selected graphics API publishes (7.7). |

`@math(mode)` fixes the contract of a function and its specializations. Callers cannot weaken it. A function without the attribute uses its caller's mode, so one setting reaches the library code below it. Record an unset mode as inherited in the public interface. A function value or `dyn` entry keeps the mode of the code that created it. When a value enters `deterministic` code from another mode, reject it if it contains a callable or `dyn` type that does not name `Deterministic` (3.2.1). Code entered from outside Medusa or started by its runtime begins in `standard` unless the project selects another mode (11.1). Shader stages begin in `shader`.

All modes retain safety checks. Exclude unsupported targets. Publish the domain and error bounds of each mathematical library operation per target. Determinism does not guarantee bitwise agreement across targets.

##### 1.2.8 FP8 formats and arithmetic

Use the byte layouts in [OCP OFP8 1.0, section 5](https://www.opencompute.org/documents/ocp-8-bit-floating-point-specification-ofp8-revision-1-0-2023-12-01-pdf-1#page=13). `f8e4m3fn` uses OCP E4M3 and `f8e5m2` uses OCP E5M2. Each value occupies one byte. Bit 7 is the sign. Both formats preserve signed zeros and subnormals. The remaining seven bits encode the exponent followed by the fraction.

| Type | Exponent bits / bias | Fraction bits | Min positive subnormal | Min positive normal | Max finite | Special magnitudes (sign removed) |
|---|---|---|---|---|---|---|
| `f8e4m3fn` | 4 / 7 | 3 | 2⁻⁹ | 2⁻⁶ | 448 | `0x7F` NaN. No infinity. |
| `f8e5m2` | 5 / 15 | 2 | 2⁻¹⁶ | 2⁻¹⁴ | 57,344 | `0x7C` infinity, `0x7D`–`0x7F` NaN |

For exponent field `e`, fraction field `f`, fraction width `m` and bias `b`, decode special magnitudes first. For `e = 0` the magnitude is `(f / 2**m) * 2**(1 - b)`. Otherwise it is `(1 + f / 2**m) * 2**(e - b)`. Apply the sign bit last.

Casts follow 1.2.5. Only explicit quantization (10.3.1) maps conversion overflow to special values. Raw byte copies preserve all bits. Require the format identifier in serialized and foreign tensors.

Widen FP8 operands to `f32` for binary arithmetic, `fma` and `@` before applying the ordinary promotion rules. Negation preserves the element type. Never narrow an arithmetic result to FP8 implicitly. A plain cast uses the encoded value without scaling. Use native instructions or equivalent lowering only when encoding, rounding, accumulation and special values match the selected policy. Otherwise exclude the variant under 6.2.

#### 1.3 Function declarations

```medusa
fn scale(x: f32, factor: f32 = 2.0) -> f32:
    return x * factor

fn square(x: f32) -> f32 = x * x
```

Named functions and bound methods are first-class values. Calling `async fn` produces a task whose completion type is the declared return type (5.1).

#### 1.4 Returns

A non-unit block must return explicitly, propagate failure or diverge on every reachable path. An expression body after `=` returns its value. Bare `return` returns `()` of type `unit`. Returned views obey 3.4.

#### 1.5 Arguments and defaults

```medusa
fn generate(seed: int, /, *, steps: int = 20, guidance: f32 = 7.5):
    pass
```

Parameters before `/` are positional-only. Parameters after `*` or a variadic `*values: T` are named-only. The variadic parameter collects remaining positional arguments as a read-only sequence. Each marker may appear once. Place `/` before the star and required positional parameters before optional ones.

Evaluate the callee and supplied arguments once in source order. Reject duplicate, unknown or missing required arguments. Defaults are pure compile-time expressions. Instantiate omitted defaults per call in declaration order with independent mutable storage.

#### 1.6 Scope and shadowing

Unannotated assignment updates the nearest visible mutable binding or creates a local if no binding exists. An annotated declaration in a nested block shadows a variable. Evaluate its initializer before introducing the new binding. Reject same-block redeclaration. A parameter or local may reuse the name of a function, module or prelude entry. It hides that entry until its scope ends.

Branch-local bindings expire at block exit. Loop targets and pattern bindings scope over their body, including applicable guards. Declare a shared result before a branch to initialize it on multiple paths.

#### 1.7 Control flow

`if`, `elif` and `while` require `bool`. Evaluate only the selected conditional arm. Sequential `for` follows source iteration order. A value-producing `loop` requires matching types on all reachable `break expression` exits. `continue` runs local cleanup before the next iteration. Section 5.2 governs parallel loops.

##### 1.7.1 Ranges

`to` excludes the endpoint. `to+` includes it when reached. `0 to 100` yields 0 through 99. `100 to+ 0 step -1` yields 100 through 0. With equal endpoints only the inclusive form yields a value.

Evaluate integer bounds and step once. A typed bound gives its type to an untyped literal bound, so `0 to count` yields `i32` values for an `i32` count. Then promote bounds to their common integer type. The step is a signed displacement, default +1. Reject a known zero step and trap on a dynamic zero. A step pointing away gives an empty range. Compare the mathematical next value to the endpoint before incrementing to prevent wraparound. Open bounds require a slice. Use `linspace` for floating progressions.

#### 1.8 Pattern matching

Evaluate the subject once. Test arms in source order without fallthrough. Patterns include literals, ranges, tuples, fields, variants, union types, alternatives and `_`. Alternatives must bind identical names and types.

Guards borrow read-only. Commit bindings and moves only after the guard succeeds. Guarded arms cannot establish exhaustiveness. Reject incomplete matches and warn on unreachable arms. Value arms use `case pattern => expression` and require a common static result type.

#### 1.9 Operators

Precedence decreases down the table and within rows marked "then". Binary operators associate left unless specified. Evaluate operands left to right subject to short-circuiting and branch selection.

| Group | Operators |
|---|---|
| Postfix | Call, indexing, `.` including trait qualification, `?.`, propagation `?` |
| Power | `**`, right associative, allows a prefix on the right |
| Prefix | `+`, `-`, `~`, `move`, `borrow`, `await`, `spawn`, `comptime`, `shared`, `weak` |
| Products | `*`, `/`, `//`, `%`, matrix multiplication `@` |
| Sums and shifts | `+ -` then `<< >>` |
| Bitwise | `&` then `^` then vertical bar |
| Range | `to` or `to+` with optional `step`, non-associative |
| Comparison | `==`, `!=`, `<`, `<=`, `>`, `>=`, `is`, `is not`, `in`, `not in` |
| Logic | `not` then `and` then `or`, Boolean operands only |
| Recovery and choice | `??` then `a if test else b`, both lazy and right associative |

Chained comparisons evaluate each middle value once and stop at the first false result. `and` and `or` short-circuit. The conditional evaluates its test first. Assignment is a statement. Compound assignment evaluates its destination address once. Its forms are `+=`, `-=`, `*=`, `/=`, `//=`, `%=`, `@=`, `**=`, `&=`, `|=`, `^=`, `<<=` and `>>=`. Each computes the result of its operator under the same rules and checks, then assigns it. Tokenize `to+` as one token. Write `to +x` for an exclusive bound with unary plus.

Integer `**` requires a nonnegative exponent and keeps the type of its base. Reject a known negative exponent and trap on a dynamic one. Overflow follows 1.2.4, and `0 ** 0` is 1. Floating `**` uses the common type of its operands and the error bound published for `pow` (1.2.7).

#### 1.10 Division and modulo

`/` requires a floating operand and a common type under 1.2.6 after contextual typing. `7 / 2` fails. `f64(7) / 2` yields `3.5`. Floating division follows IEEE special-value rules.

Integer `//` rounds toward negative infinity. For nonzero `b`, `a % b` is zero or has the sign of `b` and satisfies `a = b * (a // b) + a % b` in mathematical integers. Thus `-7 // 2` yields `-4` and `-7 % 2` yields `1`. A zero integer divisor fails. Division also fails if the quotient cannot be represented. Minimum signed integer modulo minus one yields zero without computing an overflowing quotient. `trunc_div` and `rem` truncate toward zero. Use explicit math functions for floating floor division and modulo.

#### 1.N1 Built-in names

Built-in types use lowercase, including `str`, `char`, `bytes`, `bool`, `unit`, `option`, `result`, `shared` and the containers in 1.14. Boolean literals are `True` and `False`. Standard variants include `Some`, `None`, `Ok` and `Err`. Built-in options such as `floor`, `omit` and `seq_cst` are lowercase words that only the receiving parameter interprets. They remain ordinary names elsewhere.

#### 1.11 Strings

`str` holds immutable UTF-8. Literals may use static storage. Owned strings move. `char` represents one Unicode scalar. `len(text)` counts scalars and `byte_len(text)` counts bytes. Reject integer indexing on `str`. Use `chars`, `bytes_of` or `graphemes`. Byte ranges exposed as text must start and end at scalar boundaries.

Single or double quotes delimit strings. Triple quotes allow newlines. The `r` prefix disables escape processing. Ordinary escapes include backslash, quotes, `\n`, `\r`, `\t` and `\u{...}` for a valid scalar. The `$` prefix enables interpolation. Evaluate fields once from left to right. Double braces escape braces. A format suffix can set alignment, width and precision. Formatting produces owned text unless sent directly to a writer.

```medusa
message = $"Hello, {name}"
summary = $"Mean = {mean(grades):.2f}"
```

A literal of exactly one scalar, counted after escape processing, takes type `char` where `char` is the expected type: an annotated binding, a parameter, a return, a pattern for a `char` subject or a comparison with a `char` operand. Either quote style works. Without that context it is a `str`. It is also a `str` where both types are acceptable, as among overloads. Reject any other literal where `char` is expected, including an interpolated one.

```medusa
comma: char = ','           # A char
is_comma = letter == ','    # A char, because letter is one
label = ','                 # A str
```

`char(text)` converts a `str` of exactly one scalar. As in 1.2.5, reject a known failure and trap on a dynamic one. `char.try_from(text)` returns `result[char, ConversionError]`.

`T(c)` converts a `char` to an integer type `T` and yields its scalar value under the integer rules of 1.2.5, so `u32(c)` always succeeds. `char(n)` converts an integer that is a Unicode scalar value: 0 to `0x10FFFF` without the surrogates `0xD800` to `0xDFFF`. Both reject a known failure, trap on a dynamic one and offer `try_from`. The argument of an integer conversion is a `char` context, so `u32('a')` is 97. Reject arithmetic on a `char`. Convert first, as in `char(u32(c) + 1)`.

#### 1.12 Comments and documentation

`#` starts a line comment. `#[ ... ]#` delimits a nestable block comment. `$[ ... ]$` contains non-nesting Markdown documentation for the next declaration at the same scope. The closing `]$` must start a line or follow whitespace, and must end its line. Math such as `$[0, 1]$` therefore stays inside the block. A blank line before the declaration detaches it and generates a warning. Recognize multi-character delimiters first. Ignore comment delimiters inside strings.

#### 1.13 Destructuring

Evaluate sources before writing targets. Check arity, types, moves and destination overlap as a group. A dynamic length mismatch traps before any write. `x, y = y, x` swaps distinct values. `Point(x, y) = p` follows field declaration order. `Point(x=left, y=top) = p` selects fields by name. Drop discarded owned temporaries. A borrowed pattern cannot extract ownership.

#### 1.14 Collections

| Type | Storage and iteration |
|---|---|
| `array[T, N]`, `tuple[A, B]` | Fixed homogeneous array or heterogeneous tuple, in declaration order |
| `list[T]`, `buffer[T]` | Growable sequence or fixed-length owning allocation |
| `slice[T]` | Borrowed span with length, stride and source lifetime |
| `dict[K, V]`, `set[T]` | Insertion order. Replacement preserves position. Deletion followed by reinsertion appends. |
| `vec[T, N]`, `matrix[T, R, C]` | Fixed numerical vectors and matrices. A vector constructor concatenates scalar and vector arguments into exactly `N` elements of type `T`. |
| `tensor[T, Shape]` | Numerical array with explicit or inferred layout and placement (2.4–2.7) |

Infer empty collection types under 2.10. `[]` is a list, `{}` a dictionary and `set()` an empty set. Nonempty braces without key-value pairs form a set. For duplicate keys the last value wins. Keys require a stable equivalence relation and equal hashes for equal values.

An exclusive iterator may modify its current element. Reject structural mutation, including reallocation, while any view or iterator remains live.

#### 1.15 Indexing and slicing

An index may have any integer type. For length `n`, add `n` once to each negative explicit index. Element indices must lie in `[0, n)`. Reject invalid bounds without clipping. Use `get(values, i)` for an optional borrowed element. Index a tuple with a compile-time constant, as in `pair[0]`, because each element can have a different type.

| Slice | Start and stop |
|---|---|
| Forward exclusive | Both in `[0, n]`. Defaults are 0 and `n`. |
| Reverse exclusive | Explicit bounds name elements. Defaults are the last element and a sentinel before zero. Explicit `-1` always names the last element. |
| Inclusive | The stop is required. Both bounds must name elements. An omitted start follows the step direction. |

A full exclusive slice of an empty sequence is empty in either direction. Apply 1.7.1 after normalization. A scalar index removes one axis. A slice retains it. Omitted trailing axes span their full extent. Slices borrow by default. Writable views require exclusive, injective addressing (3.5).

```medusa
values = [10, 20, 30, 40, 50]
last = values[-1]
view = values[1 to 4]
reverse = values[4 to+ 0 step -1]
independent = values[1 to 4].copy()
```

#### 1.16 Comprehensions

`[x ** 2 for x in 0 to 10 if x % 2 == 0]` builds a list. Braces build a set or dictionary. Parentheses form a lazy single-pass generator. Evaluate nested clauses left to right.

`[f(x) parallel for x in xs on gpu]` preserves logical input order. Compact filtered results stably. Resolve duplicate keys in source order. `tensor[f32, (N,)](x for x in xs)` checks count and conversion before publishing the tensor.

#### 1.17 Optional values

`T?` means `option[T]`. Each `?` adds a layer. `Some(None)` and `None` are distinct in `T??`. A context requiring `T?` accepts `None`, `Some(x)` or a `T` wrapped as `Some`. An absence check narrows a stable binding until invalidated by mutation, aliasing or a control-flow merge.

`?.` skips access on absence and flattens one optional result. `??` evaluates its fallback only on absence. `unwrap()` traps on absence. See 4.2 for propagation. A raw null pointer cannot form a safe reference.

#### 1.18 Equality and identity

`==` and `!=` return one `bool`. Floating NaNs compare unequal, including to themselves. Signed zeros compare equal. Compare records by fields, sequences by ordered elements, sets by membership, maps by key-value pairs and tensors by shape and corresponding elements. Tensor equality never broadcasts. Show required reductions and synchronization in the execution plan. `eq_elements(a, b)` returns an elementwise comparison with broadcasting.

`is` and `is not` test optional absence or handle identity. Two shared handles are identical if they refer to the same allocation. `memory.overlaps` tests physical overlap. Byte comparison requires initialized, padding-free representations. `is_close` uses explicit or documented tolerances.

#### 1.19 Overloads

Consider only the root of each specialization family (OOP.16). Filter candidates by name, arity, labels, generic bounds and legal conversions. Rank exact matches before lossless promotions. Prefer a candidate no worse on every argument and better on at least one. For identical matches prefer a concrete declaration over a generic one. Reject remaining ties. Return type and target speed never resolve source overloads.

Bind an operator to a named function of the required arity with `@operator("+")`, `@operator("<")` or `@operator("[]")` for addition, less-than or indexing respectively. At least one operand must have a nominal type local to the package. Reject duplicate overload signatures, new operators and changes to operator precedence. Comparisons return `bool`. A returned indexing view borrows its source. Assignment, short-circuiting, identity, propagation and ranges cannot be overloaded.

Target variants of one operation share a signature, access and effect contracts, and numerical policy. Resolve the overload first, the explicit specialization second (OOP.16) and the target variant last (6.1).

#### 1.20 Closures

```medusa
square = (x: f32) => x * x
doubled = map(numbers, x => x * 2)
work = move () => process(data)
fetch = async (url: str) => await http.get(url)
```

Multiline closures use anonymous `fn` bodies. An unannotated parameter takes its access from the expected callable type and otherwise follows 3.2. State it as in `(write xs: list[int]) => xs.append(1)`. Capture only referenced fields. Infer shared reads or exclusive writes. By-value captures copy copyable values. Capturing an existing noncopyable owner requires `move`. A closure that consumes a capture is single-use. Reject escapes beyond borrowed lifetimes. Apply chapters 5 and 7 to parallel and device closures.

A callable type records how it may be called. `fn(T, U) -> V` allows repeated calls through shared access. `write fn(T) -> U` allows repeated calls but needs exclusive access, because a call may change captured state. `owned fn(T) -> U` allows one call, which consumes the callable. Reject a closure where the expected type allows more than the closure does. Section 3.2.1 gives the lifetime and effect contracts of callable types, and 5.2 their thread safety.

#### 1.21 Declarative blocks

A call followed by an indented block builds a value. Use it as a statement, the right side of a local binding or the operand of `return`. The head is a named or qualified call with optional type arguments. Parentheses are required. Existing control headers retain their meaning. In `if ready():` the suite belongs to `if`.

`@builder` marks a component with one or more accessible `write fn add(child: T) -> unit` overloads and one accessible `owned fn finish() -> R`. A builder may instead declare `owned fn add(child: T) -> B`, where `B` is also a builder. Each child then consumes the current builder and yields the next, whose type can record the children so far. The head must return a builder by value. Ordinary calls without a block return the component unchanged. Use normal overload, access and effect checks, including for user-defined builders.

1. Evaluate the head once under 1.5. Bind its result to a fresh, inaccessible local. Enter a lexical scope.
2. For each executed bare expression of non-unit type, call `add` once with that expression. A consuming `add` replaces the current builder with its result. Evaluate unit expressions for effect. Assignments, declarations and `pass` emit no child. Select the overload statically and apply 3.2 to existing move-only arguments.
3. Branches and sequential loops emit into the nearest builder in execution order. With a consuming `add`, all branches must leave the same builder type and a loop body must preserve it. An unbound nested block emits its completed value. A bound block only stores its result. A function or closure body starts a separate context.
4. On normal completion, leave the child scope and consume the current builder with `finish` exactly once. The block has type `R`. A bare outer block must return `unit`. Bind or return other results.
5. On early exit or error propagation, skip `finish` and clean up under 3.12. Earlier effects remain observable. Reject children or outputs that outlive their sources. Parallel iterations cannot append to the same builder.

```medusa
record SumState:
    value: i64 = 0

@builder
component Total:
    state: SumState = SumState()

    public write fn add(child: i64):
        self.state.value += child

    public owned fn finish() -> i64:
        return self.state.value

fn total() -> i64:
    return Total():
        1
        for i in 2 to+ 4:
            i
```

`total()` returns 10. The block emits four integers. A child of type `str` fails at its source span because no `add` overload accepts it.

The same rules apply to `std.ml.Sequential` and `std.data.Pipeline`. Both use a consuming `add`, so their types carry the shape and dtype at each end. `Sequential[In, Out]` declares `owned fn add[L: Layer[Out]](owned layer: L) -> Sequential[In, L.Output]`. `Layer[X]` is a trait for layers that accept `X`, with an associated `Output`. An empty `Sequential()` has type `Sequential[T, T]`, and its layers determine `T`, the input type. A layer that does not accept `Out` fails at its own line. A loop may add layers that keep `Out` unchanged. A pipeline checks each stage's input against the preceding output in the same way. Emit guards for dynamic dimensions. Building a description runs neither training nor data processing.

```medusa
from std.ml import Sequential, Linear, ReLU
from std.data import Pipeline, Normalize, Split

model = Sequential():
    Linear(784, 256)
    ReLU()
    Linear(256, 10)

pipeline = Pipeline():
    Split(train=0.8, test=0.2)
    Normalize()
```

On split data, `Normalize` fits statistics on the training partition and applies them to both partitions (10.5).

#### 1.N2 Prelude

The prelude supplies built-in types, constructors, variants and the names below. Its functions have no automatic member aliases. Names that need Host services, such as `print` and `box`, are unavailable in the Core profile.

| Group | Names |
|---|---|
| Output and checks | `print`, `assert`, `debug_assert`, `panic` |
| Reductions (10.1) | `sum`, `mean`, `median`, `min`, `max`, `variance`, `std`, their fallible forms such as `try_mean`, and `StatsError` |
| Collections and text | `len`, `byte_len`, `numel`, `map`, `get`, `parse`, `chars`, `bytes_of`, `graphemes`, `linspace`, `broadcast_to` |
| Numbers | `fma`, `ceil_div`, `trunc_div`, `rem`, `is_close`, `eq_elements` |
| Ownership | `drop`, `box`, `pin`, `split_at_mut`, `try_borrow_regions`, `replace_fields`, `project` |
| Types | `typeof`, `sizeof`, `alignof`, `bitcast` |
| Traits and bounds | `Numeric`, `Ordered`, `Device`, `Send`, `Sync`, `Pure`, `Deterministic` |
| Error types | `ArithmeticError`, `BorrowError`, `ConstraintError`, `ConversionError`, `DeviceError` |
| Namespaces | `checked`, `wrapping`, `saturating` (1.2.4), `memory` (1.18) |
| Device code only (7.2–7.3) | `global_id`, `barrier`, `workgroup_array` |

### 2. Types and tensors

Requirements · [R03](#r03) · [R08](#r08) · [R09](#r09) · [R13](#r13) · [R15](#r15)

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

Solve constraints within a lexical body. Later uses may determine an unresolved type. For example, `numbers = []` followed by `numbers.append(1)` infers `list[int]`. Reject unresolved or conflicting constraints with source locations. Respect explicit contracts. Resolve types, access, effects and placement in that order. Iterate recursive access summaries to a fixed point. Cost estimates cannot resolve source ambiguity.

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

### 3. Ownership and memory

Requirements · [R06](#r06) · [R07](#r07) · [R08](#r08) · [R11](#r11) · [R12](#r12) · [R13](#r13) · [R36](#r36)

#### 3.1 Assignment

The source type determines assignment. Later uses cannot change it.

| Source | Effect |
|---|---|
| Scalar, read reference, copyable aggregate | Copy the value. A copied reference retains the same loan. |
| Strong or weak shared handle | Retain one handle of the same kind (3.7). |
| Other values, including owning strings, lists, tensors and exclusive references | Move the value. Reject use of the source until reinitialized. |

A refinement follows its base. A copyable aggregate requires proof that all fields are copyable and no custom cleanup runs. `move` explicitly transfers ownership. `.copy()` requests independent contents when supported. The compiler cannot resolve access conflicts by inserting copies, allocations, reference counting, locks or synchronization.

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

Never infer `write` for a parameter. Reject a body that modifies an unannotated parameter. Suggest `write` to change the caller's value, `copy` to change a local copy or `owned` to take the value over. For other unannotated parameters, infer `owned` if the body stores or returns the owner (3.1), `copy` for copyable inputs and `read` otherwise.

On a `public` declaration, an unannotated parameter is `copy` for a known copyable type and `read` otherwise. Mark `owned` explicitly. An internal declaration counts as `public` here and in OOP.6 if a public import, delegate or trait implementation exports it. Changing a body can then never change exported access.

Bodyless trait methods use the same defaults as `public` declarations. An implementation takes its access from the trait (OOP.11), or the least access if it serves several traits. Container arithmetic reads operands. Compound assignment writes its destination. Element insertion follows 3.1.

At an owning call, mark an existing move-only argument or receiver explicitly, as in `consume(move data)` or `(move model).into_weights()`. Fresh temporaries require no marker. Borrowing at calls is implicit. Reject conflicting accesses among arguments, the receiver and live loans. Protect each loan through its last use (3.4).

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

Reject partial moves that bypass custom destruction, move pinned data or break coupled invariants. A consuming decomposition must discharge every ownership obligation. Extract indexed elements through removal or replacement.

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

On scope exit, return, propagation, loop exit or cooperative cancellation, drop live locals and run `defer` actions in reverse initialization or registration order. Skip moved and uninitialized places. Drop fields in reverse declaration order after custom cleanup (OOP.4), and array elements in reverse index order. Validate a replacement before dropping the previous value. Reject lifetime conflicts instead of reordering observable cleanup.

`drop(value)` consumes its argument without a separate `move` marker. `with resource as handle:` binds the resource until scope exit. Neither may invalidate live loans. Destructors cannot suspend, propagate errors or wait for device completion. Use `async with` or `await handle.close()` for fallible asynchronous cleanup (4.3). Reclaim storage used by submitted work only after finalization under 5.3. Aborting traps provide no cleanup guarantee.

### Object model

Requirements · [R12](#r12) · [R13](#r13) · [R14](#r14) · [R15](#r15)

#### OOP.1 Foundational model

Components act on data held in records. Compose behavior through traits and delegation. Only records support field inheritance. Functions, bound methods and constrained type values are first class. None requires dynamic dispatch or heap allocation by default.

#### OOP.2 Record-backed component state

Persistent application data belongs in records. A component may own, borrow or share multiple records, bind services and resource handles directly, or remain stateless. A widget declares its inputs as direct fields (UI.3). Local variables need no record.

```medusa
record CounterState:
    value: int = 0

component Counter:
    state: CounterState

    public:
        write fn increment():
            self.state.value += 1

        fn get() -> int:
            return self.state.value

fn main():
    counter = Counter(CounterState())
    counter.increment()
```

`state: CounterState = CounterState()` supplies a default. `state = record:` introduces an anonymous record with indented fields. Components may also declare named local records. Borrowed state uses `ref[T]` or `ref[write T]` and cannot outlive its source.

#### OOP.3 Construction

Generate constructors for records and components without custom initializers. Required fields follow declaration order. Supply defaulted fields by name or evaluate their defaults independently per instance. Owning fields take values under 3.2, as in `Counter(move existing_state)`. Validate field and record predicates before publication.

Only components may define or overload `fn init(...)`. A fallible `fn init(...) -> result[unit, E]` makes construction return `result[Self, E]`. `init` and `drop` always have exclusive access to `self`. Failure mode alone cannot distinguish overloads. Reject escape, callbacks exposing partial state and whole-instance calls before initialization completes. On failure drop only initialized fields.

#### OOP.N1 Terminology

`record`, `component`, `trait` and `fn` declare data, behavior, capabilities and functions respectively. Contracts describe declaration obligations. There is no `contract` keyword.

#### OOP.4 Cleanup

Only components may define a destructor, `fn drop():`. Invoke it once with all fields valid before field destruction (3.12). A record releases its owned fields recursively. Dropping a borrowed field releases only that reference. A shared field releases one handle (3.7).

#### OOP.5 Encapsulation

Module declarations default to package visibility (`internal`). Record fields default to public within the record's visibility. Component members default to private. Private members are accessible only within their declaration scope. Trait requirements inherit trait visibility. An exported signature cannot expose a less visible type.

Plain `public` fields permit reads and validated writes. `public read` limits external access to reads. `public write` explicitly permits updates. Ordinary field updates require exclusive access. Interior mutation follows 3.9. A record-wide `where` predicate binds the named fields. Validate all affected predicates before commitment. `replace_fields(record_value, low=a, high=b)` checks one joint update and returns a result. Failure preserves the old value. Reject mutable projections that could bypass validation.

#### OOP.5.1 Visibility syntax

Apply `public`, `private` or `internal` to one declaration or group declarations under `public:`, `private:` or `internal:`. Groups end at dedent and introduce no namespace. Visibility and access groups may nest in either order. Reject duplicate or conflicting modifiers on one axis. Method modifier order is visibility, `override`, receiver access or classification, `async` or `unsafe`, then `fn`. Reject access modifiers on static methods.

A component method implementing a requirement must be visible to all callers of the trait on that component. A trait-specific block exposes its entries through the trait's visibility.

#### OOP.6 Instance methods

Instance methods implicitly receive `self`. Use `self.member` for instance members. For private and internal methods, infer receiver access as read, write or owned based on use. A `public` method reads `self` unless marked `write` or `owned`. An implementation of a trait method takes its access from the trait under 3.2. Reject a body that needs more than its declared access. A method taking a read loan may perform only the interior mutations defined in 3.9. Binding a method as a function captures its receiver with those permissions under 1.20. A mounted method in an action slot uses the dispatch rule in UI.4. Protect the whole receiver unless an exported field summary permits narrower access. Concurrent calls require compatible effects across all arguments, captures and receiver regions.

#### OOP.7 Type-associated methods

A method that needs a receiver directly, indirectly or by trait obligation is an instance method. Otherwise infer `static` for private and internal methods. A `public` method is an instance method unless marked `static`. Validate explicit `static fn` or `instance fn` against the body and obligations. `Self` denotes the concrete enclosing type. `Type.method` binds a static method without constructing an instance. Classification is part of the public contract and implies neither purity nor device eligibility. Records cannot declare methods.

#### OOP.8 Data inheritance

`record Employee inherit Person, Contact:` extends fields at compile time. Each base supplies all fields unless `include` selects a subset, as in `include Contact.email`. Rename with `rename Person.id as person_id`. Preserve types, defaults, access and constraints. Reject cycles and selections that discard an invariant on a retained field. An explicit `override` may replace a field default subject to the same constraints.

#### OOP.9 Field conflicts and projection

Merge compatible paths to the same original field. Resolve distinct origins sharing a name or incompatible inherited definitions by selection or renaming. Declaration order never resolves conflicts.

Only a complete inherited base may project implicitly for reading. Matching unrelated fields confer no conversion. A borrowed projection maps fields without copying or assuming contiguous layout. A writable projection must preserve every derived invariant (OOP.5). `project[Base](move derived)` consumes its source under the move rules. `project[Base](derived.copy())` consumes an independent copy. Drop unused fields under 3.12.

#### OOP.10 Traits and capability interfaces

Declare conformance on a component with `implements Trait`, or for any type in an external `impl` block (OOP.15). Matching signatures alone confer no capability. Traits can require methods, supply defaults and declare associated types or constants. An associated type can have bounds, as in `type Output: Numeric`. They store no instance data. `trait Trainable requires Predictor:` requires every Predictor obligation. Reject cycles. Bind each associated member exactly once per capability.

```medusa
trait Predictor:
    type Input
    type Output

    fn predict(x: Self.Input) -> Self.Output

fn infer[M: Predictor](model: M, x: M.Input) -> M.Output:
    return model.predict(x)
```

In a Predictor implementation, `type Input = tensor[f32, (28, 28)]` and `type Output = tensor[f32, (10,)]` bind existing types. A `(32, 32)` input fails shape checking. An associated constant such as `WIDTH: int` requires a compile-time value.

#### OOP.11 Access for required trait methods

Bodyless trait methods default to instance methods unless marked `static`. An unmarked required instance method borrows `self` for reading. `write` requires exclusive access and `owned` consumes the receiver. Apply modifiers individually or in indented groups. Methods with bodies follow OOP.6, using the visibility of the trait.

```medusa
trait Model:
    fn predict(x: f32) -> f32

    write:
        fn train(x: f32, target: f32)
        fn reset()

    owned fn into_weights() -> list[f32]

    fn predicts_positive(x: f32) -> bool:
        return self.predict(x) >= 0.5
```

Implementation bodies need no repeated access modifiers. Incrementing an ordinary counter in `predict` violates its read contract. A read-only body may satisfy a write requirement. Trait callers still grant exclusivity. An owned entry consumes the receiver even if its body only reads it.

#### OOP.12 Overrides and independent trait implementations

Select the implementation for each pair of trait and target type (OOP.15–OOP.16). Resolve its methods by trait identity, name and signature, independent of declaration order. Check parameter and return types, access, lifetimes, errors, effects and numerical policy against every satisfied requirement.

1. Merge equivalent paths to the same original default. Independent declarations remain distinct.
2. Bind trait-specific implementations to their own entries first. Apply compatible component-wide methods to remaining matching entries. Apply delegation (OOP.13), then defaults. Reject unsatisfied requirements.
3. Implement a required method with `fn`. Replacing any matching default requires `override fn`. Reject `override` without a matching default. One override can satisfy multiple compatible entries. A method cannot replace a default through an incompatible signature.
4. Resolve an unqualified call to a matching component method, an explicit `use Trait.method` selection or the sole applicable implementation. Reject competing selectors, a selector competing with a component method, or any remaining ambiguity. A selector changes only unqualified lookup.
5. `server.Database.connect()` calls the effective Database entry. A generic call uses its bound's entry. Qualify ambiguous bounds. Inside an implementation, `Trait.method(self)` calls that original default directly. Reject a direct call without a default or without sufficient permissions.

```medusa
trait Database:
    write fn connect()

trait Network:
    write fn connect()

component Server implements Database, Network:
    use Database.connect

    Database:
        fn connect():
            print("Database connected")

    Network:
        fn connect():
            print("Network connected")

fn main():
    server = Server()
    server.connect()
    server.Network.connect()
```

Removing `use Database.connect` makes only the first call ambiguous. The second always calls Network.

Defaults never run in combination implicitly. A combining override specifies each call in order. Check each against prior moves and outstanding loans.

```medusa
trait LossTracker:
    write fn clear_loss()

    write fn reset():
        self.clear_loss()

trait AccuracyTracker:
    write fn clear_accuracy()

    write fn reset():
        self.clear_accuracy()

record TrainingState:
    loss: f64 = 0.0
    accuracy: f64 = 0.0

component Trainer implements LossTracker, AccuracyTracker:
    state: TrainingState = TrainingState()

    public:
        fn clear_loss():
            self.state.loss = 0.0

        fn clear_accuracy():
            self.state.accuracy = 0.0

        override fn reset():
            LossTracker.reset(self)
            AccuracyTracker.reset(self)
```

Both trait entries call the combined override. It clears loss before accuracy.

#### OOP.13 Composition and delegation

`delegate Predictor to model` forwards that capability and its associated bindings to an accessible dependency. The enclosing component must declare `implements Predictor`. `delegate model.predict as classify` forwards one method, private unless exported. No wildcard forwarding.

A delegated trait forwards the dependency's effective entries. A local replacement of a default still needs `override`. Reject cycles and competing providers. Check forwarding like a direct call, including access, consumption, visibility, effects and result lifetimes. A read-only dependency cannot forward an operation that requires mutable access.

#### OOP.14 Dispatch and type values

Dispatch statically unless explicitly requested with `dyn`. Bind all associated types required by dynamic calls, as in `dyn Predictor[Input=Image, Output=u32]`. A borrowed dynamic handle carries a data pointer and method table. Owning handles require explicit storage and destruction metadata. Only owning handles may consume the receiver. Table layout is compiler-private.

Dynamic entries need a fixed calling convention and representable argument and result layouts after binding. Exclude static methods, unbound generic methods and unsized `Self` returns. A `type[T]` value supports statically checked factories. Runtime selection among unrelated product types requires a tagged union or a common dynamic interface.

#### OOP.15 External and conditional trait implementations

A module-level `impl Trait for Type:` supplies a trait outside the type's declaration. The target may be a component, record, enum, distinct type or built-in type. The package must define the trait or the target, so only the trait's package can implement it for a built-in type. Resolve aliases before checking ownership. Records, enums and distinct types still declare no methods of their own. Record inheritance does not carry implementations over. A refinement uses those of its base, except for a trait with a method that writes or returns a `Self` value, because the result could break the predicate. An implementation may bind associated members and implement trait methods. It adds no fields and grants no access to private members outside their declaring scope. Methods inherit trait visibility. Reject a visibility modifier on `impl`.

Bind every implementation parameter through the trait or target type. Require all generic bounds, parent traits and any compile-time `where` condition. A generic caller must prove conformance from its declared constraints. Reject circular proofs. Check all inline and external declarations across the resolved package graph. Import order cannot select an implementation.

```medusa
trait Width:
    static fn width() -> int

component Scalar implements Width:
    public static fn width() -> int = 1

component Pair[T]:
    pass

@label(pair_width)
impl[T: Width] Width for Pair[T]:
    static fn width() -> int = 2 * T.width()

@specializes(pair_width)
impl Width for Pair[Scalar]:
    static fn width() -> int = 2
```

`Pair[Scalar].width()` selects the specialized body. `Pair[Pair[Scalar]].width()` uses the general body and returns 4. Reject `Pair[T].width()` if `T` does not implement `Width`.

#### OOP.16 User-defined specialization precedence

`@label(name)` assigns a package-unique identifier to a generic function or external implementation. `@specializes(name)` identifies the single immediate parent of a child in that package. A child can carry its own label. The compiler must prove that the child's type pattern and static constraints select a strict subset of the parent's cases. Reject equal domains, cycles and unproven containment.

- A function child implements the same name and substituted signature. Type-check each body against its own bounds. A trait child supplies a complete implementation of the same trait and preserves the parent's associated bindings after substitution.
- Within one function family or trait-target pair, every overlapping pair must lie on one explicit ancestor chain. Reject unordered overlap, including an overlap with inline conformance. Treat unknown disjointness as overlap.
- At instantiation select the deepest applicable child, otherwise the root. Preserve the parent contract, including access, effects, errors and numerical policy. Bind `dyn` entries when constructing the handle. Placement and runtime profiling cannot change this selection.

### 4. Errors and cleanup

Requirements · [R10](#r10) · [R13](#r13) · [R24](#r24)

#### 4.1 Failure categories

| Condition | Required behavior |
|---|---|
| Statically invalid operation | Reject at compile time and identify the failed requirement. |
| Recoverable failure | Return `Err(e)` in `result[T, E]`. |
| Optional absence | Return `None` in `T?`. |
| Failed mandatory runtime check | Trap before invalid access or publication. Use fallible APIs for recovery. |
| Task cancellation | Drain dependent work and run cleanup under 5.1 and 5.3. |
| Device failure | Report submission and completion failures separately under 6.5 and 7.4. |
| Violation of an unsafe precondition | Safe-language guarantees no longer apply. |

Host traps and `panic(message)` abort the process without exceptions or unwinding, even in a child task or a library loaded by a foreign process (9.1.1). The freestanding trap handler cannot return. `assert(condition)` evaluates its Boolean argument once in every profile and traps if false. Removing `debug_assert` must preserve program correctness. Never rely on it to establish a safety condition.

#### 4.2 Propagation and matching

```medusa
fn read_grade(text: str) -> result[Grade, GradeError]:
    value = parse[f64](text).map_err(GradeError.Parse)?
    return Grade.try_from(value).map_err(GradeError.Range)
```

Postfix `?` evaluates once, yields `x` from `Ok(x)` or `Some(x)`, or returns `Err(e)` or `None` through normal cleanup. The enclosing return requires the same error type or the corresponding optional form. Use `map_err` to convert errors and `ok_or` to convert absence into failure.

Reject unused `result` values. `_ = expression` explicitly discards a result but cannot abandon an outstanding event (7.2). Combine distinct failure types in a tagged error enum.

#### 4.3 Failure boundaries

Apply 3.12 on every non-aborting exit. A `defer` action cannot suspend, return or propagate failure. Operations requiring a successful commit expose an explicit fallible `finish()` or `close()`. Destructors release resources without committing pending writes.

`async with` waits for asynchronous cleanup even during cancellation. A fallible cleanup requires an enclosing result with a compatible error type. If the body succeeds, a cleanup error replaces success. If the body already failed or was cancelled, preserve that outcome and report cleanup errors as secondary diagnostics.

### 5. Concurrency and memory ordering

Requirements · [R16](#r16) · [R17](#r17) · [R20](#r20) · [R33](#r33) · [R36](#r36)

#### 5.1 Tasks and scopes

Calling `async fn` evaluates arguments, acquires captures and creates a lazy `task[T]`. Awaiting the task runs it once and yields `T`. `spawn` schedules a task in the current `task_group` and returns a unique join handle. `await` consumes its task or handle. Reject a task that is never awaited, spawned, passed on or returned, because it would never run. Discard one on purpose with `_ = task`. A host `async fn main()` starts the cooperative executor. A synchronous UI entry may run the executor inside its event loop (UI.8 and UI.13). Suspension and task groups require an asynchronous context. Run blocking foreign calls outside the executor or in a bounded blocking pool.

```medusa
async fn load_pair(a: str, b: str) -> result[tuple[bytes, bytes], IoError]:
    task_group:
        first = spawn read_bytes(a)
        second = spawn read_bytes(b)
        left = (await first)?
        right = (await second)?
        return Ok((left, right))
```

A group owns every child until completion. Dropping a handle never detaches the child. Before exit, join every remaining child while its sources remain valid. Successful paths must handle or explicitly discard each fallible child result. Receiving `Err` from a child does not cancel siblings if the parent handles it locally.

When the group exits by propagation, error return or cancellation, request cancellation of unfinished children and drain the group. Preserve the initiating outcome. Report additional unhandled child failures in spawn order. Cancellation is cooperative. It takes effect when the task observes the request at a suspension point or explicit cancellation check.

Awaiting a cancelled child propagates cancellation. `await (move handle).join_status()` consumes the handle and yields `Completed(T)` or `Cancelled` for explicit handling. Cancellation has no implicit domain error conversion.

#### 5.2 Threads and parallelism

`Send` permits moving a value between threads. `Sync` permits sharing read references across threads. The compiler derives these predicates from fields, ownership and interior effects. Raw pointers, local reference counts and unverified foreign handles receive neither predicate automatically. A callable or `dyn` type has one only if it names it, as in `(fn() -> unit) + Send` or `dyn Predictor + Send`. Task migration requires `Send` for every live capture and local. Otherwise require a local executor and reject cross-thread spawn.

`parallel:` runs independent child statements and joins them at block exit. `parallel for` evaluates bounds once. Iteration order is unspecified. Require disjoint mutable regions, declared reductions or compatible atomics. Reject early `break`, cross-iteration `return` and order-dependent effects outside declared synchronization. Preserve logical order for ordered outputs. If independence cannot be established, reject explicit parallelism and leave ordinary loops sequential.

```medusa
fn scale_all[N](write data: tensor[f32, (N,)], factor: f32):
    parallel for i in 0 to N:
        data[i] *= factor
```

`reduce(total, add, 0.0)` in a loop header permits exactly one access to `total` per iteration, `total += expression`. Combine contributions under 10.1, then add the initializer once. Empty loops yield the initializer.

#### 5.3 Cancellation, transfers and buffers

| Stage | Storage and access obligations |
|---|---|
| Created | Dropping an unstarted task releases its captures and loans. |
| Queued | The runtime holds the work in its own queue. Release reservations only after confirming removal from the queue. Otherwise treat the work as submitted. |
| Submitted | A completion record retains the affected loans, allocations, staging buffers and device events. Dropping a handle or requesting cancellation cannot release them. |
| Quiescent | Establish that all accesses have stopped by completion, confirmed abort or verified device teardown. |
| Finalized | Apply required visibility operations, commit the outcome and release each retained loan once. |
| Quarantined | The device may still access the storage. Isolate it permanently and never release its loans. |

For storage reuse and loan release, completion of submitted work means finalization. A quarantined operation completes its event without finalization. A driver completion signal alone establishes at most quiescence.

Do not rely on a driver to remove submitted work or stop a running kernel. Bound the number of submissions in flight so that most cancellations reach work still in the runtime queue. After submission, wait until the work completes, the backend confirms an abort or the stop timeout below expires.

At finalization, decide once whether to publish or discard the output of a device operation or transfer. Order this commit point and the responsible task's observation of cancellation (5.1) so that exactly one occurs first when both occur. Discard the output if the operation failed or cancellation took effect before commit. Otherwise publish the successful, visible result even if a request is pending. Later cancellation cannot retract it. Task completion, collective success and UI delivery follow 5.1, 10.6 and UI.13 independently.

Effective cancellation stops new dependent submissions. Retain borrowed frames at stable addresses through quiescence. Invalidate any in-place region that a discarded operation may have written, even if all writes finished. Restore validity only after quiescence and complete reinitialization. Reject reads statically or check validity before each access. APIs promising rollback must stage writes and commit only on success.

Effective cancellation or a device fault starts the stop timeout (`device_stop_timeout`, 11.1). A kernel that runs normally has no time limit. If the timeout expires, or the driver reports that it cannot establish quiescence, disable the device context and quarantine affected storage. Neither publish outputs nor release retained loans while quarantined. Abort if isolation cannot be maintained, for example when the storage lies in a stack frame that is about to return.

Then complete the event with `DeviceError.DeviceLost`, so that waiting tasks, task groups and windows can finish. A cancelled task stays cancelled and reports the loss as a secondary diagnostic. Treat all unfinished work on that context as lost. Work still in the runtime queue never reached the device, so release its loans and report the same error. Later launches treat that device as unavailable for the rest of the process (6.5).

Quarantined storage stays unusable for the rest of the process. Check validity before each access and trap on any read or write, including reinitialization. Dropping its owner leaks the memory instead of returning it to an allocator. Ignore a completion signal that arrives later.

A driver may instead report that its device was lost, for example after a reset. Once the runtime verifies the teardown, that work is quiescent and needs no quarantine. Finalize it as failed with `DeviceLost`. Its storage follows the discard rules above, and a new context can replace the old one (UI.16). The error states whether storage was quarantined.

#### 5.4 Shared memory and channels

Safe code excludes data races. Two accesses by different agents race if they overlap, at least one writes, at least one is non-atomic and neither happens before the other. Reject overlapping atomic accesses with incompatible widths or scopes.

Happens-before is the transitive closure of program order and synchronization edges. Edges include spawn to child start, child completion to join, lock release to subsequent acquisition, send to matching receive and device dependencies under 7.3.

- Host atomics default to `seq_cst`. Device code must name an order, and so must code shared by host and device. Exclude a variant whose target lacks that order. Vulkan, for example, [does not allow `seq_cst`](https://docs.vulkan.org/spec/latest/appendices/spirvenv.html). Besides `seq_cst`, loads allow `relaxed` and `acquire`, and stores allow `relaxed` and `release`. Read-modify-write operations allow all five orders, including `acq_rel`. Compare-exchange failure requires a valid load order no stronger than the successful operation's read order.
- A release synchronizes with a compatible acquire that reads its write on the same atomic location. Relaxed access guarantees atomicity only. Sequentially consistent operations share a total order within their common scope. Switching between atomic and ordinary access requires exclusive access and synchronization.
- A channel has fixed capacity. Zero capacity requires a rendezvous. Ownership transfers when send commits. Failure or cancellation before commitment returns ownership to the sender. A closed channel drains in commit order, then yields absence. Blocking sends and receives in a task are cancellation points.

### 6. Hardware routing

Requirements · [R17](#r17) · [R18](#r18) · [R19](#r19) · [R26](#r26)

#### 6.1 Selection policy

Optimize only within the intersection of the build targets, entry policy, explicit placements, data residency and operation requirements.

| Form | Required behavior |
|---|---|
| `target=hybrid` | Permit CPU, GPU and combined plans. Use hybrid when no entry or project policy is specified. |
| `target=cpu` | Exclude GPU compute, including explicit kernel launches. |
| `target=gpu` | Require GPU execution for marked compute regions and device-eligible tensor and parallel operations. Keep orchestration and host-only services on the CPU. |
| `on cpu:`, `on gpu:` | Require the specified execution class within the region. |
| `on gpu.amd[0]:` | Require device zero in the visible AMD device list. |
| `@target(cpu)`, `@target(gpu.nvidia)` | Supply variants of one operation. For each candidate device, select the most specific legal variant. Reject equally specific matches. |
| `@no_transfer` | Forbid implicit host-device and inter-device transfers in the marked function. |
| `@math(deterministic)` | Require the fixed plan and numerical policy of 1.2.7. |
| `@priority(interactive)`, `@priority(compute)`, `@priority(background)` | Set a scheduling preference on a function under UI.13. Omission selects `compute`. |

An explicit entry policy supersedes the project default. Nested placements can only narrow the enclosing policy. Reject conflicting pins and host calls in GPU regions. Each device launch requires a compatible image. Identify a physical adapter once across all backends. Switching APIs cannot change its vendor index or imply shared memory.

Index visible devices per vendor in stable identity order unless a device map overrides it. The environment variable `MEDUSA_DEVICES` holds the map as comma-separated entries such as `gpu.nvidia[0]=llvmpipe`. The right side matches a device's stable identity or the start of its reported name. An entry that matches no device, or several, leaves that index unavailable. Record the resolved mapping. A software device such as llvmpipe or WARP has no vendor index. Use one only when the map assigns it one, as tests do (12.2.1). A device must have access to the requested address space or use a legal transfer under 2.7.

#### 6.2 Plan construction

1. Annotate operations with read and write regions, shape constraints, lifetimes, numerical requirements, failures, I/O, random streams and synchronization.
2. Build data, alias, control, failure-order and lifetime dependencies. Split regions at unknown foreign calls, host interactions, required materialization, unresolved control flow and synchronization.
3. Filter implementations under 6.1. Require compatible layout, precision, memory, capabilities and borrow permissions. Guard runtime-dependent conditions. Preserve observable failure order and prohibit speculative effects.
4. Evaluate fusion, tiling, batching, layout conversion and residency across calls. Preserve required rounding points and logical random streams. Reuse storage only after the old value and conflicting loans expire.
5. Compare schedules across the region, retaining alternatives with distinct residency, peak memory or queue dependencies. Use dynamic programming on chains and bounded search on branches. At joins, reconcile data versions or emit a guarded merge.
6. Emit code, guards, transfers, completion events and release points. Verify each schedule against the dependency graph. Retain a legal baseline during optimization. Reject an unverifiable schedule.

#### 6.3 Costs, guards and ties

Minimize estimated end-to-end latency by default. Estimate compute time as `max(work / throughput, memory_bytes / bandwidth)` using effective rates. Estimate each transfer as `setup + bytes / link_bandwidth`. Include launch, dispatch, staging, synchronization, allocation and conversion. Schedule by data and resource availability. Use the critical path to account for overlap. Peak storage includes live inputs, outputs, staging and scratch.

Throughput mode minimizes steady-state batch interval under a memory cap. Memory mode minimizes peak storage. Energy mode requires measured energy profiles. Break ties by fewer transfers, lower peak memory, CPU for host input, then stable target identifier.

Profiles are explicit build inputs keyed by compiler, hardware, driver, operation, numerical mode, layout and shape bucket. Use conservative estimates for missing data. Profiles affect cost only. Runtime guards may test device features, shape, alignment, residency and free memory. Confirm actual reservations before dispatch.

#### 6.4 Worked placement example

```medusa
fn energy[N](samples: tensor[f32, (N,)]) -> f32:
    return sum(samples * samples)
```

Synthetic cost for `energy` with a host scalar result is `fixed + N * per_element` microseconds. Compare only rows with matching input residency.

| Candidate | Fixed cost | Cost per element | At 1,000 | At 100,000 |
|---|---:|---:|---:|---:|
| CPU | 2 | 0.004 | 6 | 402 |
| GPU including input and return transfers | 42 | 0.0015 | 43.5 | 192 |
| GPU with input already resident | 12 | 0.0005 | 12.5 | 62 |

CPU wins the host-input tie at 16,000 elements by avoiding transfers. For device-resident input, charge readback to the CPU plan.

```text
region energy.0    mode hybrid    math standard
inputs             samples f32[N] host
guard              N > 16000 and gpu_eligible and scratch_reserved
true               upload -> square_and_reduce -> copy_to_host -> await_event -> read
false              cpu_reduce
release            CPU samples after last read, GPU loans and scratch at finalization
```

#### 6.5 Fallback and failure

Reject a region with no legal baseline at build time or during session compilation (8.5). If a guard or reservation fails before observable work starts, select another verified plan when available. Never silently replay partially executed work. Drain outstanding operations and invalidate affected outputs under 5.3.

Report `DeviceError.TargetUnavailable` for an unavailable required target and `DeviceError.DeviceLost` when a device is lost or its work cannot be stopped (5.3). Preserve distinct allocation, shape and execution failures. A fallible interface returns its declared error. An infallible operation traps at the first affected synchronization boundary, before any dependent result or effect becomes observable.

`medusa inspect --execution-plan` reports selected regions, rejected alternatives and reasons, guards, transfer sizes, estimated times and synchronization. `--memory-plan` reports allocations, aliases, peak storage and last-use events. Runtime traces may record actual selections and timings without changing the plan.

#### 6.6 Just-in-time specialization

`@jit` marks a function eligible for runtime specialization. For packaged functions, require an AOT baseline covering the supported input domain. For source evaluated under 8.5, the checked interpreter supplies the baseline. With JIT disabled, execute that baseline. With JIT enabled, the host may compile a faster variant from retained typed intermediate representation (IR) before a call or for later calls.

```medusa
@jit
fn squared_norm[N](x: tensor[f32, (N,)]) -> f32:
    return sum(x * x)
```

Static checking fixes overloads, trait implementations, permitted targets, effects and numerical contracts. The JIT may specialize dimensions, strides, alignment and target features within those limits. Reapply 6.2, including checks on transfers, bounds, aliasing and synchronization. Never change a binding's type, weaken a pin or reselect a trait implementation using performance data.

Key each variant by typed IR digest, compiler and backend versions, target capabilities, interface and policy hashes, and all specialization assumptions. Check guards on every use. On a miss, compile within the configured budget or use the baseline. On failure or budget exhaustion use the baseline. Apply 6.5 if none is available. Retain code while calls or device submissions reference it.

Deterministic calls use their fixed baseline. A cache hit cannot alter a deterministic schedule. Execution reports distinguish baseline, specialized and fallback calls and record guard outcomes and compile time.

### 7. Kernels and shaders

Requirements · [R06](#r06) · [R17](#r17) · [R20](#r20) · [R21](#r21) · [R33](#r33)

#### 7.1 Shared device subset

Device code permits supported fixed-width numbers, Booleans, fixed-layout records, device views, bounded scratch storage, structured control flow and statically resolved calls. Specialize generics before launch. Reject OS calls, arbitrary allocation, unbounded recursion, blocking locks, runtime reflection, unresolved dynamic dispatch, host references and suspension. Report the call path from the entry to the offending operation. Data-dependent loops must preserve barrier convergence.

#### 7.2 Compute entry points

```medusa
@kernel(workgroup=(256, 1, 1))
fn scale_kernel[N](write x: tensor[f32, (N,)], factor: f32):
    i = global_id(0)
    if i < N:
        x[i] *= factor

async fn scale_device[N](write x: tensor[f32, (N,)], factor: f32) -> result[unit, DeviceError]:
    event = launch scale_kernel(x, factor) on gpu grid=(ceil_div(N, 256), 1, 1)?
    (await event)?
    return Ok(())
```

A kernel returns `unit`. `launch` evaluates arguments once and returns `result[event[unit], DeviceError]`. The first `?` propagates submission failure. `await event` consumes the event and yields `result[unit, DeviceError]` for completion. Retain launch loans through finalization under 5.3. Reject unused events on successful paths. Drain them on failure and cancellation.

Grid dimensions count workgroups. Validate positive workgroup dimensions, target limits and index products before submission. A zero grid dimension yields an already completed event without invoking the kernel. For each axis, `global_id = group_id * group_size + local_id`, starting at zero. Workgroup order is unspecified.

A Vulkan or Direct3D 12 device may accept only 65,535 groups per axis. Query the actual limit, since some Vulkan drivers and newer Direct3D 12 drivers [allow a larger one-dimensional dispatch](https://microsoft.github.io/DirectX-Specs/d3d/D3D12IncreasedDispatchDimension.html). At 65,535 groups `scale_device` handles at most 16,776,960 elements. A larger launch returns `Err` before submission. Split it or use more axes.

A Direct3D 12 compute variant lowers `@kernel` to a DXIL compute shader. Map `workgroup` to `numthreads`, `grid` to [Dispatch](https://learn.microsoft.com/en-us/windows/win32/api/d3d12/nf-d3d12-id3d12graphicscommandlist-dispatch) counts and `global_id` to the corresponding [SV_DispatchThreadID](https://learn.microsoft.com/en-us/windows/win32/direct3dhlsl/sv-dispatchthreadid) component. Derive a binding map from the parameters. Check 7.7 resource and capability requirements. Translate completion events to queue fences. A fence alone cannot replace a required resource barrier.

A Vulkan compute variant lowers `@kernel` to a SPIR-V compute shader. Map `workgroup` to the local size, `grid` to [vkCmdDispatch](https://docs.vulkan.org/spec/latest/chapters/dispatch.html) counts and `global_id` to `GlobalInvocationId`. Derive the binding map, check capabilities and signal completion under the same rules.

A `write` parameter reserves an exclusive region for the dispatch. Prove disjoint access across invocations or require synchronization, atomics or reductions. Here `i < N` guards the final partial group. Unchecked foreign launches require an unsafe boundary.

#### 7.3 Memory, synchronization and hazards

Invocation-local values are private. `workgroup_array[T, N]()` reserves uninitialized scratch shared by one workgroup. Prove initialization and visibility before reads. `barrier(workgroup)` synchronizes participating invocations with acquire-release ordering for workgroup storage. All group members, including lanes outside the logical input extent, must reach the same dynamic barrier sequence. Reject divergent barriers and early returns that bypass them.

Subgroup operations must satisfy target lane, mask and width constraints.

Atomics specify subgroup, workgroup, device or system scope. Require target support for the type, order, scope and participants. Shared physical memory alone provides no system coherence. A fence orders access without rendezvous. Device-wide phase boundaries require separate dispatches and an event with a visibility transition.

Ordered queues preserve submission order. Establish memory dependencies for conflicting uses, including explicit event edges across queues. Emit release, transfer, acquire and cache maintenance operations as required by the mapping. Retain DMA source and destination loans through finalization (5.3). Host reads of device writes require completion, visibility and successful publication. Apply 5.4 to overlapping CPU and GPU accesses.

#### 7.4 Device diagnostics

Prove safety statically, validate before dispatch without changing observable behavior or check on the device. On failure suppress the invalid operation, retain barrier convergence and record the operation, source span and logical index. In deterministic mode report the lowest failing logical index within the operation. Reject a candidate if no safe check is possible. A device fault prevents dependent work from publishing results. Apply 5.3 and 6.5 at completion.

#### 7.5 Graphics

```medusa
record VertexOut:
    @builtin(position)
    position: vec[f32, 4]
    @location(0)
    color: vec[f32, 3]

@vertex
fn vertex_main(@location(0) position: vec[f32, 3], @location(1) color: vec[f32, 3]) -> VertexOut:
    return VertexOut(vec[f32, 4](position, 1.0), color)

@fragment
fn fragment_main(@location(0) color: vec[f32, 3]) -> vec[f32, 4]:
    return vec[f32, 4](color, 1.0)
```

Link each stage input to its immediate producer by location, type, rate (vertex, patch or primitive) and applicable interpolation qualifiers. Match built-ins by role. The final pre-raster stage must emit one clip-space position per rasterized vertex. A single unannotated fragment result writes color location zero. Integer and per-primitive varyings require flat interpolation. Floating per-vertex varyings default to perspective-correct interpolation.

All backends share one convention. In clip space x points right, y points up and depth runs from 0 at the near plane to 1 at the far plane. Framebuffer and texture coordinates start at the top left with y pointing down. Front faces wind counterclockwise as displayed unless the pipeline descriptor selects clockwise. Culling is off by default.

Derivatives and implicit-derivative sampling require converged fragment execution. Only fragment code may `discard`. The pipeline descriptor specifies topology, depth, blending, multisampling and resource transitions. Compute-to-graphics transfers require compatible shared storage or a planned copy, with synchronization and visibility under 7.3.

#### 7.6 Shader stages

Select one pre-raster path. In the primitive path, run vertex shading, the optional tessellation pair and optional geometry shading in order. In the mesh path, run optional task shading followed by mesh shading. Reject mixed paths. Either path may feed `@fragment` after rasterization.

| Medusa entry | Direct3D 12 stage | Contract |
|---|---|---|
| `@vertex` | Vertex | Transform one input vertex. |
| `@tess_control` | Hull | Produce output control points, patch constants and tessellation levels. |
| `@tess_eval` | Domain | Evaluate one vertex at the coordinates supplied by the fixed-function tessellator. |
| `@geometry` | Geometry | Consume one primitive and emit zero or more primitives within the declared vertex limit. |
| `@task` | Amplification | Dispatch mesh workgroups with a compatible payload. |
| `@mesh` | Mesh | Emit indexed primitives and vertices within declared workgroup output limits. |
| `@fragment` | Pixel | Evaluate covered samples and write declared color or depth outputs. |

Tessellation requires patch input and both programmable stages. Validate control-point counts, patch data and domain. Match geometry input topology to the preceding primitive output. Check task payload layout, workgroup size, emitted counts and mesh indices. Reject unsupported stages and incompatible interfaces before pipeline creation. Apply 7.4 to dynamic bound violations.

#### 7.7 Graphics backends

`@binding(group, slot)` identifies a logical resource across stages. `targets.graphics` lists graphics backends in preference order. Select the first compatible packaged variant unless the caller requests one explicitly. A required backend cannot fall back. Report `DeviceError.TargetUnavailable` if no permitted variant qualifies. Keep each pipeline and its resources bound to one backend and device. Compute placement remains governed by 6.1, and `gpu_backends` selects the APIs for compute kernels (11.1). UI.8 governs renderer selection for windows, including software rendering.

| Backend | Linkage |
|---|---|
| `vulkan` | Map `@binding(group, slot)` to descriptor set and binding. Validate the [pipeline layout](https://docs.vulkan.org/spec/latest/chapters/pipelines.html), enabled features and limits. Use a negative viewport height so that y points up in clip space (7.5). Mesh pipelines require `VK_EXT_mesh_shader` and the features for the stages used. |
| `directx12` | Map locations to shader semantics and bindings to typed register ranges in the group's register space. A mesh stage links to the fragment stage by semantic name. Between other stages, give each location and each built-in that the producer writes the same signature register in both. Declare those the consumer skips as unused. Place these built-ins after the highest location of either stage and built-ins that only the consumer reads last. Validate the root signature, resource states and Shader Model 6.0 or higher. [Mesh pipelines](https://microsoft.github.io/DirectX-Specs/d3d/MeshShader.html) require Shader Model 6.5 or higher and device mesh shader support. |

Emit the binding map with each variant. Reject overlapping register ranges and conflicting declarations of one logical binding. Validate resource type, access, offsets, strides, alignment and array counts against the host manifest. Lay out uniform records by std140 rules and storage records by std430 rules on every backend, with matrices in column-major order. Uniforms are read-only. Storage images declare format and access.

`shader` mode follows the [Vulkan precision rules](https://docs.vulkan.org/spec/latest/appendices/spirvenv.html) or the [Direct3D floating-point rules](https://learn.microsoft.com/en-us/windows/win32/direct3d11/floating-point-rules). Strict operations need more than either guarantees, both under `@math(strict)` and in `standard` compute code. A Vulkan variant must then enable round-to-even, subnormal preservation and signed-zero, infinity and NaN preservation for each floating width it uses. In `standard` compute code it may flush subnormals instead. Show that in the execution plan. A Direct3D 12 variant must use Shader Model 6.2 or higher with subnormal preservation. That API permits truncation, so also require a device and driver that pass a round-to-even check. Both must lower `/`, `sqrt` and `fma` to correctly rounded sequences where the API offers less. Exclude a variant that cannot comply (6.2).

### 8. Modules and compile-time code

Requirements · [R22](#r22) · [R23](#r23) · [R38](#r38) · [R39](#r39)

#### 8.1 Packages, imports and visibility

Each `.med` file under `src/` defines a module. Resolve `src/models/linear.med` as `models.linear`. Prefix external imports with the package name. Compare paths case-sensitively and reject case-fold collisions. A package may contain both `src/main.med` for an executable and `src/lib.med` for library exports.

```medusa
import std.math as math
from std.ml import Linear, Adam
public from models.linear import Regressor
```

Imports bind names locally. Without `as`, an import binds the last component of its path, so `import std.math` binds `math`. A package root such as `std` is visible only in import paths and does not conflict with the prelude function `std`. Reject `import std` alone. A public import re-exports accessible declarations. Reject wildcards, duplicate bindings and package dependency cycles. Collect declarations before checking mutually recursive functions. Reject cyclic constant evaluation and recursive layouts without indirection. Modules cannot execute initialization statements. Initialize runtime services from `main` or from the start function of an exported library (9.1.1).

Hosted `main` takes no runtime arguments. For synchronous or asynchronous entry, `unit` and `Ok(())` exit with status zero. An `i32` result supplies the exit status and must lie in 0 to 255, because Linux keeps only the low 8 bits. Reject a known value outside that range. Report a dynamic one to standard error and exit with 255. A trap ends the process with `SIGABRT` on Linux and a fail-fast status on Windows. For `result[unit, E]` require printable `E`, print an unhandled `Err` to standard error and exit with 1.

#### 8.2 Compile-time operations and reflection

`comptime fn` requires compile-time inputs and outputs. `comptime expression` forces evaluation during compilation. Permit checked arithmetic, aggregates, bounded loops, type queries and pure calls. Reject ambient file, network or clock access, runtime pointers, mutable globals, device launches and unbounded recursion. Hash manifest-declared resources as build inputs. Report the evaluation stack on exceeding published limits.

`@reflect` emits a versioned descriptor of exposed names, type IDs, permitted constructors and public fields. Persistent schemas need an explicit ID. Reflection grants neither private access nor mutation rights. Built-in derivation supports equality, hashing, display and serialization when all members qualify. User-defined derivation follows 8.4.

#### 8.3 Attributes and documentation

Attributes apply to the next declaration, field or parameter. Compiler attributes include `@link` (9.1), `@test` and `@bench` (11.2.3). Resolve compiler attributes and imported procedural macros before rejecting unknown attributes. Express capability requirements through variants or explicit features. Target filtering cannot silently remove public declarations. Generate API documentation from the interface metadata in 11.4. Compile documentation tests in isolated example modules.

#### 8.4 Procedural macros

A procedural macro is a host compile-time function marked `@proc_macro`. It accepts an owned `syntax.Item` and read-only `syntax.Args`, and returns `result[list[syntax.Item], syntax.Error]`. Import the macro by name and invoke it as a declaration attribute. The returned sequence replaces the annotated declaration. An empty sequence removes it.

```medusa
import std.syntax as syntax

@proc_macro
public comptime fn traced(owned item: syntax.Item, args: syntax.Args) -> result[list[syntax.Item], syntax.Error]:
    return syntax.instrument_calls(move item, args)
```

`std.syntax` exposes declaration, statement and expression nodes, source spans, traversal, construction and replacement. `syntax.instrument_calls` inserts a trace operation before each original call in the annotated function. Preserve argument evaluation order and evaluate each argument once. Reject a non-function input. Generated effects participate in normal checking. Reject `@traced` when the function contract forbids tracing.

1. Compile macro providers before users. Reject cyclic expansion dependencies. Load only explicitly authorized providers under 11.3.
2. Expand outer attributes first, in source order. Remove the invoking attribute before passing the item. Resolve generated names at the definition site unless explicitly bound to caller syntax. Preserve source spans and isolate fresh identifiers.
3. Enforce 8.2 and declared limits on steps, expansion depth and output size. Cache by provider digest, input syntax, edition, target configuration and declared resources. Reject an invalid result with its expansion trace.
4. Resolve and check expanded declarations, including visibility, specialization, ownership, effects and device eligibility. A macro cannot emit trusted IR or grant itself additional permissions.

#### 8.5 Runtime source evaluation

`std.eval` provides typed host sessions for scripts and notebooks. `session.eval[T](source)` evaluates one expression and returns `result[T, EvalError]`. `session.define(source)` compiles a module fragment and returns `result[unit, EvalError]`. An accepted fragment adds declarations to the session. Recheck OOP.15–OOP.16 against the session graph. Reject duplicate definitions or any change to an existing resolution. Publish no declarations on failure.

```medusa
import std.eval as eval

fn calculate() -> result[i64, eval.EvalError]:
    session = eval.Session()
    session.define("fn square(x: i64) -> i64 = x * x")?
    return session.eval[i64]("square(7)")
```

With `source_eval` enabled, `calculate()` returns `Ok(49)`. Parse source under the session edition, require the requested result type and run the normal type, access, lifetime and effect checks before execution. Name resolution sees only the session, a pure prelude and explicitly supplied bindings. Inputs and results must be owned or copyable values with compatible type identities. Reject references into caller or session storage.

Execute checked code in the host evaluator or, when enabled, compile the checked fragment under 6.6 with the evaluator as baseline. Sessions cannot run build macros, load dependencies, call foreign code, enter `unsafe` blocks or acquire undeclared effects. Return diagnostics for parse, type, policy and resource-limit failures. Ordinary traps retain 4.1 semantics. Isolate untrusted evaluation in a separate resource-limited process. Evaluation and compilation never run inside a device kernel.

### 9. Interoperability

Requirements · [R24](#r24) · [R37](#r37)

#### 9.1 Native boundary

```medusa
@link(library="example", symbol="c_length")
extern "C" fn c_length(data: ptr[u8], count: usize) -> usize
```

Each foreign declaration requires an ABI, symbol, calling convention and contracts for ownership, nullability, extent, aliasing, thread affinity and failure. The ABI string sets the calling convention. `@link` names the library and symbol. The symbol defaults to the function name. The library `example` means `libexample.so` on Linux and the import library of `example.dll` on Windows. Omit `library` when the host process supplies the symbol. State borrows and effects in `where` lines (3.2.1) and the remaining contracts in the documentation block. Treat every `ptr[T]` as nullable. The example gives the signature only. For `c_length` the wrapper must establish that `data` permits reading `count` bytes through the call.

Use the C type names from `std.ffi` in foreign signatures, because C types vary between targets. Medusa `int` is 64-bit, while C `int` is 32-bit. Warn on `int` in an `extern "C"` signature.

| `std.ffi` name | Linux | Windows |
|---|---|---|
| `c_char` | `i8` | `i8` |
| `c_int`, `c_uint` | `i32`, `u32` | `i32`, `u32` |
| `c_long`, `c_ulong` | `i64`, `u64` | `i32`, `u32` |
| `c_longlong`, `c_ulonglong` | `i64`, `u64` | `i64`, `u64` |
| `c_size` | `usize` | `usize` |
| `c_wchar` | `i32` | `u16` |

Pass ABI scalars, raw pointers, verified `@repr(C)` values and opaque handles directly. Represent slices and UTF-8 text by pointer and byte or element count with explicit units. Check lengths before size calculations. Validate tags, payloads and text before constructing safe values. Reject native strings, generic signatures, trait tables and unwinding across the boundary.

The allocating side supplies the matching destructor. C callbacks require a context pointer and status code. Retained callbacks require owned registration and draining before release. Call foreign functions under 3.11. Rust and C++ integrations use C-compatible shims. Native Medusa ABI stability across compiler versions is unspecified.

##### 9.1.1 Exported functions

```medusa
public extern "C" fn each_index(count: i32, callback: extern "C" fn(ptr[u8], i32) -> i32, context: ptr[u8]) -> i32:
    for i in 0 to count:
        unsafe:
            status = callback(context, i)
            if status != 0:
                return status
    return 0
```

An `extern "C"` function with a body is a definition that C can call. `public` adds its symbol to the library interface. Restrict its signature to the types in 9.1. `extern "C" fn(...) -> T` is the type of a C function pointer. Calling one is unsafe (3.11).

The `library` setting in 11.1 builds `src/lib.med` as a shared or static library with a generated C header. The header also declares a start and a stop function, prefixed with the package name. The host calls start before any function that uses Host services and stop after the last such call. Stopping cancels and drains outstanding work under 5.1 and 5.3. Both return a status code.

A trap inside a library aborts the host process (4.1). Report expected failures through status codes or `Err`.

#### 9.2 Python and array exchange

The optional `medusa.python` host bridge owns opaque Python handles. Acquire required interpreter access before use. Translate Python exceptions into bridge errors and a returned `Err` into a Python exception. A trap still aborts the Python process, so exported functions should return `result` for invalid external input. Python calls delimit scheduling regions. Release interpreter access during native work only while the operation is independent of Python state.

`@python.export` exposes a `public` function to Python when the package is built with `library = "python"` (11.1). Importing the module starts its Host services. Interpreter shutdown stops them.

```medusa
import medusa.python as python

@python.export
public fn average_loss(losses: tensor[f32, (?,)]) -> result[f32, StatsError]:
    return try_mean(losses)
```

An empty array raises a Python exception because `try_mean` returns `Err`.

For zero-copy exchange, verify element type, shape, device, extents, strides, alignment, permissions, lifetime and stream dependencies. Prevent conflicting writes throughout a read loan. Mutable imports require exclusivity. If only a synchronized snapshot is safe, require an explicit copy. Otherwise reject the import.

A versioned DLPack adapter consumes a transfer capsule once. Retain the exporter's storage and release callback until the final access completes. Invoke the callback exactly once. No implicit execution of foreign callbacks on devices.

#### 9.3 Model exchange

Optional SafeTensors and ONNX adapters declare supported versions, types and operators. Validate dimensions, byte ranges, allocation limits and operator semantics before execution. Report unsupported nodes and reasons. A host bridge must be an explicit dependency. Treat tensor bytes solely as data.

### 10. Standard library and machine learning

Requirements · [R05](#r05) · [R06](#r06) · [R25](#r25) · [R26](#r26) · [R27](#r27) · [R28](#r28) · [R29](#r29) · [R40](#r40)

#### 10.1 Reductions and statistics

`len` returns `int`. Count outer collection elements, text scalars (1.11) or the first tensor dimension. Reject `len` on a rank-zero tensor. `numel` returns the checked dimension product, including 1 for shape `()`.

Reduce all axes by default. `axis` accepts an integer or nonempty tuple of integers. Add rank once to negative axes, then reject duplicates and out-of-range values. `keepdims=True` replaces reduced sizes with 1. Otherwise remove the axes and return a scalar when none remain.

| Input | Default `sum` accumulator and result | Mean, median, variance and standard deviation |
|---|---|---|
| Signed or unsigned integer through 64 bits | Checked `i64` or `u64` respectively | `f64` |
| `i128` or `u128` | Checked input type | Require explicit accumulator and conversion mode |
| `f8e4m3fn`, `f8e5m2`, `f16` or `bf16` | `f32` | `f32` |
| `f32` or `f64` | Input type | Input type |
| Refinement | Base-type rules | Base-type rules |

Convert reduction operands to the selected accumulator under 1.2.5 before arithmetic. `accum=f64` permits wider floating accumulation. Narrowing requires explicit conversion. For `mean` and `variance`, divide by the exact integer divisor and round the quotient once, so that a large count never traps. `min` and `max` retain element type. Tensor results preserve declared placement. Host scalar reads require visibility under 7.3.

| Operation | Semantics per output |
|---|---|
| `sum` | Add all values. Empty sum is zero. |
| `mean` | Divide the sum by count. |
| `median` | Select the ordered middle value or average the middle pair in the result format. |
| `variance` | Sum squared deviations from the mean and divide by `count - ddof`. Default `ddof=0`. Sample variance uses `ddof=1`. |
| `std` | Square root of variance with the same `ddof`. |
| `min`, `max` | On a zero tie select negative zero for minimum and positive zero for maximum, if present. |

By default, propagate any NaN. `nan_policy=omit` removes NaNs before counting. Except for `sum`, require a nonempty reduction. Variance and standard deviation require integer `0 <= ddof < count`. Reject known invalid ordinary calls, trap on dynamic failure and return a `StatsError` in the `Err` variant of fallible forms such as `try_mean`.

In `strict` and `deterministic` modes, visit selected axes in logical row-major order regardless of argument order or layout. Combine adjacent pairs at each level, carrying an unpaired final element forward. Preserve every required rounding and overflow check. Apply the same tree to dot products.

#### 10.2 Library boundaries

| Distribution | Contents |
|---|---|
| Core | Arithmetic, options, results, iteration, fixed collections, borrowing, views, type queries and the C type names in `std.ffi` |
| Compiler | `std.syntax` for procedural macro input, output, transformations and diagnostics |
| Host | Allocation, text, collections, sorting, math, SIMD, time, processes, I/O, synchronization, serialization, tests, diagnostics and `std.eval` |
| Scientific | `std.tensor`, `std.stats`, `std.data`, `std.random`, `std.linalg` |
| ML | `std.grad`, `std.ml`, `std.distributed`, datasets, batching, models, optimizers, losses, metrics and checkpoints |
| Device | `std.compute`, `std.graphics`, discovery, events, resource descriptors and profiling |
| User interfaces | Native windows, widgets, drawing, scenes, plots, node graphs and accessibility (UI.1) |
| Optional | Database and format connectors, Python, model exchange and vendor libraries |

Load scientific and ML modules on demand. Unrelated programs require no interpreter, device driver or differentiation runtime.

#### 10.3 Arrays, tables and random streams

**Tensors.** Constructors include `zeros`, `ones`, `full`, `from_list` and seeded sampling. Arithmetic is elementwise unless specified as a reduction or contraction. Scalars broadcast as rank zero. For `@`, first resolve a common element type (1.2.6), then multiply and accumulate in its sum accumulator (10.1). The result uses that accumulator type. Narrow explicitly.

**Dataframes.** Columns have names, types, nullability and equal length. Validate input schemas. Filtering preserves order. Sorting preserves equal-key order. Grouping follows first-seen key order. Join duplicate keys in left-row then right-row order. Missing keys match only by request. Push filters and projections into readers only when error order is preserved. Retaining a streamed batch beyond its loan requires ownership or a copy.

**Random streams.** Require an explicit seed or stream. Bind each logical random operation to a 32-bit stream ID. Reserve split IDs in declaration order. Fusion, kernel partitioning and worker scheduling must produce identical draws for the same logical indices.

Use `Philox4x32-10`, stream layout version 1, with a 64-bit seed as key. For zero-based draw `j` within an epoch and stream, let `block = j // 4`. The four counter words are the low and high 32 bits of `block`, the 32-bit epoch and the stream ID. Select lane `j % 4`. A uniform `f32` sample uses the upper 24 bits multiplied by 2⁻²⁴. Reject counter reuse from overflow. Save the generator version, key, stream IDs, epoch and next draw positions in checkpoints.

##### 10.3.1 Scaled FP8 conversion

`std.tensor.quantize[T](x, scale=s, saturate=flag)` accepts an `f32` scalar or tensor and returns FP8 elements of format `T` with the same shape. Require a finite positive `f32` scalar scale. Reject known invalid scales and trap on dynamic violations.

Divide each input by `s` in `f32`, then round to the destination precision including subnormals, nearest with ties to even. For a rounded magnitude above the finite limit or an infinite input, `True` clamps to the signed finite limit. `False` produces NaN for `f8e4m3fn` or signed infinity for `f8e5m2`. Preserve the sign of zero. NaN inputs yield NaN.

`dequantize(q, scale=s)` widens each element and multiplies by `s` in `f32`. Keep the scale with the encoded data across transfers and checkpoints. Plain arithmetic on `q` uses its unscaled values.

```medusa
from std.tensor import quantize, dequantize

fn round_trip(x: f32) -> f32:
    q = quantize[f8e4m3fn](x, scale=0.5, saturate=True)
    return dequantize(q, scale=0.5)
```

#### 10.4 Automatic differentiation

`value_and_grad(loss, params, batch)` returns the scalar loss and gradients matching the trainable structure of `params`. `grad` uses reverse mode for a scalar output. `vjp` takes an output cotangent. `jvp` takes an input tangent.

- Differentiate the executed path. Integer labels and Boolean masks are nondifferentiable. Independent floating parameters receive zero. ReLU uses zero derivative at zero.
- Accumulate FP8 operand gradients in `f32`. FP8 quantization and narrowing on an active path require an explicit derivative or `stop_gradient`.
- Sum broadcast gradients over expanded axes. Accumulate repeated uses in a stable order under strict arithmetic.
- Reject unsupported active operations unless a checked custom derivative supplies the missing rule or `stop_gradient` removes the dependency. Custom derivatives declare shapes, types, device, access and effects.
- Protect saved values until backward completion. Require explicit snapshots for conflicting writes. Recompute only reproducible regions with the same random streams.

For the loss `mean(r * r)` with `r = w * x + b - y`, the slope gradient is `2 * mean(r * x)` and the bias gradient is `2 * mean(r)`. Appendix B.2 supplies the reference updates.

#### 10.5 Training and evaluation

A training step clears or explicitly accumulates gradients, computes loss, completes backward propagation and updates parameters exclusively. Validate shapes and finite-gradient policy before commit. A transactional optimizer publishes all updated parameters or none. Mixed precision requires explicit compute, accumulator and storage formats. Dynamic loss scaling skips nonfinite updates and records scale changes.

An explicit evaluation scope disables gradient recording and training-only stochastic updates. Read access alone does not activate evaluation. Split datasets before fitting preprocessing statistics. Specify batch order, partial-batch policy, shuffle stream and evaluation aggregation.

A resumable checkpoint contains schema, model, optimizer, preprocessing, step, dtype and random state. Validate all required state before replacing a live model. Reject incompatible schemas and incomplete restores.

#### 10.6 Distributed training

`std.distributed` groups workers across processes, devices and machines. A group fixes an ordered rank set, a membership generation, a transport and a timeout. A rank identifies one worker within the group. Each worker binds its local devices under 6.1. Explicit collectives transfer data between ranks. Hardware placement alone never initiates network communication.

| Collective | Result |
|---|---|
| `broadcast` | Every rank receives the designated root's value. |
| `all_reduce` | Every rank receives the elementwise reduction of all inputs. |
| `all_gather` | Each rank receives all contributions concatenated in rank order along the selected axis. |
| `reduce_scatter` | Reduce corresponding elements, then distribute disjoint slices in rank order. |
| `barrier` | Complete after every rank reaches the same sequence position. |

Collectives are asynchronous and return a task with a `result[T, DistributedError]` completion. Each call takes the next sequence number of its group before it returns the task. Numbers therefore follow call order, not the order in which tasks start. The call needs exclusive access to the group for that step only, so concurrent tasks cannot interleave calls on one group. Give each such task its own group.

Match calls by group, generation and sequence. Agree on operation, root, reduction, dtype, compatible shapes, partition map and the optional `name` argument before transferring payloads. Reject mismatches. Hold input and output loans through transport and device finalization (5.3). Independent groups have separate sequence spaces.

```medusa
import std.distributed as dist

async fn sum_gradients[N](write group: dist.Group, local: tensor[f32, (N,)]) -> result[tensor[f32, (N,)], dist.DistributedError]:
    return await group.all_reduce(local, op=dist.Sum)
```

`all_reduce` reads `local` and returns a separate tensor. Every rank must call the collectives of a group in the same order. Several may be in flight at once. Submit them to the transport in sequence order, first starting any earlier one that has not started. Reject a collective whose task is neither awaited nor spawned. Dropping an unstarted one cancels it and fails the group.

For synchronous data parallelism, start from identical parameters and optimizer state. Each rank computes a **sum** of per-example gradients and its valid sample count. Sum both across ranks, then divide by the total count once under 10.1. A rank with no samples contributes zero to both sums. Reject a zero global count. A nonfinite update on any rank causes every rank to skip the step and apply the same loss-scale decision. Compute replicated updates in `strict` or `deterministic` mode, because `standard` reductions may differ between ranks. With sharded parameters, validate the partition map and reduce gradients to their owning ranks.

In every mode, one `all_reduce` returns identical bits to all ranks. In `strict` and `deterministic` modes, apply the 10.1 tree to the rank contributions in ascending rank order. Deterministic execution fixes membership, partitioning, order and random streams. Floating collectives use the declared accumulator. FP8 transport requires an explicit format and scale per contribution. Decode to `f32` with each sender's scale before summation.

A collective mismatch, timeout, cancelled collective or lost rank fails the group. Return `DistributedError` to waiting peers. Local task cancellation follows 5.1. Cancel dependent work, drain outstanding transfers and invalidate incomplete outputs. A failed generation cannot start another step. Publish a checkpoint only after every shard is durable and the coordinator commits one manifest. Include membership, shard hashes, step and 10.5 state. Restart from a committed checkpoint with a new generation. Reject incompatible state or reshape shards through an explicit redistribution plan.

### User interfaces

Requirements · [R30](#r30) · [R31](#r31) · [R32](#r32) · [R33](#r33) · [R40](#r40)

#### UI.1 Architecture

`std.ui` provides native, declarative Host interfaces. A render call produces an owned description. The runtime retains mounted components, layout, focus and rendering resources across frames. Link only reachable UI services. A program without a UI dependency requires no window system or UI event loop.

| Module | Responsibility |
|---|---|
| `std.ui` | Applications, views, widgets, layout, themes, events, background jobs and animation |
| `std.window` | Displays, windows, input, surfaces and lifecycle |
| `std.graphics` | Devices, pipelines, textures, submissions and synchronization |
| `std.graphics.draw2d`, `std.graphics.scene3d` | Paths, text, images, cameras, meshes and materials |
| `std.plot` | Axes, series, charts and interaction |
| `std.ui.nodes` | Visual graphs, typed ports and execution plans |
| `std.ui.accessibility` | Semantic nodes, focus and platform actions |

A frame dispatches queued events, commits state changes, updates affected views, resolves layout and accessibility, records drawing commands and presents completed output. Dispatch and state commits run on the window's owner thread. Publish a consistent tree before dispatching another event.

#### UI.2 Declarative hierarchy

Use 1.21 for applications, windows and containers. `App` accepts windows. `Window` accepts one root. `Row`, `Column`, `Stack` and `Grid` accept ordered children. Leaf constructors produce views. A child may also be a component implementing `Widget`. The parent takes ownership of each installed child. Reject invalid child types and statically invalid counts. Check dynamic counts before committing the tree.

The following single-file program displays a counter.

```medusa
from std.ui import App, Window, Widget, View, Column, Row, Text, Button

record CounterState:
    count: i64 = 0

component Counter implements Widget:
    @state
    state: CounterState = CounterState()

    write fn increment():
        self.state.count += 1

    write fn decrement():
        self.state.count -= 1

    write fn reset():
        self.state.count = 0

    public read fn render() -> View:
        return Column(spacing=16, padding=24):
            Text($"Count: {self.state.count}", size=32)
            Row(spacing=8):
                Button("-", on_click=self.decrement)
                Button("Reset", on_click=self.reset)
                Button("+", on_click=self.increment)

fn main():
    App():
        Window(title="Counter", width=400, height=300):
            Counter()
```

Clicking `+` twice, `-` once and `Reset` displays 1, 2, 1 and 0. Each click changes the same mounted record. Updating the text preserves the three buttons and their focus.

#### UI.3 Components, state and identity

`Widget` requires `read fn render() -> View`. Store persistent application state in records under OOP.2. Render may read tracked inputs and construct descriptions. Prohibit state mutation, I/O, suspension and device submission during render. Returned descriptions must own their data or hold valid shared resources. A render loan ends before event dispatch.

Match children within a parent by type and key, or by type and call site when unkeyed. A call site inside a loop also uses its iteration index. Adding or removing a conditional child therefore leaves its siblings mounted. Set a key with a `key(value):` block around one child. Keys must be stable, hashable values. Reject duplicate sibling keys before replacing any child. Reordering keyed rows preserves their state, selection and focus. Use explicit keys for reorderable data. A changed type or key creates a new mount generation.

Mark each record that a widget owns with `@state`. Every other field is an input from the parent. On a match, keep the `@state` fields and replace every input with its value in the new description, using the default for an omitted one. A value supplied for a `@state` field only initializes it at mount. Reject writes by a widget to its own inputs.

Track reads of state fields, inputs and inherited settings. A committed write invalidates dependent views. If the dependency set is unknown, invalidate the enclosing component. Coalesce invalidations before layout and update only changed properties.

#### UI.4 Events and ownership

Route input to the focused, captured or hit-tested target. Dispatch capture from root to parent, then the target, then bubble from parent to root. Stopping propagation ends traversal. Preventing the default action suppresses the widget's built-in response. Queue reentrant events until the current dispatch finishes.

An event parameter of type `Action[T]` accepts a compatible function, a lifetime-safe closure or a method of the mounted component. `Action[unit]` takes no arguments. Other handlers take one payload of type `T`. Handlers return `unit`. Reject consuming receivers for repeatable events.

In an action slot, lower `self.increment` to the mount identity, generation and checked method entry. Lower a closure that uses `self` in the same way. Evaluate its other captures during render and store them by value, with `move` for a noncopyable owner. Thus `() => self.select(item.id)` binds the identifier of one row. The binding holds no receiver loan. At dispatch, validate both the event target and the receiver against their mount generations. Acquire the required receiver access, invoke the method or closure and release access before the next handler. Drop events for removed or replaced targets. Ordinary bound methods still follow OOP.6 and 1.20. An escaping closure cannot retain a temporary render borrow.

An `Action` is a copyable handle that a parent can pass to its children. Calling one queues the event like any reentrant event and returns `unit`.

```medusa
from std.ui import Action, Button, Column, Row, Text, View, Widget, key

record Todo:
    id: int
    title: str

record TodoState:
    items: list[Todo]
    selected: int? = None

component TodoRow implements Widget:
    id: int
    title: str
    on_select: Action[int]

    public read fn render() -> View:
        return Row(spacing=8):
            Text(self.title.copy())
            Button("Select", on_click=() => self.on_select(self.id))

component TodoList implements Widget:
    @state
    state: TodoState

    write fn select(id: int):
        self.state.selected = Some(id)

    public read fn render() -> View:
        return Column(spacing=4):
            for item in self.state.items:
                key(item.id):
                    TodoRow(item.id, item.title.copy(), on_select=self.select)
```

Clicking `Select` calls `TodoList.select` with the identifier of that row. Reordering `items` keeps every row mounted.

#### UI.5 Layout and positioning

Lengths use logical pixels unless explicitly expressed as fractions or percentages. Measure under parent minimum and maximum constraints. Arrange children within the resulting bounds. Scale to physical pixels at the surface boundary and round shared edges consistently.

| Container | Rule |
|---|---|
| `Row`, `Column` | Lay out along the horizontal or vertical axis. Subtract padding, gaps and fixed sizes. Divide positive free space by flex weight. |
| `Grid` | Resolve fixed tracks, then intrinsic tracks, then fractional tracks from remaining space. |
| `Stack` | Overlay aligned children in declaration order. Hit-test in reverse paint order. |
| `Scroll` | Constrain the viewport and allow content to extend on enabled axes. Clip to the viewport. |

Resolve percentages against a definite parent extent. Reject cyclic dependencies without a finite solution. Respect minimum sizes on overflow. Apply the container's declared clip or scroll policy. Exclude clipped regions from hit testing.

#### UI.6 Styles and themes

Resolve each property in increasing precedence from widget defaults, inherited theme, matching state rules and explicit local values. Later rules at equal precedence win. Type-check lengths, colors, fonts and brushes. A layout property change triggers measurement. A paint-only change preserves layout. Propagate display scale, contrast and text-size changes to affected descendants.

#### UI.7 Standard widgets

Provide text, images, buttons, inputs, toggles, sliders, progress indicators, menus, tabs, lists, tables and dialogs. Expose focus, enabled state and semantic actions consistently across keyboard, pointer and accessibility input. Disabled controls cannot activate.

`Slider` requires finite ordered bounds. Clamp interaction to the range and send the proposed value to `on_change`. A bound value changes when its owner commits the update. A determinate `ProgressBar` requires a positive maximum. Virtualized lists preserve item identity by key when recycling visual rows.

#### UI.8 Windows and displays

`App():` accepts one or more `Window` blocks. It opens the windows, runs the native event loop on the owner thread and returns `unit` after the last window closes. `try_app():` returns `result[unit, WindowError]` for recoverable setup or presentation failures. The infallible form traps on those failures. A `Window(...):` block describes a window and its root without opening it. A handler can call `open_window(move window)` to open another window on the same loop. It returns `result[WindowHandle, WindowError]`, and `close()` on the handle starts the close sequence below. Reject nested event loops.

| Surface | Default renderer order when the project omits `graphics` |
|---|---|
| Windows | Direct3D 12, Vulkan, software |
| Linux | Vulkan, software |
| Offscreen | Compatible offscreen GPU surface, then software |

For automatic UI selection, try packaged GPU variants in the configured order, then software if all required operations are supported. Software uses the CPU and requires no GPU driver. The entry compute target under 6.1 does not choose a window renderer. Specify `renderer="software"`, `renderer="directx12"` or `renderer="vulkan"` on `Window` to require one renderer. A requested GPU backend must be packaged. A required GPU feature excludes incompatible software paths. Apply 7.7 to GPU variants. Offscreen rendering requires no display server.

On Linux, `std.window` uses Wayland directly and requires no X11 server. An X11 backend is optional. Wayland leaves several choices to the compositor.

- Pace frames with the compositor's frame callbacks. A hidden window keeps its size but may receive no callbacks, so pause its rendering. Never block the owner thread waiting for a frame.
- Let the compositor place windows. Treat a requested position as a hint on every platform.
- Apply the compositor's fractional scale and round at the surface boundary (UI.5).
- Request server-side decorations. Draw a title bar if the compositor declines.

Report changes to size, scale, focus, display and surface availability. Suspend presentation for zero-sized or hidden surfaces. Recreate dependent targets on resize and retain in-flight resources until completion. On close, stop new input, invalidate event targets, cancel and drain owned tasks, then release the surface under UI.16.

#### UI.9 Animation

Sample active transitions from a monotonic frame timestamp. Use the same timestamp for all views in a frame. For positive duration, clamp elapsed time divided by duration to `[0, 1]` before easing. A zero duration selects the endpoint immediately. Reject negative durations. Interpolate supported properties in their declared space. A replacement starts from the current sampled value. Honor reduced-motion settings and stop scheduling frames when idle.

#### UI.10 Drawing and scenes

`std.graphics.draw2d` records paths, text, images, gradients, clips and affine transforms. Preserve painter order for overlapping transparent draws. Use premultiplied alpha for compositing. Declare color spaces at image and surface boundaries.

`std.graphics.scene3d` draws indexed meshes with explicit camera, transform, material, depth and lighting state. Compose scene output into a view through a compatible target or an explicit copy. Declare producer and consumer access under 7.3. A CPU readback requires completion and visibility.

#### UI.11 Scientific visualization

`std.plot` accepts typed series and tensor views with explicit axis mappings. Validate lengths, units, domains and scale constraints before drawing. Render missing or nonfinite line samples as gaps. Preserve source indices for inspection. Downsampling affects display only. A plot must retain a valid data loan, immutable snapshot or versioned resource until the draw completes.

```medusa
from std.ui import View, Column, Text, ProgressBar
from std.plot import LineChart

record TrainingSnapshot:
    epoch: u32
    epochs: u32
    loss: f32
    history: list[f32]

fn training_panel(owned report: TrainingSnapshot) -> View:
    return Column(spacing=12):
        Text($"Epoch {report.epoch} of {report.epochs}")
        Text($"Loss: {report.loss:.4f}")
        ProgressBar(value=report.epoch, maximum=report.epochs)
        LineChart(data=move report.history, title="Training loss")
```

The worker publishes a completed snapshot with `epochs > 0`. The chart consumes its history. Training can continue in separate storage without invalidating the displayed series.

#### UI.12 Visual node graphs

`std.ui.nodes` separates editor state from computation. Nodes expose typed input and output ports. `connect(output, input)` produces an edge description. A `NodeGraph` block registers connected endpoints by identity and accepts standalone nodes. Its result owns the graph and can be mounted as a widget. Reusing an endpoint handle refers to the same node.

```medusa
from std.ui.nodes import NodeGraph, connect

graph = NodeGraph():
    loader = ModelLoader("model.safetensors")
    prompt = TextEncoder("A mountain landscape")
    sampler = Sampler(steps=30)
    decoder = ImageDecoder()
    preview = ImagePreview()

    connect(loader.model, sampler.model)
    connect(prompt.embeddings, sampler.conditioning)
    connect(sampler.latent, decoder.latent)
    connect(decoder.image, preview.image)
```

The five node constructors in this fragment are application-defined. Validate port direction, required inputs, single-producer constraints, dtype, shape, placement and acyclic dependencies before execution. Reject known mismatches statically. Validate dynamic edits against a candidate graph and preserve the last valid graph on failure. Guard unknown dimensions before consuming data.

Schedule independent nodes under chapter 6. Cache only reusable outputs by operation identity, parameters, input versions, numerical policy, device compatibility and explicit random stream position. Invalidate changed computations and their dependents. Moving a node on the canvas affects only layout. Releasing cached device storage follows 5.3.

Serialize a versioned graph of node types, stable IDs, parameters, edges and separate editor metadata. Resolve node types against registered implementations and revalidate on load. Static graphs use the AOT planner. Edited graphs can invoke packaged operations with JIT disabled. Optional JIT specialization follows 6.6.

#### UI.13 Asynchronous work and priorities

The UI loop owns a task group for each mount. A synchronous handler submits work to that group through `std.ui.submit`, which transfers a task and returns a copyable `Job` handle.

| Argument | Contract |
|---|---|
| `work` | A `task[T]`. For a job that reports progress, a function that takes a `Progress[P]` and returns a `task[T]`. |
| `on_done` | An `Action[T]` that receives the completion value. Required unless `T` is `unit`. |
| `on_progress` | An optional `Action[P]` that receives the latest progress value. |
| `on_cancel` | An optional `Action[unit]` for a job cancelled while its mount exists. |

`Progress[P]` is a copyable handle that workers may share. `progress.send(value)` never blocks. `job.cancel()` requests cancellation under 5.1. Each job delivers at most one of `on_done` and `on_cancel`. The executor manages spawning and joining under 5.1. Workers receive owned inputs or permitted shared handles. Cross-thread values must satisfy 5.2. Never hold a component write loan across suspension.

Give each job one delivery slot for progress and one for its outcome. A newer progress value replaces an undelivered one. The outcome always has its own slot, so a worker never waits for the owner thread. Dispatch on the owner thread after checking the mount generation and job ID. On removal, cancel children, drain completions and release undeliverable payloads.

```medusa
from std.ui import Button, Column, Job, Text, View, Widget, submit

record TrainingState:
    epoch: u32 = 0
    message: str = "Ready"
    job: Job? = None

component TrainingView implements Widget:
    @state
    state: TrainingState = TrainingState()

    write fn start():
        self.state.job = Some(submit(progress => train_model(progress), on_progress=self.show, on_done=self.finish))

    write fn stop():
        match self.state.job:
            case Some(job):
                job.cancel()
            case None:
                pass

    write fn show(epoch: u32):
        self.state.epoch = epoch

    write fn finish(outcome: result[unit, TrainError]):
        self.state.job = None
        match outcome:
            case Ok(_):
                self.state.message = "Finished"
            case Err(error):
                self.state.message = $"Failed: {error}"

    public read fn render() -> View:
        return Column(spacing=8):
            Text($"Epoch {self.state.epoch}. {self.state.message}")
            Button("Start", on_click=self.start)
            Button("Stop", on_click=self.stop)
```

Here `train_model` is an application-defined `async fn` that takes a `Progress[u32]` and returns `result[unit, TrainError]`.

`@priority(interactive)`, `@priority(compute)` and `@priority(background)` classify host tasks and eligible submissions. Prefer ready input and presentation work, then compute, then background work. Use bounded service intervals for lower priorities when work is ready and resources permit. Priorities cannot override dependency order, placement, safety, deterministic schedules or numerical policy. Device preemption and frame deadlines are not guaranteed.

#### UI.14 Accessibility and internationalization

Publish a semantic tree with stable identities, roles, names, values, bounds, state and supported actions. Preserve logical focus order across updates. Restore focus to a valid ancestor or next eligible control after removal. Support keyboard traversal, screen readers, text composition, bidirectional layout, locale-aware formatting and font fallback. Text edits respect grapheme boundaries. Custom controls must expose equivalent actions and focus behavior. Publish the tree through AT-SPI on Linux and UI Automation on Windows. Compose text through the Wayland text-input protocol on Linux and Text Services Framework on Windows.

#### UI.15 Custom widgets and shaders

A custom `Widget` implements the same rendering, lifetime and event contracts as a built-in control. A drawing widget declares its bounds, input behavior, semantic role, resources and pipeline. Validate custom shader interfaces under 7.5–7.7. A custom shader requires a compatible GPU backend or an explicitly provided software implementation. Reject a required unsupported effect before presenting a partial frame.

#### UI.16 Resource lifetime and performance

Cache layout, glyphs, pipelines and reusable draw data by their actual dependencies. Invalidate affected entries on changes to content, scale, fonts, theme or device generation. Batch only compatible draws that preserve visible ordering. Bound caches by configured memory budgets.

Unmounting invalidates callbacks immediately. Reclaim backing resources only after outstanding loans, tasks and device events complete. Device loss invalidates dependent resources. Recreate from valid sources or surface a failure under 6.5. Never replay partially completed state changes. Expose input latency, frame times, redraw counts, queue depth and live resource bytes through profiling.

### 11. Projects and tools

Requirements · [R09](#r09) · [R10](#r10) · [R18](#r18) · [R21](#r21) · [R22](#r22) · [R34](#r34) · [R38](#r38) · [R39](#r39) · [R40](#r40)

#### 11.1 Project format

Use `.med` source files, `Medusa.toml` for package configuration and `Medusa.lock` for resolved dependencies. Module paths follow 8.1. Reserve `tests/`, `examples/` and `benches/` for test, example and benchmark sources. Write build artifacts to `target/`.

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

`host` lists the platforms to build for, using the names in 0.2. Omission selects the build machine. Building for Windows on Linux needs the Windows SDK libraries, a compatible linker and the Medusa runtime for Windows. Report a missing one as a configuration error. `cpu` is the lowest x86-64 level the program requires and defaults to `x86-64-v2`. Keep newer instructions behind guards (0.2). `library` under `[package]` builds `src/lib.med` for foreign hosts as `"shared"`, `"static"` or `"python"` (9.1.1 and 9.2).

`compute` lists allowed execution targets. Report unavailable candidates. A hard requirement must have a legal implementation (6.1). The CLI may narrow the candidate set. `default` applies only when `main` omits its policy. `math` in a profile sets the mode in which the program begins (1.2.7). Omission selects `standard`. Profiles are `[profile.dev]`, the default, and `[profile.release]`, which `--release` selects. `optimize` ranges from 0 to 3 and defaults to 0 for `dev` and 3 for `release`. Overflow checks have no setting, because 1.2.4 applies to every build. Build flags cannot relax explicit source contracts. Development retains debug information. Release retains safety checks. Tests use reproducible seeds and report their target matrix.

`gpu_backends` selects GPU compute implementations for the vendors allowed by `compute`. `native` enables the NVIDIA and AMD backends. `vulkan` enables Vulkan compute on Linux and Windows. `directx12` enables Direct3D 12 compute on Windows. Omission selects `native`. Apply 6.2–6.3 across eligible variants and use list order to break ties on one device.

`nvidia` is the lowest NVIDIA compute capability to support. Its images also run on later GPUs. `amd` lists AMD targets by [LLVM processor name](https://llvm.org/docs/AMDGPUUsage.html#processors). An AMD image runs only on the chips its target covers. A generic target covers one chip family and may run slower than an exact target such as `gfx1100`. Omission selects compute capability 7.5 and every generic target of the pinned LLVM version. Treat a GPU without a compatible image as unavailable (6.5).

`graphics` lists candidate graphics backends (7.7). If omitted, use the UI.8 order for UI surfaces. Other graphics pipelines default to Vulkan on Linux and Vulkan followed by DirectX 12 on Windows. Skip incompatible candidates. Reject an unavailable required backend at build time when known.

The root package sets the `[runtime]` table. `profile` is `host` or `core` (0.4) and defaults to `host`. A `core` build rejects reachable Host services, and `x86_64-none` requires `core`. The three Host options default to `false`. `jit` retains specialization IR for `@jit` functions. `source_eval` links the checked evaluator. `distributed` links collective operations and the selected transports. `device_stop_timeout` is the number of seconds to wait for device work to stop after cancellation or a fault (5.3). It defaults to 30. Reject reachable uses of disabled evaluation or distributed services. Disabling JIT preserves baseline execution. Dependencies cannot enable these options.

`[package]` requires `name`, `version` and `edition`. A dependency names a registry version, a relative `path`, or a `git` address with the full commit in `rev` (11.3). `[features]` maps each optional feature to the features and dependencies it enables. `[registries]` maps names to registry addresses, and `publish` uses the entry named `default`. `[permissions]` lists the procedural macro providers and build extensions that may run, each pinned by package and content digest (11.3). Reject unknown keys.

#### 11.2 Command contract

| `medusa` command | Behavior |
|---|---|
| `new NAME`, `init` | Create or initialize a package without overwriting source |
| `add NAME`, `remove NAME`, `update` | Report dependency changes and preserve unrelated resolutions |
| `check` | Validate types, access, effects, safety conditions (2.12) and targets without generating a binary |
| `check --prove NAME` | Check one property over all legal inputs after ordinary checking (11.2.1) |
| `build`, `run` | Build artifacts or build and execute locally |
| `fmt`, `fmt --check` | Format source or report deviations without modifying files |
| `lint`, `doc` | Report suspicious constructs or generate API documentation |
| `test [NAME]`, `bench [NAME]` | Run tests (11.2.3) or measure performance under 12.3, optionally limited to matching names |
| `inspect` | Select `--types` for interface contracts, `--execution-plan` or `--memory-plan` for 6.5 reports, `--shaders` for stage and binding maps, `--compiler` for artifacts and safety conditions (11.2.2) |
| `package`, `publish` | Create a local archive or explicitly submit it to the configured registry |

Provide human-readable diagnostics and versioned JSON. Include code, severity, source span, cause and related spans. Suggested fixes are optional. Exit with 0 on success, 1 on source, test or property-check failure, 2 on configuration or invocation errors and 3 on internal faults. After launch, `run` forwards the program's exit status. If a signal ends the program on Linux, report the signal and exit with 128 plus its number. A trap therefore gives 134.

##### 11.2.1 Checking a property

Use a regular function and the built-in `assert`. For example, place the declarations in 2.12 and this helper in `tests/percent.med`.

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

Mark a function with `@test` or `@bench`. It takes no parameters, returns `unit` or `result[unit, E]` and can be `async`. The runner finds tests in every `.med` file under `src/` and `tests/`, and benchmarks under `src/` and `benches/`. File and function names carry no special meaning. Files outside `src/` can import the package's modules and use its `internal` declarations, but nothing can import them.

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

## Part IV. Implementation and conformance

[Compiler](#121-hybrid-reference-compiler) · [Release gates](#122-implementation-sequence) · [Environments](#1221-development-environments-and-evidence) · [Verification and performance](#123-verification-and-performance) · [Grammar](#appendix-a-core-grammar) · [Programs](#appendix-b-examples-and-conformance) · [Acceptance cases](#b3-required-test-outcomes) · [Diagnostics](#b4-diagnostics) · [Revision history](#appendix-c-revision-history)

### 12. Implementation and release gates

Requirements · [R09](#r09) · [R10](#r10) · [R35](#r35) · [R42](#r42)

#### 12.1 Hybrid reference compiler

| Layer | Implementation | Responsibilities |
|---|---|---|
| Front end | Rust | Lexing, parsing, expansion, name resolution, builder lowering, type and shape inference, ownership, effects, verification and diagnostics |
| Optimizer and planner | Rust | Control flow, tensor transformations, dependencies, device eligibility, cost model, memory planning and schedule selection |
| Native backends | C++ | Custom MLIR dialects, transformation passes, LLVM integration, instruction selection, code generation and GPU backend extensions |
| Tools and Host runtime | Rust | CLI, package manager, language server, evaluator, task scheduling, memory, JIT cache, event loops, device queues and transport adapters |
| Standard library | Medusa and Rust | Write widgets, numerical, data science and ML code primarily in Medusa. Use Rust for host services and native bindings. |

Build the Rust workspace with Cargo. Use CMake for the native libraries against pinned LLVM and MLIR versions. Start with version 23.1, which Fedora 45 packages. Change the pin only with a full conformance run. The `medusa` tool builds user packages under chapter 11. Prefer compiler intrinsics for target-specific operations. Require a measured benefit, feature guards and equivalence tests for handwritten assembly.

Cross the Rust/C++ boundary through a versioned C ABI. Exchange opaque handles, immutable buffers of declared length, status codes and diagnostics with stable source and operation IDs. Define ownership for every argument. The allocating side supplies the release function. Reject incompatible versions before exchanging IR or transferring buffer ownership. Contain exceptions and panics on their originating side.

1. Parse indentation tokens into a source-preserving syntax tree. Expand macros and resolve names. Produce typed IR with explicit storage, loans, moves, effects, suspension, failure and cleanup edges. Check safety before planning.
2. Lower tensor and parallel operations into a shape-aware plan under chapter 6. Select legal library calls or generated kernels. Pass operations, guards, layouts, numerical contracts, target capabilities and dependency edges to the backend.
3. Transform and lower through MLIR and target backends. Recheck bounds, copies, aliasing, storage reuse, synchronization, rounding and cleanup after transformations. Reject variants that fail verification.
4. Use LLVM for x86-64 objects, NVIDIA PTX via NVPTX and AMD GPU code objects via AMDGPU. For graphics and for Vulkan and Direct3D 12 compute, emit HLSL from the checked shader IR. Compile it with a pinned [DXC](https://github.com/microsoft/DirectXShaderCompiler), which runs on Linux and produces both SPIR-V and [DXIL](https://github.com/microsoft/DirectXShaderCompiler/blob/main/docs/DXIL.rst). Validate both outputs. Reconsider the LLVM backends once they cover every stage in 7.6. Link host objects and package device images, capability requirements and binding maps.
5. Share lowering and verification between AOT and JIT. Publish a specialized image only after its guards, entry signature and dependency contract match the checked plan.

##### 12.1.1 Compiler interface and verification

Rust owns the checked program and chooses legal execution plans. C++ implements target lowering and native optimization. This split applies to every build, including CPU-only applications. `target=hybrid` controls placement under 6.1. AOT and JIT control when code is generated under 0.3 and 6.6.

| Boundary | Required data and checks |
|---|---|
| Initialization | Negotiate the C ABI version, IR schema, target triples, feature sets and backend versions. Reject incompatible inputs before compilation. |
| Rust to C++ | Submit an immutable module with typed operations, source IDs, layouts, access regions, effect order, cleanup edges, guards, numerical contracts and a target plan. Rust retains the input through completion. |
| C++ to Rust | Return a verified object or device image, entry signatures, required capabilities, resource bindings, guard dependencies, source mapping and diagnostics. Return a structured failure if lowering cannot satisfy a requirement. |
| Link and load | Rust checks the returned metadata against the submitted plan. Reject missing guards, changed access, unsupported features and incompatible bindings. Publish only complete, validated artifacts. Release native output through the originating library. |

A backend may optimize within the submitted contract. It must report an unsupported variant to the planner before any alternative is selected. Apply 6.5 for mandatory targets. A JIT failure can reuse a checked baseline under 6.6. Both paths preserve the original source location in diagnostics.

##### 12.1.2 UI compilation example

In UI.2, Rust resolves `Column` and `Row` to builder operations and checks that `Counter.render` returns an owned `View`. It records the dependency on `state.count` and validates each `Action[unit]` entry. A write handler acquires its receiver at dispatch (UI.4). No mutable reference to `Counter` crosses the compiler interface.

C++ lowers the checked host operations and event entry points to x86-64 code. It compiles reachable graphics programs for the selected backends. Rust packages the host code, images and binding maps. The UI runtime applies input and tree updates on the owner thread. A rendered loss chart and a training kernel may share a device only under the memory and visibility rules of 7.3.

##### 12.1.3 Verification evidence

Generate obligations from typed operations, following the approach in [Rattle](https://github.com/anthropics/rattle/blob/main/rattle/README.md). Record each condition with its operation ID, source span, supporting facts and dependencies for 11.2.2. Start with integer intervals, equalities and branch conditions. Share facts with the shape and loan analyses. Keep ordinary checking independent of optional proof search.

Before removing a guard, validate the reasoning against the current IR and the operation's exact semantics. A solver may propose evidence. A separate checker must validate that evidence before the compiler relies on it. On failure, apply 2.12. Recheck affected conditions after transformations. A backend cannot drop a guard required by the submitted plan (12.1.1). Apply the same rules to CPU, device and JIT variants.

For 11.2.1, check the helper and all calls in the selected body using typed IR. Exhaustive evaluation may cover small domains such as the 101 values of `Percent`. For symbolic checks, validate coverage of every legal input and path. Replay a proposed counterexample in the checked evaluator before reporting it. Report `inconclusive` if the evidence cannot be validated and no other verdict is established. Keep the proof engine and its dependencies out of application binaries.

#### 12.2 Implementation sequence

Work through the gates on Linux first. A gate closes **provisionally** once its cases pass at the level available in 12.2.1, and work continues. It closes **fully** once every deferred check for that gate passes. Require full closure before releasing the features it covers.

The first release covers gates 1 to 4. It provides CPU programs on Linux and Windows and NVIDIA compute on Linux. The Linux workstation and its virtual machine in 12.2.1 can run every case it needs. Report a construct from a later gate as unsupported (0.1). The compiler itself runs on Linux and cross-builds programs for Windows. A compiler that runs on Windows comes last, at gate 11.

| Gate | Scope | Exit criterion |
|---|---|---|
| 1 | Lexer, parser, formatter, elementary types and diagnostics | Round-trip valid sources, including builder blocks, and diagnose malformed input with source spans |
| 2 | Rust front end, C++ backend, x86-64, checked arithmetic, ownership, records, components, optionals, results, lists, strings, formatting, scalar statistics, automatic checks, modules and the `check`, `build`, `run`, `test` and `inspect --compiler` commands | Verify the compiler interface, execute B.1 unchanged, explain its nonempty reduction and reject invalid moves, grades and overflow |
| 3 | CPU tensors, guards, trait declarations, generics, closures, dictionaries, sets, reductions, parallelism, atomics and optional property checks | Execute B.2 unchanged, match a scalar evaluator in `strict` mode across shapes and layouts and pass VER01–VER11 in B.3. Cross-build B.1 and B.2 for Windows and get the same output in the virtual machine. |
| 4 | NVIDIA kernels, task execution and device events | Demonstrate bounds checking, fault reporting and safe cancellation. Check the device protocol and replay its failure traces (12.3.1) |
| 5 | AMD compute, hybrid planning, profiling and plan inspection | Pass placement and fallback tests on NVIDIA hardware, simulated AMD devices and CPU-only hosts. Full closure repeats them on AMD hardware. |
| 6 | External trait implementations, specialization, differentiation, dataframes, random streams, packaging and bridges | Verify external conformance, specialization, gradients, foreign ownership and repeatable builds |
| 7a | Vulkan graphics and compute, and FP8, on Linux | Validate the SPIR-V path, binding maps, capability failures and FP8 conversions on an NVIDIA GPU and a software Vulkan device. Full closure adds an AMD GPU. |
| 7b | Direct3D 12 | Validate the DXIL path and its binding maps on WARP. Full closure repeats both shader paths on NVIDIA and AMD hardware under Windows. |
| 8 | Compile-time functions, macros, source evaluation and JIT | Match baseline results in `strict` mode, reject invalid expansions, invalidate stale evidence and isolate disallowed effects |
| 9 | Distributed training | Match a reference global update on unequal batches and recover from rank failure at a committed checkpoint. Start with several processes on one machine. Full closure uses two machines. |
| 10a | Declarative builders, widgets, windows, accessibility, plotting and visual graphs on Linux | Execute UI.2 with software and GPU renderers under Wayland. Verify state identity, action delivery, cancellation, graph invalidation and safe shutdown. |
| 10b | The same interface on Windows | Repeat the 10a cases that are not specific to Linux in the virtual machine. Full closure repeats them on Windows hardware. |
| 11 | The compiler and tools running on Windows | Build the toolchain for Windows. With it, repeat the earlier cases that are not specific to Linux in the virtual machine and get the same diagnostics and program output as on Linux. Full closure repeats the device cases on Windows hardware. |

Each acceptance case belongs to one gate, the first that can pass it. Keep earlier cases passing at every later gate.

| Gate | Cases |
|---|---|
| 1 | [SYN01](#syn01)–[SYN02](#syn02), [SYN06](#syn06), [SYN10](#syn10) |
| 2 | [SYN03](#syn03)–[SYN05](#syn05), [SYN07](#syn07)–[SYN09](#syn09), [SYN11](#syn11), [TYP01](#typ01)–[TYP06](#typ06), [VAL01](#val01), [VAL04](#val04)–[VAL07](#val07), [NUM01](#num01)–[NUM07](#num07), [NUM13](#num13), [NUM15](#num15), [NUM19](#num19)–[NUM21](#num21), [OWN02](#own02)–[OWN06](#own06), [OWN08](#own08)–[OWN10](#own10), [OWN13](#own13), [OWN15](#own15), [OBJ01](#obj01), [ERR01](#err01), [LIB01](#lib01)–[LIB02](#lib02), [MOD02](#mod02)–[MOD03](#mod03), [ABI01](#abi01)–[ABI02](#abi02), [TGT04](#tgt04), [CLI01](#cli01)–[CLI03](#cli03), [CLI05](#cli05)–[CLI06](#cli06) |
| 3 | [VER01](#ver01)–[VER11](#ver11), [VAL02](#val02)–[VAL03](#val03), [NUM14](#num14), [NUM16](#num16)–[NUM18](#num18), [TNS01](#tns01)–[TNS05](#tns05), [OWN01](#own01), [OWN07](#own07), [OWN11](#own11)–[OWN12](#own12), [OWN14](#own14), [SAF01](#saf01)–[SAF03](#saf03), [OBJ02](#obj02)–[OBJ08](#obj08), [OBJ14](#obj14), [LIB03](#lib03), [LIB05](#lib05), [TGT01](#tgt01), [TGT03](#tgt03) |
| 4 | [ASY01](#asy01)–[ASY10](#asy10), [PLN03](#pln03)–[PLN04](#pln04), [GPU01](#gpu01)–[GPU02](#gpu02), [CLI04](#cli04), [EVD01](#evd01)–[EVD02](#evd02) |
| 5 | [PLN01](#pln01)–[PLN02](#pln02), [PLN05](#pln05) |
| 6 | [OBJ09](#obj09)–[OBJ13](#obj13), [OBJ15](#obj15)–[OBJ16](#obj16), [LIB04](#lib04), [AD01](#ad01), [FFI01](#ffi01)–[FFI06](#ffi06), [MOD04](#mod04), [PKG01](#pkg01), [TGT02](#tgt02) |
| 7a | [NUM08](#num08)–[NUM12](#num12), [PLN06](#pln06), [GPU03](#gpu03), [GPU06](#gpu06)–[GPU08](#gpu08), [GPU11](#gpu11), [GPU14](#gpu14), [GPU16](#gpu16)–[GPU19](#gpu19) |
| 7b | [GPU04](#gpu04)–[GPU05](#gpu05), [GPU09](#gpu09)–[GPU10](#gpu10), [GPU12](#gpu12)–[GPU13](#gpu13), [GPU15](#gpu15) |
| 8 | [MOD01](#mod01), [JIT01](#jit01)–[JIT03](#jit03), [MAC01](#mac01)–[MAC02](#mac02), [EVL01](#evl01)–[EVL03](#evl03) |
| 9 | [DST01](#dst01)–[DST08](#dst08) |
| 10a | [ABI03](#abi03), [BLD01](#bld01)–[BLD07](#bld07), [UI01](#ui01)–[UI05](#ui05), [UI07](#ui07)–[UI21](#ui21) |
| 10b | [UI06](#ui06) |
| 11 | [MOD05](#mod05) |

##### 12.2.1 Development environments and evidence

Most development happens on one Linux workstation with an NVIDIA GPU. Use its simulators, software devices and virtual machine before moving to other hardware. Give every device result one of these evidence levels.

| Level | Source of the result | What it can establish |
|---|---|---|
| `simulated` | A simulated driver, an emulated GPU, or compilation and validation without execution | Protocol order, error paths and results on the modeled device |
| `software` | The real API running on the CPU | Correct API use, valid pipelines and shader results |
| `hardware` | A physical device with its vendor's driver | Driver behavior, timing, cancellation and performance |

| Environment | Use it for | Level | Cannot confirm |
|---|---|---|---|
| Linux workstation with Fedora 45, KDE Plasma on Wayland and an NVIDIA RTX 3060 | Compiler, runtime, CPU code, NVIDIA compute, Vulkan and Linux UI | `hardware` | AMD or Windows behavior |
| llvmpipe on the workstation | A second Vulkan implementation and systems without a GPU | `software` | GPU driver behavior |
| Simulated driver (12.3.1) | Cancellation, quarantine, device loss, missing devices and mixed-vendor placement | `simulated` | Real driver timing |
| [rocjitsu](https://github.com/ROCm/rocm-systems/tree/develop/emulation/rocjitsu) on the workstation | AMD kernels on emulated `gfx1030`, `gfx110x` and `gfx120x` chips | `simulated` | AMD drivers, graphics and speed |
| Windows 11 virtual machine without GPU passthrough | Windows host programs, packaging, UI, Direct3D 12 through [WARP](https://www.nuget.org/packages/Microsoft.Direct3D.WARP) and, at gate 11, the compiler itself | `software` for Direct3D 12 | GPU drivers and frame timing |
| AMD laptop | AMD compute, Vulkan on AMD and distributed runs with the workstation | `hardware` | Chips other than its own |
| Windows installed on a physical machine | Direct3D 12 drivers on NVIDIA, then AMD | `hardware` | Linux behavior |

Results that involve no device, such as B.1 in the Windows virtual machine, need no hardware repeat. The emulator marks these AMD targets as beta. Check early that it accepts generic code objects, and build for an exact chip such as `gfx1100` if it does not. Record the LLVM processor name of the laptop's GPU before planning around it, because that decides which AMD target it can confirm.

- Record the case ID, level, environment, commit and date of each result. Never report a lower level as `hardware`.
- Assign a software device an index in the device map (6.1) to test on it. The runtime reports its results as `software`. An emulated GPU looks like real hardware to the runtime, so set the environment variable `MEDUSA_EVIDENCE` to `simulated` for that run.
- Keep a case deferred until it passes at the level its release needs. After a change to the code under test, run its confirmed cases again.
- On a new machine, run the deferred checks for that machine first. Fix failures there, then repeat the affected cases on the workstation.
- Keep vendor and platform differences behind one device interface and one window interface, so that a late fix stays local.
- Keep each clone on a native filesystem and share work through version control. Never share build directories between systems.
- Run the compiler on Linux first. Cross-building a program for Windows needs the Medusa runtime for Windows. It does not need a Windows build of the compiler, which comes last (gate 11).

| Gate | Deferred check | Show first on the workstation | Confirm on |
|---|---|---|---|
| 5 | Placement on both vendors, [PLN05](#pln05) | Emulated AMD chips and simulated device lists | AMD laptop |
| 5 | Device cases from gate 4 repeated on AMD, such as [GPU02](#gpu02) and [ASY04](#asy04) | Emulated AMD chips | AMD laptop |
| 7a | Gate 7a cases on AMD | The NVIDIA GPU and llvmpipe | AMD laptop |
| 7a | [GPU16](#gpu16) | llvmpipe, which has that limit | A GPU with that limit, if available |
| 7a | Strict Vulkan shaders (7.7) | Rejection only. Neither Vulkan device on the workstation reports subnormal preservation. | A device that reports it, if available |
| 7b | [GPU11](#gpu11) with Direct3D 12 | Native and Vulkan compute on the NVIDIA GPU | Windows on NVIDIA |
| 7b | [GPU04](#gpu04), [GPU12](#gpu12), [GPU13](#gpu13), [GPU15](#gpu15) | Validate both outputs. Run Vulkan natively and Direct3D 12 on WARP. | Windows on NVIDIA, then AMD |
| 7b | [GPU10](#gpu10) | WARP in the virtual machine | Windows on NVIDIA, then AMD |
| 7b | [GPU09](#gpu09) | A simulated device without mesh shaders | A physical device without them, if available |
| 9 | [DST01](#dst01)–[DST08](#dst08) | Several processes on one machine | Workstation and laptop together |
| 10b | [UI06](#ui06) and the other UI cases on Windows | The virtual machine. The Vulkan step of UI06 waits for hardware. | Windows on NVIDIA |
| 11 | Device cases with the compiler on Windows | The virtual machine, with Direct3D 12 on WARP | Windows on NVIDIA |

Gates 1 to 4 have no deferred checks. A check marked "if available" does not block full closure. Report its cases at the level reached.

#### 12.3 Verification and performance

Run positive, compile-fail, differential, property and fault-injection tests in development and release builds. Include overlapping views, storage reuse, cancellation at submission boundaries and noncoherent transfers. Report each device result with its evidence level (12.2.1). Exercise the compiler interface with incompatible schemas, malformed metadata and failed backend verification. Compare UI state and accessibility snapshots across renderers. Measure input latency and frame times during concurrent training.

Compare CPU, pinned GPU and hybrid execution against a reference with equivalent algorithms, kernels, precision, weights, batch sizes, layouts and input residency. Report AOT build time, cold startup, JIT compilation, warm cache hits and steady state separately. For distributed runs report rank count, interconnect, communication time and global samples per second. End-to-end timing includes transfers and final synchronization. Report sample count, median, tail latency, throughput, peak memory and variability. Include workloads dominated by launch or transfer costs.

##### 12.3.1 Checking compiler rules and runtime protocols

Run these checks in the reference compiler and runtime continuous integration (CI) jobs. Application packages require no proof tools or model files.

- Use [Lean 4](https://lean-lang.org/doc/reference/latest/Tactic-Proofs/) for reusable compiler rules. Start with the index bound for `0 to N` under 1.7.1, including `N = 0` and the maximum `int`. Record the assumptions and test the corresponding IR transformation against the reference evaluator. A checked theorem covers its stated model only.
- Use TLA+ and [TLC](https://lamport.azurewebsites.net/tla/tools.html) for device cancellation. Run the [single-operation model](verification/DeviceLoan.tla) with its [configuration](verification/DeviceLoan.cfg). Check loan retention, release exactly once at finalization, both cancellation orderings in 5.3 and completion of every cancelled task even if the driver hangs. Setting `ReleaseOnMiss = TRUE` must expose a premature release. Replay the orderings against a simulated driver (ASY04–ASY06 and ASY09). Record the model bounds and keep the hardware tests in 12.3.
- Measure cold and incremental checking time with and without optional property checking. Report remaining guards, inconclusive results and any source edits required for B.1 and B.2. Separate compiler checking time from code generation and runtime costs.

### Appendix A. Core grammar

EBNF uses quotes for terminals, `|` for alternatives, brackets for optional elements and braces for zero or more repetitions. `NL`, `INDENT` and `DEDENT` follow 1.1. `ID`, `NUMBER`, `STRING` and `DOC` denote identifiers, numeric literals, strings and documentation blocks. `EOF` ends the file. `True`, `False` and `None` are literals. A contextual keyword is an `ID` outside its keyword position, as in `x.to(device)` or `write: T`. Section 1.1 limits this for `to` and `step`.

```ebnf
file          = { item } EOF
item          = annotations ( [ visibility ] declaration | visibility item_suite )
item_suite    = ":" NL INDENT item { item } DEDENT
annotations   = [ DOC NL ] { attribute NL }
attribute     = "@" path [ arguments ]
visibility    = "public" | "private" | "internal"
access        = "read" | "write" | "owned"
path          = ID { "." ID }
names         = ID { "," ID }
declaration   = import_decl | function | data_decl | type_decl | enum_decl | impl_decl
              | "extern" STRING signature ( body | NL ) | constant NL
constant      = ID [ ":" type_expr ] "=" expression
import_decl   = ( "import" path [ "as" ID ] | "from" path "import" names ) NL
function      = [ "async" | "comptime" | "unsafe" ] signature body
signature     = "fn" ( ID [ generic_list ] parameters | "main" entry_policy )
                [ "->" type_expr ] { contract }
entry_policy  = "(" "target" "=" ( "hybrid" | "cpu" | "gpu" ) ")"
body          = suite | "=" expression NL
contract      = [ NL ] "where" ( ( "return" | path ) "borrows" path { "," path }
              | "effects" names | expression )
generic_list  = "[" generic { "," generic } [ "," ] "]"
generic       = "*" ID | ID [ ":" type_expr ] [ "=" ( type_expr | expression ) ]
parameters    = "(" [ parameter { "," parameter } [ "," ] ] ")"
parameter     = "/" | "*" | { attribute } ( [ access | "copy" ] field
              | "*" ID ":" ( type_expr | "*" ID ) )
field         = ID ":" type_expr [ "=" expression ]

type_expr     = type_term { "|" type_term }
type_term     = type_atom { "+" path [ type_args ] }
type_name     = path | "shared" | "weak"
type_atom     = ( [ "dyn" ] type_name [ type_args ] | "(" type_expr ")"
              | [ access | "extern" STRING ] "fn" "(" [ param_type { "," param_type } ] ")"
                "->" type_expr ) { "?" | "??" }
param_type    = "*" ID | [ access | "copy" ] type_expr
types         = type_expr { "," type_expr }
type_args     = "[" type_arg { "," type_arg } [ "," ] "]"
type_arg      = "*" ID | "write" type_expr | [ ID "=" ] ( type_expr | shape | expression )
shape         = "(" [ dim "," [ dim { "," dim } [ "," ] ] ] ")"
dim           = [ ID ":" ] ( "?" | expression )
type_decl     = ( "alias" | "type" ) ID [ generic_list ] "=" type_expr NL
              | "type" ID [ generic_list ] ":" type_expr ":"
                NL INDENT predicate { predicate } DEDENT
predicate     = "where" expression NL { "and" expression NL }
enum_decl     = "enum" ID [ generic_list ] [ "as" type_expr ] ":"
                NL INDENT variant { variant } DEDENT
variant       = ID [ parameters | "=" expression ] NL
data_decl     = ( "record" ID [ generic_list ] [ "inherit" types ]
              | "component" ID [ generic_list ] [ "implements" types ]
              | "trait" ID [ generic_list ] [ "requires" types ] ) member_suite
impl_decl     = "impl" [ generic_list ] path [ type_args ] "for" type_name [ type_args ]
                [ "where" expression ] member_suite
member_suite  = ":" NL INDENT member { member } DEDENT
member        = annotations [ visibility ] member_decl | "pass" NL
              | ( visibility | access | ID ) member_suite
member_decl   = [ "override" ] ( method | [ access ] field NL ) | predicate
              | data_decl | type_decl | "type" ID [ ":" type_expr ] NL | ID "=" expression NL
              | ID "=" "record" member_suite | "use" path NL
              | "include" path NL | "rename" path "as" ID NL
              | "delegate" path ( "to" ID | "as" ID ) NL
method        = [ "static" | "instance" | access ] [ "async" | "unsafe" ]
                signature ( body | NL )

suite         = ":" NL INDENT statement { statement } DEDENT
statement     = simple NL | conditional | iteration | match_stmt | scoped
              | [ binder "=" | "return" ] builder_call
              | ( binder "=" | "return" ) compound
              | binder "=" [ "async" ] [ "move" ] "fn" "(" [ binders ] ")"
                [ "->" type_expr ] suite
builder_call  = path [ type_args ] arguments suite
simple        = assignment | expression | "return" [ expression ] | "break" [ expression ]
              | "pass" | "continue" | "discard" | "defer" expression
assignment    = field | target { "," target } "=" expressions | place assign_op expression
place         = ID { "[" [ indices ] "]" | "." ID }
target        = place | "_" | [ path ] "(" targets ")"
targets       = [ ID "=" ] target { "," [ ID "=" ] target } [ "," ]
assign_op     = "+=" | "-=" | "*=" | "/=" | "//=" | "%=" | "@=" | "**="
              | "&=" | "|=" | "^=" | "<<=" | ">>="
conditional   = "if" expression suite { "elif" expression suite } [ "else" suite ]
iteration     = ( "loop" | "while" expression ) suite
              | "for" pattern "in" expression suite
              | "parallel" "for" pattern "in" expression [ "on" path_index ]
                [ "reduce" "(" ID "," path "," expression ")" ] suite
scoped        = ( "on" path_index | "task_group" | "parallel" | "unsafe"
              | "checked" "borrow" | [ "async" ] "with" expression "as" ID ) suite
match_stmt    = match_head arm { arm } DEDENT
compound      = "loop" suite | match_head value_arm { value_arm } DEDENT
match_head    = "match" expression ":" NL INDENT
arm           = case_head suite
value_arm     = case_head "=>" expression NL
case_head     = "case" pattern [ "if" expression ]
pattern       = pattern_atom { "|" pattern_atom }
pattern_atom  = "_" | signed_num [ ( "to" | "to+" ) signed_num ]
              | STRING | "True" | "False" | "None" | path [ "(" [ patterns ] ")" ]
              | "(" patterns ")"
signed_num    = [ "-" ] NUMBER
patterns      = [ ID "=" ] pattern { "," [ ID "=" ] pattern } [ "," ]

expressions   = expression { "," expression } [ "," ]
expression    = closure | fallback [ "if" fallback "else" expression ]
fallback      = disjunction [ "??" fallback ]
disjunction   = conjunction { "or" conjunction }
conjunction   = negation { "and" negation }
negation      = "not" negation | comparison
comparison    = span { compare_op span }
compare_op    = "==" | "!=" | "<" | ">" | "<=" | ">=" | "is" [ "not" ] | [ "not" ] "in"
span          = bit_or [ ( "to" | "to+" ) bit_or [ step ] ]
step          = "step" bit_or
bit_or        = bit_xor { "|" bit_xor }
bit_xor       = bit_and { "^" bit_and }
bit_and       = shift { "&" shift }
shift         = sum_expr { ( "<<" | ">>" ) sum_expr }
sum_expr      = product { ( "+" | "-" ) product }
product       = prefix { ( "*" | "/" | "//" | "%" | "@" ) prefix }
prefix        = unary prefix | power
unary         = "+" | "-" | "~" | "move" | "await" | "spawn" | "shared"
              | "weak" | "comptime" | "borrow" [ "read" | "write" ]
power         = atom { postfix } [ "**" prefix ]
atom          = ID | literal | "(" [ expressions | generator_expr ] ")" | collection
              | "launch" path arguments "on" path_index "grid" "="
                "(" expression "," expression "," expression ")"
postfix       = arguments | "[" [ indices ] "]" | type_args | "." ID | "?." ID | "?"
literal       = NUMBER | STRING | "True" | "False" | "None"
arguments     = "(" [ argument { "," argument } [ "," ] | generator_expr ] ")"
argument      = [ ID "=" ] expression
indices       = index { "," index } [ "," ]
index         = expression | "to" [ bit_or ] [ step ] | "to+" bit_or [ step ]
              | bit_or "to" [ step ]
path_index    = path [ "[" expression "]" ]
closure       = [ "async" ] [ "move" ] ( ID | "(" [ binders ] ")" ) "=>" expression
binders       = closure_param { "," closure_param } [ "," ]
closure_param = [ access | "copy" ] binder
binder        = ID [ ":" type_expr ]
collection    = "[" [ expressions | generator_expr ] "]"
              | "{" [ expressions | pairs | generator_expr
              | expression ":" generator_expr ] "}"
pairs         = expression ":" expression { "," expression ":" expression } [ "," ]
generator_expr = expression generator { generator }
generator     = ( "for" pattern "in" fallback
              | "parallel" "for" pattern "in" fallback [ "on" path_index ] )
                { "if" fallback }
```

Context checks apply after parsing.

- Module value bindings must be constants (1.2). The executable `main` must be non-generic and unconstrained. Only that entry accepts `entry_policy`. An external signature uses the target ABI (9.1). With a body it defines an exported function, otherwise it declares a foreign one. Check parameter markers, defaults and packs under 1.5 and 2.9.
- Resolve `builder_call` under 1.21 after parsing. Inside a builder, retain expression statements as potential children through type checking. Check `add`, `finish` and UI action slots before lowering. Preserve the span of each child and its enclosing block.
- Validate members against the enclosing declaration. Records accept data, constraints and field extension directives. Components accept fields for records, dependencies and widget inputs (UI.3), methods, trait implementations and delegation. Traits accept associated requirements and methods. External `impl` blocks accept trait method bodies and associated bindings. Only traits allow bodyless methods and bare associated types. An `ID` group names a declared trait implementation. Visibility and access group headers take precedence over trait names (OOP.5.1).
- Resolve `name[...]` as type arguments for a generic declaration or indices for a value. Use parameter kinds to distinguish types, shapes and constant expressions. A rank-one shape needs a comma. An empty `[]` after a value is the dereference in 3.3. After `borrow`, the words `read` and `write` always state the access. Count each `?` in a type suffix as one optional layer. In expressions, match `?.` and `??` before `?`. A callable return type extends to the end of its type expression. Parenthesize the callable to make it optional or to add a bound. An access word directly before `fn` belongs to the callable type. Accept `+` in a type only within bounds, after a `dyn` type or after a parenthesized callable.
- In patterns, distinguish bindings from variants and union members by name resolution. Qualify ambiguous variants. Check assignability, coverage and binding types under 1.8 and 1.13. A `case` guard ends before the suite or `=>`. Parenthesize conditionals in comprehension sources and filters.
- Apply 1.9 to associativity and evaluation. Only a slice can omit a bound. An inclusive stop must be explicit. Use `()` for unit and `(x,)` for a singleton tuple.

### Appendix B. Examples and conformance

#### B.1 Gradebook

Single-file program. An empty grade list yields `None`. Zero remains a valid grade.

```medusa
type Grade: f64:
    where 0.0 <= value <= 100.0

record Student:
    id: u32
    name: str
    grades: list[Grade]

component Gradebook:
    student: Student

    public:
        write fn add(score: Grade):
            self.student.grades.append(score)

        fn average() -> f64?:
            if len(self.student.grades) == 0:
                return None
            return Some(mean(self.student.grades))

        fn report():
            match self.average():
                case Some(score):
                    print($"{self.student.name}: {score:.2f}")
                case None:
                    print($"{self.student.name}: no grades")

fn main():
    book = Gradebook(Student(id=7, name="Stacy", grades=[]))
    book.report()
    book.add(Grade(84.0))
    book.add(Grade(96.0))
    book.report()
```

Expected standard output

```text
Stacy: no grades
Stacy: 90.00
```

Reject `book.add(Grade(101.0))` at compile time. `Grade.try_from(101.0)` instead returns `Err` (2.2.1).

#### B.2 Linear regression with a held-out set

Single-file program. Compute both gradients from the same residuals before updating either parameter (10.4).

```medusa
record Parameters:
    slope: f64 = 0.0
    bias: f64 = 0.0

fn predict[N](p: Parameters, x: tensor[f64, (N,)]) -> tensor[f64, (N,)]:
    return p.slope * x + p.bias

fn train[N](write p: Parameters, x: tensor[f64, (N,)], y: tensor[f64, (N,)]):
    RATE: f64 = 0.1
    for epoch in 0 to 80:
        residual = predict(p, x) - y
        ds = 2.0 * mean(residual * x)
        db = 2.0 * mean(residual)
        p.slope -= RATE * ds
        p.bias -= RATE * db

fn main(target=hybrid):
    x = tensor.from_list[f64]([-3.0, -1.0, 1.0, 3.0])
    y = tensor.from_list[f64]([-5.0, -1.0, 3.0, 7.0])
    model = Parameters()
    train(model, x, y)

    test_x = tensor.from_list[f64]([0.0, 2.0, 4.0])
    test_y = tensor.from_list[f64]([1.0, 5.0, 9.0])
    errors = predict(model, test_x) - test_y
    mse = mean(errors * errors)

    print($"slope = {model.slope:.6f}")
    print($"bias = {model.bias:.6f}")
    print($"test passed = {mse < 1e-12}")
```

Expected standard output

```text
slope = 2.000000
bias = 1.000000
test passed = True
```

In exact arithmetic the first update gives slope 2 and bias 0.2. The remaining bias error falls by a factor of 0.8 per step. After 80 steps, the held-out mean squared error is `0.8**160`, approximately `3.12e-16`. Test against `1e-12`.

#### B.3 Required test outcomes

Each row is an independent fixture. A rejection identifies the failing operation and any conflicting declaration or earlier use. Requirement links return to [Part II](#part-ii-requirements-and-traceability).

[Syntax and type cases](#syntax-and-type-cases) · [Verification cases](#verification-cases) · [Numerical cases](#numerical-cases) · [Tensor and ownership cases](#tensor-and-ownership-cases) · [Object and error cases](#object-and-error-cases) · [Task and placement cases](#task-and-placement-cases) · [Compute and graphics cases](#compute-and-graphics-cases) · [Library and interoperation cases](#library-and-interoperation-cases) · [Compile-time and dynamic execution cases](#compile-time-and-dynamic-execution-cases) · [Distributed cases](#distributed-cases) · [Compiler interface and builder cases](#compiler-interface-and-builder-cases) · [UI and packaging cases](#ui-and-packaging-cases) · [Platform and tool cases](#platform-and-tool-cases)

##### Syntax and type cases

| ID | Requirement | Input or condition | Required outcome |
|---|---|---|---|
| <a id="syn01"></a>SYN01 | [R01](#r01) | Four accepted spacings around the annotation colon | Parse identically and format as `id: u32` |
| <a id="syn02"></a>SYN02 | [R01](#r01) | A tab used for indentation | Lexical error with column |
| <a id="syn03"></a>SYN03 | [R02](#r02) | Iterate `0 to 3`, `3 to+ 0 step -2` and `3 to 0` | Yield 0, 1, 2 then 3, 1 then no elements |
| <a id="syn04"></a>SYN04 | [R02](#r02) | `255 to+ 255` with `u8` endpoints | One value, no wrapped step |
| <a id="syn05"></a>SYN05 | [R01](#r01) | Incomplete match with only a guarded final variant | Compile error naming uncovered case |
| <a id="syn06"></a>SYN06 | [R01](#r01) | `values[to step -1]` and `values[0 to+]` | Accept the reverse slice and reject the missing inclusive stop |
| <a id="syn07"></a>SYN07 | [R01](#r01) | `-2 ** 2` and `(-2) ** 2` | Yield -4 and 4 |
| <a id="syn08"></a>SYN08 | [R02](#r02) | Run `for i in len(xs) - 1 to+ 0 step -1` on an empty list | No iterations and no trap |
| <a id="syn09"></a>SYN09 | [R02](#r02) | Iterate `0 to count` for an `i32` variable `count` | Every value has type `i32` |
| <a id="syn10"></a>SYN10 | [R01](#r01) | A documentation block whose text contains `$[0, 1]$` | Keep the math in the text and end the block at the final `]$` |
| <a id="syn11"></a>SYN11 | [R01](#r01) | `x = shared [1, 2]`, a record field named `step` and `values[to step -1]` | Share a list, accept the field and parse a reverse slice |
| <a id="typ01"></a>TYP01 | [R03](#r03) | Retype one branch to `f32` and leave the other `int` | Reject at join |
| <a id="typ02"></a>TYP02 | [R03](#r03) | Assign `f32(NUM)` back to constant `NUM` | Reject assignment |
| <a id="typ03"></a>TYP03 | [R03](#r03) | `T??` storing `None` or `Some(None)` | Preserve two distinct cases |
| <a id="typ04"></a>TYP04 | [R03](#r03) | Call `Grade.try_from(101.0)` | Return `Err` even though invalidity is known statically |
| <a id="typ05"></a>TYP05 | [R03](#r03) | A refinement predicate reads a `cell` field | Reject the predicate |
| <a id="typ06"></a>TYP06 | [R03](#r03) | Assign `sum = 0.0`, then call `sum(values)` in the same function | Create a local that hides the prelude function. Reject the call because an `f64` is not callable. |
| <a id="val01"></a>VAL01 | [R41](#r41) | `len(text)` and `byte_len(text)` for one two-byte scalar | 1 and 2 |
| <a id="val02"></a>VAL02 | [R41](#r41) | Delete the first key of a three-entry `dict` and insert it again | It moves to the end of the iteration order |
| <a id="val03"></a>VAL03 | [R41](#r41) | Compare a tensor that contains NaN with itself using `==` | `False` |
| <a id="val04"></a>VAL04 | [R41](#r41) | Read `pair[0]`, then `pair[i]` with a runtime `i`, from a tuple | Accept the first and reject the second |
| <a id="val05"></a>VAL05 | [R41](#r41) | `c: char = 'a'`, `s = 'a'`, `c == ','` and `bad: char = 'ab'` | Type the first as `char` and the second as `str`. Accept the comparison. Reject the last. |
| <a id="val06"></a>VAL06 | [R41](#r41) | `char("ab")`, then `char(text)` and `char.try_from(text)` for a runtime `text` of two scalars | Reject the first. Trap on the second. Return `Err` from the third. |
| <a id="val07"></a>VAL07 | [R41](#r41) | For `c: char = 'a'`, evaluate `u32(c)`, `u32('a')` and `char(98)`. Then `char(0xD800)`, and `u8(e)` and `u8.try_from(e)` for a runtime `e` equal to `'\u{20AC}'` | Yield 97, 97 and `'b'`. Reject the surrogate. Trap on `u8(e)` and return `Err` from `u8.try_from(e)`. |

##### Verification cases

| ID | Requirement | Input or condition | Required outcome |
|---|---|---|---|
| <a id="ver01"></a>VER01 | [R09](#r09) | Inspect `remaining` in 2.12 | Prove both the subtraction range and the result predicate without annotations |
| <a id="ver02"></a>VER02 | [R10](#r10) | Run `check --prove check_remaining` in 11.2.1 | `proven` for all 101 inputs, exit 0 |
| <a id="ver03"></a>VER03 | [R10](#r10) | After VER02 change only the body of `remaining` to `p` | Ordinary checking succeeds. Recheck the property and report `counterexample` with a legal input other than 50, exit 1 |
| <a id="ver04"></a>VER04 | [R10](#r10) | Use `Percent(99 - p)` and check `assert(remaining(p) >= 0)` | Report `counterexample` at the constructor for `p = 100`, before the assertion completes |
| <a id="ver05"></a>VER05 | [R10](#r10) | In a helper with `x: u8 = 0`, check `assert(x < 255)` | Report `counterexample` for 255 despite the default |
| <a id="ver06"></a>VER06 | [R10](#r10) | Request proof of a helper whose only assertion is unreachable | `inconclusive`, exit 1. Plain checking still succeeds |
| <a id="ver07"></a>VER07 | [R10](#r10) | Request proof of a valid helper using floating point, then independently exhaust the analysis budget on a supported helper | `inconclusive` with the specific reason in each case, exit 1 |
| <a id="ver08"></a>VER08 | [R09](#r09) | Check a list for nonempty length, call a function that may resize it through `write`, then call `mean` | Discard the old length fact. Retain the nonempty check when the new length is unknown |
| <a id="ver09"></a>VER09 | [R09](#r09) | Inspect the first `mean` in B.1 and in the generic body of B.2 | Report the nonempty condition as `proven` and `guarded` respectively |
| <a id="ver10"></a>VER10 | [R10](#r10) | A helper takes `x: u8`, checks `assert(x >= 0)` and then evaluates `x + 1` | Report overflow at 255 even after a successful assertion |
| <a id="ver11"></a>VER11 | [R10](#r10) | Two test modules declare `check_remaining` | Bare selector fails with exit 2. A qualified selector checks only the named helper |

##### Numerical cases

| ID | Requirement | Input or condition | Required outcome |
|---|---|---|---|
| <a id="num01"></a>NUM01 | [R04](#r04) | `u8(255) + u8(1)` | Compile error in both build profiles |
| <a id="num02"></a>NUM02 | [R04](#r04) | Dynamic checked add of 255 and 1 in `u8` | `Err`, while explicit wrapping yields 0 and saturation yields 255 |
| <a id="num03"></a>NUM03 | [R04](#r04) | `f32(16777219)` and `f32.try_from(16777219)` | Yield 16777220 and `Err` |
| <a id="num04"></a>NUM04 | [R04](#r04) | Add `i64` and `f32` variables | Reject implicit loss |
| <a id="num05"></a>NUM05 | [R04](#r04) | `7 / 2`, `-7 // 2` and `-7 % 2` | Reject the first, yield -4 and 1 for the others |
| <a id="num06"></a>NUM06 | [R04](#r04) | `v: f32 = 0.1`, `f32(0.1)` and `f32.try_from(0.1)` | The first two round once to the same value. The third returns `Err`. |
| <a id="num07"></a>NUM07 | [R04](#r04) | Add typed `i8` and `u8` values, then separately `f16` and `bf16` values | Infer `i16` and `f32` respectively |
| <a id="num08"></a>NUM08 | [R05](#r05) | Decode `0x01` and `0x7C` in each format | E4M3FN gives 2⁻⁹ and 384. E5M2 gives 2⁻¹⁶ and positive infinity. |
| <a id="num09"></a>NUM09 | [R05](#r05) | Convert 1.0625 and 1.1875 to `f8e4m3fn` | Yield 1.0 and 1.25. `try_from` returns `Err` for both. |
| <a id="num10"></a>NUM10 | [R05](#r05) | Quantize 65,536 with scale 1 | Saturating gives 448 or 57,344. Non-saturating gives NaN or positive infinity, respectively. |
| <a id="num11"></a>NUM11 | [R05](#r05) | `round_trip(300.0)` in 10.3.1 | Clamp 600 to 448 and return 224.0 |
| <a id="num12"></a>NUM12 | [R05](#r05) | Dot `[16, 16]` with itself in `f8e4m3fn` | Accumulate and return 512 in `f32` |
| <a id="num13"></a>NUM13 | [R04](#r04) | Add `int` and `u64` variables, then compare them | Reject the addition without a cast. Compare the mathematical values. |
| <a id="num14"></a>NUM14 | [R04](#r04) | Multiply an `f32` tensor by an `f64` scalar variable | Round the scalar once and keep `f32` elements |
| <a id="num15"></a>NUM15 | [R04](#r04) | Convert an `f64` variable with `i32(x)`, then with `i32(x, mode=floor)` | Reject the first at compile time and accept the second |
| <a id="num16"></a>NUM16 | [R06](#r06) | `sum([1e8, 1.0, -1e8, 1.0])` in `f32` under `@math(strict)` | Return 0.0 from the 10.1 tree |
| <a id="num17"></a>NUM17 | [R06](#r06) | Call an unannotated function that uses `sum` from strict code, then from default code | Use the 10.1 tree in the first call. Permit any order in the second. |
| <a id="num18"></a>NUM18 | [R06](#r06) | Pass a function from `standard` code to the plain `fn` parameter of a `@math(deterministic)` function | Reject the call. Accept it if the parameter names `Deterministic` and the function is in that mode. |
| <a id="num19"></a>NUM19 | [R04](#r04) | `count * 0.5` for an `int` variable `count` | Reject and suggest `f64(count) * 0.5` |
| <a id="num20"></a>NUM20 | [R04](#r04) | `2 ** -1`, then `2 ** n` with `n` equal to -1 at runtime | Reject the first and trap on the second |
| <a id="num21"></a>NUM21 | [R04](#r04) | For a `u8` variable `x` equal to 6, apply `x &= 3`, `x ^= 5`, `x <<= 4`, `x >>= 1` and the vertical-bar form with 1, then `x <<= 8` | Yield 2, 7, 112, 56 and 57. Reject the last because the shift is not below the width. |

##### Tensor and ownership cases

| ID | Requirement | Input or condition | Required outcome |
|---|---|---|---|
| <a id="tns01"></a>TNS01 | [R08](#r08) | Multiply matrices `(3,4)` and `(5,2)` | Compile error when known, preflight failure when dynamic |
| <a id="tns02"></a>TNS02 | [R08](#r08) | Broadcast `(0,3)` with `(1,3)` | Shape `(0,3)`, no element loads |
| <a id="tns03"></a>TNS03 | [R08](#r08) | Write through a repeated-address broadcast view | Reject exclusive view |
| <a id="tns04"></a>TNS04 | [R08](#r08) | Contract shapes `(3,)` and `(3,)` with `@` | Scalar result, no residual vector axis |
| <a id="tns05"></a>TNS05 | [R08](#r08) | Pass shape `(feature: 3, batch: 4)` where `(batch: 4, feature: 3)` is required | Reject and name the mismatched axes |
| <a id="own01"></a>OWN01 | [R11](#r11) | Read an owning tensor after assigning it to another owner | Reject and point to move |
| <a id="own02"></a>OWN02 | [R11](#r11) | Return a view of a local list | Reject with source lifetime |
| <a id="own03"></a>OWN03 | [R11](#r11) | Two mutable contiguous slices ending and starting at the same exclusive boundary | Accept when within bounds |
| <a id="own04"></a>OWN04 | [R11](#r11) | Dynamically overlapping requests to `try_borrow_regions` | Return error before either loan is granted |
| <a id="own05"></a>OWN05 | [R13](#r13) | Drop a partially initialized buffer with two live resources | Exactly two destructions |
| <a id="own06"></a>OWN06 | [R11](#r11) | Retype a binding while its read loan has a later use | Reject at conversion assignment |
| <a id="own07"></a>OWN07 | [R13](#r13) | Weak upgrade racing final strong release | Return a live handle or absence, never a destroyed payload |
| <a id="own08"></a>OWN08 | [R11](#r11) | Retain a loan through a returned view, then resize the source before the view's last use | Reject the resize |
| <a id="own09"></a>OWN09 | [R12](#r12) | Modify an unannotated parameter | Reject and suggest `write`, `copy` or `owned` |
| <a id="own10"></a>OWN10 | [R12](#r12) | Modify `self` in a `public` method that neither declares `write` nor implements a `write` requirement | Reject the body, not its callers |
| <a id="own11"></a>OWN11 | [R11](#r11) | Call a field of type `owned fn() -> unit` twice | Reject the second call as a use after move |
| <a id="own12"></a>OWN12 | [R12](#r12) | Keep a reference argument when the trait method has no `where self borrows` line | Reject the implementation |
| <a id="own13"></a>OWN13 | [R12](#r12) | Assign a field in `public fn init` | Accept it without a `write` marker |
| <a id="own14"></a>OWN14 | [R12](#r12) | Return a view of the argument as `Self.Output` from an implementation of `predict` in OOP.10 | Reject it because the trait declares no `where return borrows x` |
| <a id="own15"></a>OWN15 | [R11](#r11) | Assign 5 to `writer[]`, then assign 5 to `writer`, for a `ref[write int]` | Update the referent, then reject the second assignment as a type change |
| <a id="saf01"></a>SAF01 | [R36](#r36) | Two parallel children write the same element without synchronization | Reject the conflicting access |
| <a id="saf02"></a>SAF02 | [R36](#r36) | Evaluate `p[]` for a raw pointer outside `unsafe` | Reject and point to the dereference |
| <a id="saf03"></a>SAF03 | [R36](#r36) | Write a value, store a flag with `release`, then load the flag with `acquire` in another thread and read the value | A load that sees the flag also sees the value |

##### Object and error cases

| ID | Requirement | Input or condition | Required outcome |
|---|---|---|---|
| <a id="obj01"></a>OBJ01 | [R14](#r14) | Same field inherited unchanged through both sides of a diamond | One field |
| <a id="obj02"></a>OBJ02 | [R12](#r12) | Implement a read requirement by updating an ordinary counter | Reject access escalation |
| <a id="obj03"></a>OBJ03 | [R14](#r14) | Two independent defaults and an unqualified call without a selector | Reject ambiguous call in either trait order |
| <a id="obj04"></a>OBJ04 | [R14](#r14) | `use Database.connect` plus `server.Network.connect()` | The qualified call still invokes Network |
| <a id="obj05"></a>OBJ05 | [R14](#r14) | A declared override without any matching default | Reject spurious override |
| <a id="obj06"></a>OBJ06 | [R14](#r14) | Forward an exclusive method through a read-only dependency | Reject delegation |
| <a id="obj07"></a>OBJ07 | [R14](#r14) | Override `reset` using both qualified defaults in OOP.12 | Each runs once, loss first, without recursion |
| <a id="obj08"></a>OBJ08 | [R14](#r14) | Add an unrelated method to a delegated dependency | The wrapper gains no new public name |
| <a id="obj09"></a>OBJ09 | [R15](#r15) | Declare an external implementation for a foreign trait and foreign component | Reject even if the target has a local alias |
| <a id="obj10"></a>OBJ10 | [R15](#r15) | Apply the OOP.15 example to a type lacking `Width` | Reject the unsatisfied bound |
| <a id="obj11"></a>OBJ11 | [R15](#r15) | Evaluate `Pair[Scalar].width()` and `Pair[Pair[Scalar]].width()` | Select the child then the general body. Return 2 and 4. |
| <a id="obj12"></a>OBJ12 | [R15](#r15) | Two overlapping implementation domains without explicit precedence | Reject in either declaration order |
| <a id="obj13"></a>OBJ13 | [R15](#r15) | A generic function child matches exactly its parent's domain | Reject non-strict specialization |
| <a id="obj14"></a>OBJ14 | [R15](#r15) | Pass a type without `Ordered` to `[T: Numeric + Ordered]` | Reject the unsatisfied bound |
| <a id="obj15"></a>OBJ15 | [R15](#r15) | Implement a local trait for a record and for `i64`, then a foreign trait for `i64` | Accept the first two and reject the third |
| <a id="obj16"></a>OBJ16 | [R15](#r15) | Pass a `Grade` to `[T: Shift]` when a method of `Shift` for `f64` writes `self` | Reject the unsatisfied bound |
| <a id="err01"></a>ERR01 | [R13](#r13) | Early `?` after two registered cleanup actions | Run second then first before returning the error |

##### Task and placement cases

| ID | Requirement | Input or condition | Required outcome |
|---|---|---|---|
| <a id="asy01"></a>ASY01 | [R17](#r17) | Cancel a task after submission while its buffer is borrowed | Keep the buffer protected until finalization |
| <a id="asy02"></a>ASY02 | [R16](#r16) | Spawn with a non-transferable handle onto a migrating executor | Reject capture |
| <a id="asy03"></a>ASY03 | [R16](#r16) | Handle a child's `Err` locally and await a sibling | No automatic sibling cancellation |
| <a id="asy04"></a>ASY04 | [R17](#r17) | Driver starts writing before acknowledgment. The task observes cancellation and queue removal misses | Retain the loan until finalization, discard the output and release once |
| <a id="asy05"></a>ASY05 | [R17](#r17) | Successful, visible device work with cancellation observed before commit, then repeat with the request still pending at commit | Discard the first result. Publish the second once even if the task observes cancellation later |
| <a id="asy06"></a>ASY06 | [R17](#r17) | Driver cannot confirm quiescence and isolation is available | Disable the context, quarantine storage and withhold publication and loan release |
| <a id="asy07"></a>ASY07 | [R16](#r16) | Call an `async fn` as a plain statement | Reject the unused task |
| <a id="asy08"></a>ASY08 | [R17](#r17) | Cancel work in the runtime queue, then cancel work already submitted to a driver without an abort call, whose kernel finishes within the stop timeout | Remove the first and release its loan at once. Keep the second loan until the kernel completes. |
| <a id="asy09"></a>ASY09 | [R17](#r17) | Await the event in ASY06 and drop its output buffer. In a second run read the buffer instead | Return `DeviceError.DeviceLost` within the stop timeout. Leak the memory and let the task group finish. In the second run trap at the read. |
| <a id="asy10"></a>ASY10 | [R17](#r17) | The driver reports a device reset during a kernel and the runtime verifies the teardown | Return `DeviceError.DeviceLost` without quarantine. Accept the buffer again after reinitialization. |
| <a id="pln01"></a>PLN01 | [R18](#r18) | Host inputs at N = 16,000 and 16,001 under 6.4 | CPU at tie, GPU above when eligible |
| <a id="pln02"></a>PLN02 | [R18](#r18) | Hard AMD pin on a runtime with only NVIDIA | `DeviceError.TargetUnavailable` at a fallible boundary, no fallback |
| <a id="pln03"></a>PLN03 | [R17](#r17) | GPU fails after a partial in-place write | Invalidate affected region and prohibit automatic replay |
| <a id="pln04"></a>PLN04 | [R18](#r18) | Project default `hybrid`, entry `target=cpu` and explicit kernel launch | Reject the launch at build time |
| <a id="pln05"></a>PLN05 | [R18](#r18) | Run on an AMD GPU that no packaged image covers | Treat it as unavailable under 6.5 |
| <a id="pln06"></a>PLN06 | [R18](#r18) | Require `target=gpu` on a host whose only Vulkan device is llvmpipe, then set `MEDUSA_DEVICES` to `gpu.nvidia[0]=llvmpipe` | `DeviceError.TargetUnavailable`, then run on it and report `software` |

##### Compute and graphics cases

| ID | Requirement | Input or condition | Required outcome |
|---|---|---|---|
| <a id="gpu01"></a>GPU01 | [R20](#r20) | One lane exits before a required workgroup barrier | Reject divergent barrier |
| <a id="gpu02"></a>GPU02 | [R20](#r20) | Scale 257 values in groups of 256 | Two groups, exactly 257 writes, no out-of-bounds operation |
| <a id="gpu03"></a>GPU03 | [R21](#r21) | Graphics input and output at the same location with incompatible types | Reject pipeline linkage |
| <a id="gpu04"></a>GPU04 | [R21](#r21) | Build the 7.5 pipeline for both Windows backends | Validate SPIR-V and DXIL against the same logical interface and create both pipelines |
| <a id="gpu05"></a>GPU05 | [R21](#r21) | Require `directx12` for a Linux target | Reject the target at build time |
| <a id="gpu06"></a>GPU06 | [R21](#r21) | Supply `@tess_control` without `@tess_eval` | Reject the incomplete tessellation pair |
| <a id="gpu07"></a>GPU07 | [R21](#r21) | Geometry expects lines after triangular tessellation output | Reject the topology mismatch |
| <a id="gpu08"></a>GPU08 | [R21](#r21) | Combine `@mesh` and `@vertex` | Reject mixed pre-raster paths |
| <a id="gpu09"></a>GPU09 | [R21](#r21) | Require a Direct3D 12 mesh pipeline on a device without mesh support | Report `DeviceError.TargetUnavailable` before drawing |
| <a id="gpu10"></a>GPU10 | [R20](#r20) | Run 7.2 with 257 elements through Direct3D 12 compute | Dispatch two groups of 256, write each valid element once and complete the event after device writes |
| <a id="gpu11"></a>GPU11 | [R18](#r18) | Enable two compute backends for one adapter, such as native and Vulkan on NVIDIA | Both variants use the same device, here `gpu.nvidia[0]`. Charge for transfers when storage cannot be shared. |
| <a id="gpu12"></a>GPU12 | [R21](#r21) | Read locations 0 and 2 in a fragment stage whose vertex stage writes 0, 1 and 2 | Create the pipeline on both backends |
| <a id="gpu13"></a>GPU13 | [R21](#r21) | Draw a triangle in the upper left of clip space through Vulkan and Direct3D 12 | Cover the same pixels, in the upper left of both images |
| <a id="gpu14"></a>GPU14 | [R21](#r21) | Build a fragment shader for a Vulkan device that cannot preserve `f32` subnormals | Accept it by default. Exclude the variant under `@math(strict)`. |
| <a id="gpu15"></a>GPU15 | [R21](#r21) | Read clip distances but not the position in a fragment stage whose vertex stage writes both | Create the pipeline on both backends |
| <a id="gpu16"></a>GPU16 | [R20](#r20) | Launch 7.2 with 16,776,961 elements on a device limited to 65,535 groups per axis | Return `Err` before submission and write nothing |
| <a id="gpu17"></a>GPU17 | [R20](#r20) | Use an atomic without an order in device code, then `seq_cst` in a Vulkan shader | Reject the first. Exclude the Vulkan variant for the second. |
| <a id="gpu18"></a>GPU18 | [R20](#r20) | Run 7.2 with 257 elements through Vulkan compute | Dispatch two groups of 256 and write each valid element once |
| <a id="gpu19"></a>GPU19 | [R06](#r06) | Build 7.2 for a Vulkan device that cannot preserve `f32` subnormals, first in `standard` mode, then under `@math(strict)` | Accept the first and show subnormal flushing in the execution plan. Exclude the variant for the second. |

##### Library and interoperation cases

| ID | Requirement | Input or condition | Required outcome |
|---|---|---|---|
| <a id="lib01"></a>LIB01 | [R25](#r25) | Empty `sum`, empty `try_mean` and dynamic sample variance with one observation | Zero, `Err` and a trap, respectively |
| <a id="lib02"></a>LIB02 | [R25](#r25) | `mean([2.0, 4.0])`, population and sample variance | 3.0, 1.0, 2.0 |
| <a id="lib03"></a>LIB03 | [R25](#r25) | Reduce shape `(2, 3)` on axis `-1` with `keepdims=True` | Shape `(2, 1)` |
| <a id="lib04"></a>LIB04 | [R26](#r26) | Fuse or split a random operation with fixed seed, stream, epoch and draw indices | Preserve every output draw |
| <a id="lib05"></a>LIB05 | [R25](#r25) | `mean` of 16,777,217 `f32` values, one of them 16,777,216 and the rest zero | Return 0.99999994 without a trap |
| <a id="ad01"></a>AD01 | [R27](#r27) | Scalar `b` broadcast into three outputs, loss is their sum | Gradient with respect to `b` equals 3 |
| <a id="ffi01"></a>FFI01 | [R24](#r24) | Reuse a consumed external tensor capsule | Reject before second transfer |
| <a id="ffi02"></a>FFI02 | [R24](#r24) | Python calls an exported function that returns `Err`, then one that traps | Raise a Python exception, then abort the process |
| <a id="ffi03"></a>FFI03 | [R37](#r37) | Bind a C function that returns `long` as `c_long` and build for both hosts | `i64` on Linux and `i32` on Windows |
| <a id="ffi04"></a>FFI04 | [R37](#r37) | Use `int` in an `extern "C"` signature | Warn and suggest `c_int` or `i64` |
| <a id="ffi05"></a>FFI05 | [R37](#r37) | Load a SafeTensors file with a byte range past its end | Reject before reading tensor data |
| <a id="ffi06"></a>FFI06 | [R37](#r37) | Call `each_index` in 9.1.1 from C with a count of 5 and a callback that returns 7 on its third call | Invoke the callback three times and return 7 |

##### Compile-time and dynamic execution cases

| ID | Requirement | Input or condition | Required outcome |
|---|---|---|---|
| <a id="mod01"></a>MOD01 | [R22](#r22) | A compile-time function reads the ambient clock | Reject as an undeclared runtime effect |
| <a id="mod02"></a>MOD02 | [R39](#r39) | `import std.math`, then use `math.sqrt(x)` and the prelude function `std(values)` | Resolve both without a conflict |
| <a id="mod03"></a>MOD03 | [R39](#r39) | Two module paths that differ only in case | Reject, also on Linux where both files can exist |
| <a id="mod04"></a>MOD04 | [R39](#r39) | A new version changes a `read` parameter to `owned` | Report a breaking change |
| <a id="mod05"></a>MOD05 | [R39](#r39) | Build B.1 and B.2 with the compiler running on Windows, then on Linux | The same diagnostics, public interfaces and program output |
| <a id="jit01"></a>JIT01 | [R19](#r19) | Run 6.6 under `@math(strict)` with JIT disabled, then with a matching specialization | Same result and access contract |
| <a id="jit02"></a>JIT02 | [R19](#r19) | Change a cached stride guard or exhaust the compilation budget | Use a legal baseline without replaying side effects |
| <a id="jit03"></a>JIT03 | [R19](#r19) | Warm the JIT cache before a deterministic call | Keep the fixed baseline schedule |
| <a id="mac01"></a>MAC01 | [R22](#r22) | A macro introduces a second live mutable loan | Reject after expansion and identify the invocation |
| <a id="mac02"></a>MAC02 | [R22](#r22) | A provider exceeds the expansion limit or lacks authorization | Reject without publishing its output |
| <a id="evl01"></a>EVL01 | [R23](#r23) | Run `calculate()` in 8.5 with evaluation enabled and JIT disabled | `Ok(49)` |
| <a id="evl02"></a>EVL02 | [R23](#r23) | Define a fragment containing a type error | Return `Err` and expose none of its names |
| <a id="evl03"></a>EVL03 | [R23](#r23) | Evaluated source requests a foreign call | Reject before executing it |

##### Distributed cases

| ID | Requirement | Input or condition | Required outcome |
|---|---|---|---|
| <a id="dst01"></a>DST01 | [R29](#r29) | Two ranks contribute scalar gradients `[2, 4]` and `[12]` | Global sum 18, count 3, mean 6 |
| <a id="dst02"></a>DST02 | [R28](#r28) | Ranks call different collectives at the same sequence number | Fail the group and discard partial results |
| <a id="dst03"></a>DST03 | [R29](#r29) | A rank fails before the checkpoint manifest commits | Restore the previous committed step into a new generation |
| <a id="dst04"></a>DST04 | [R29](#r29) | One rank reports a nonfinite gradient | Every rank skips the update |
| <a id="dst05"></a>DST05 | [R28](#r28) | Reduce FP8 contributions with encoded values 2 and 4 and scales 0.5 and 2 | Decode first, then return the `f32` sum 9 |
| <a id="dst06"></a>DST06 | [R28](#r28) | Start two `all_reduce` calls of equal shape in opposite orders on two ranks | Pair them by call order and return both correct sums |
| <a id="dst07"></a>DST07 | [R28](#r28) | Call collectives on one group from two concurrent tasks | Reject the conflicting access to the group |
| <a id="dst08"></a>DST08 | [R28](#r28) | Call `all_reduce` on 1e8, 1, -1e8 and 1 as `f32` across four ranks in `standard` mode | Return identical bits to every rank |

##### Compiler interface and builder cases

| ID | Requirement | Input or condition | Required outcome |
|---|---|---|---|
| <a id="abi01"></a>ABI01 | [R35](#r35) | Pass an unsupported IR or C ABI version to the native backend | Reject before lowering or taking ownership of buffers |
| <a id="abi02"></a>ABI02 | [R35](#r35) | C++ reports an object or image that drops a required bounds guard | Rust rejects it before packaging or loading |
| <a id="abi03"></a>ABI03 | [R35](#r35) | Compile the UI.2 program for CPU compute with software rendering | Use the Rust front end and C++ host backend. Require no GPU image. |
| <a id="bld01"></a>BLD01 | [R07](#r07) | Evaluate `total()` in 1.21 | Add 1, 2, 3 and 4 once each, then return 10 |
| <a id="bld02"></a>BLD02 | [R07](#r07) | Assign a local, then use it in a bare child expression | Emit only the bare child |
| <a id="bld03"></a>BLD03 | [R07](#r07) | Supply a string child to `Total` or attach a suite to a scalar call | Reject at the child or head respectively |
| <a id="bld04"></a>BLD04 | [R07](#r07) | Propagate failure before the last child | Drop initialized values without calling `finish` or emitting the incomplete builder |
| <a id="bld05"></a>BLD05 | [R07](#r07) | A builder keeps a reference to a child local beyond the block | Reject the escaping loan |
| <a id="bld06"></a>BLD06 | [R07](#r07) | Compose layers with statically incompatible feature counts | Reject the second layer before training |
| <a id="bld07"></a>BLD07 | [R07](#r07) | Add a layer that changes the feature count inside a `Sequential` loop | Reject the loop body |

##### UI and packaging cases

| ID | Requirement | Input or condition | Required outcome |
|---|---|---|---|
| <a id="ui01"></a>UI01 | [R30](#r30) | Click `+`, `+`, `-` and `Reset` in UI.2 | Display 1, 2, 1 and 0 in order |
| <a id="ui02"></a>UI02 | [R30](#r30) | Bind two write handlers during a read render | Store action identities and acquire one write loan per dispatch |
| <a id="ui03"></a>UI03 | [R30](#r30) | Replace the target before delivery of a queued action | Drop the stale action even if the key is reused |
| <a id="ui04"></a>UI04 | [R30](#r30) | Reorder keyed siblings, then attempt duplicate keys | Preserve state and focus on reorder. Reject the duplicate tree before commit. |
| <a id="ui05"></a>UI05 | [R31](#r31) | Change only the text color | Repaint without remeasuring the widget |
| <a id="ui06"></a>UI06 | [R31](#r31) | On Windows omit `graphics`, then explicitly select Vulkan | Prefer compatible Direct3D 12 first, then honor the explicit Vulkan choice |
| <a id="ui07"></a>UI07 | [R31](#r31) | Request a mandatory GPU shader on a software-only system | Fail before presenting a partial frame |
| <a id="ui08"></a>UI08 | [R31](#r31) | Animate for zero duration | Show the endpoint on the first sample |
| <a id="ui09"></a>UI09 | [R32](#r32) | Move a node on the canvas, then change a model parameter | Run no computation for the move. Invalidate the model and its dependents for the edit. |
| <a id="ui10"></a>UI10 | [R32](#r32) | Connect ports of incompatible known shapes | Reject the edit and retain the valid graph |
| <a id="ui11"></a>UI11 | [R33](#r33) | Close a window while a worker and a plot submission are active | Cancel, drain and release retained resources once |
| <a id="ui12"></a>UI12 | [R30](#r30) | Activate a focused enabled button through its accessibility action | Invoke the same handler once as for pointer activation |
| <a id="ui13"></a>UI13 | [R31](#r31) | A plot contains one nonfinite sample | Break the line at that index and retain original source indices |
| <a id="ui14"></a>UI14 | [R33](#r33) | A background GPU write precedes an interactive read | Preserve the dependency and visibility transition regardless of priority |
| <a id="ui15"></a>UI15 | [R30](#r30) | Render a parent again with a new input for a mounted child | Replace the input and keep the child's `@state` fields |
| <a id="ui16"></a>UI16 | [R30](#r30) | Insert a conditional sibling above an unkeyed text field | Keep the field's mount, text and focus |
| <a id="ui17"></a>UI17 | [R30](#r30) | Click `Select` in the third row of the UI.4 example | Call `select` once with the identifier of the third row |
| <a id="ui18"></a>UI18 | [R33](#r33) | Finish a job while its window closes and its progress is undelivered | Release both payloads once without blocking the worker |
| <a id="ui19"></a>UI19 | [R33](#r33) | Open a second window from a handler, then close the first | Keep the event loop running until the second closes |
| <a id="ui20"></a>UI20 | [R31](#r31) | On Linux omit `graphics` in a Wayland session without an X11 server, then remove every GPU driver | Open the window with Vulkan, then with software |
| <a id="ui21"></a>UI21 | [R31](#r31) | Hide a Wayland window during an animation, then close it | Pause rendering, keep handling events and close without waiting for a frame callback |
| <a id="pkg01"></a>PKG01 | [R34](#r34) | Change dependency content without changing the locked hash | Fail verification before extraction |

##### Platform and tool cases

| ID | Requirement | Input or condition | Required outcome |
|---|---|---|---|
| <a id="tgt01"></a>TGT01 | [R40](#r40) | Set `profile = "core"` and reach `print` | Reject and show the call path |
| <a id="tgt02"></a>TGT02 | [R40](#r40) | Package a Linux program that needs a glibc symbol newer than 2.34 | Reject and name the symbol |
| <a id="tgt03"></a>TGT03 | [R40](#r40) | Build B.1 for `x86_64-windows` on a Linux host | The program prints the B.1 output on Windows |
| <a id="tgt04"></a>TGT04 | [R40](#r40) | Add `overflow` to a build profile | Report an unknown key and exit 2 |
| <a id="cli01"></a>CLI01 | [R38](#r38) | Return 256 from `main` as a constant, then as a runtime value | Reject the constant. Report the runtime value and exit with 255. |
| <a id="cli02"></a>CLI02 | [R38](#r38) | Use `medusa run` on a program that traps on Linux | Report `SIGABRT` and exit with 134 |
| <a id="cli03"></a>CLI03 | [R38](#r38) | Run one passing, one failing and one trapping test | Report all three results and exit 1 |
| <a id="cli04"></a>CLI04 | [R38](#r38) | Run a test whose target is missing | Report it as skipped |
| <a id="cli05"></a>CLI05 | [R38](#r38) | Run `medusa test percent`, then repeat with a name that matches no test | Run only tests with `percent` in their file path or name, then exit 2 |
| <a id="cli06"></a>CLI06 | [R38](#r38) | Run `check`, then `build`, on a package whose only type error is in a test | `check` reports the error and exits 1. `build` succeeds and leaves the test out. |
| <a id="evd01"></a>EVD01 | [R42](#r42) | A GPU case passes only on a simulator or software device | Report that level and keep the case deferred |
| <a id="evd02"></a>EVD02 | [R42](#r42) | Change a backend after its cases passed on hardware | Defer the affected cases until they pass again |

#### B.4 Diagnostics

Example diagnostics for OWN06, OBJ03 and VER03. Codes are illustrative.

```text
M3102  Cannot replace num while old borrows it
  loan begins    old = borrow read num
  replacement    num = f32(num)
  last use       print(old)
  suggestion     Move the conversion after the last use of old.

M4210  Two traits provide reset
  candidates     LossTracker.reset and AccuracyTracker.reset
  suggestion     Qualify this call, select one method with use,
                 or define an override that invokes both in the intended order.

M7101  Counterexample for tests.percent.check_remaining
  input          p = Percent(0)
  call           remaining(p) returned 0
  failed         assert(p + remaining(p) == 100)
  actual         0 + 0 == 100 is false
```

### Appendix C. Revision history

All versions are drafts. Decision letters identify recorded selections. The normative sections supersede earlier examples and option labels.

| Version | Date | Change |
|---|---|---|
| 0.7.5 | 2026-12-23 | Added conversions between `char` and integers, with case VAL07. |
| 0.7.4 | 2026-12-23 | Added the compound assignments `&=`, `^=`, `<<=`, `>>=` and the vertical-bar form. Let a one-scalar string literal take type `char` from context and added `char(text)`. Added NUM21, VAL05 and VAL06. |
| 0.7.3 | 2026-12-23 | Added gate 11, a compiler that runs on Windows, as the last gate, with case MOD05. |
| 0.7.2 | 2026-12-23 | Final consistency pass with two independent readings. Separated a driver-reported device loss from quarantine and made access to quarantined storage trap. Defined the device map and evidence variables, the build profile names and the required package keys. Tied each deferred check to a gate. Gates 1 to 4 have none. Moved exported C functions to R37. Let parameters and locals hide function and prelude names. Defined `value` in predicates and built-in option words. Corrected ASY01, ASY08, ASY09, MOD03, ABI02, PLN06 and the `join_status` example. Added TYP06, ASY10 and FFI06. |
| 0.7.1 | 2026-12-22 | Accepted O01 to O03 as D09 to D11: `DeviceLost` with a stop timeout, Vulkan compute, and gates 1 to 4 as the first release. Assigned every case to a gate. Defined test discovery, name filters, asynchronous tests and their exclusion from builds. Added the missing traits, error types and namespaces to the prelude, a rule for selecting software devices and the missing AMD repeat checks. Extended the device model with the lost-device path. |
| 0.7.0 | 2026-12-22 | Made development Linux-first, with evidence levels, provisional gates and a list of deferred hardware checks. Split Gates 7 and 10 by platform. Recorded open decisions O01 to O03. Defined platform baselines, Wayland behavior, exit statuses, C type names, `@link`, `@test`, `@bench` and the missing manifest keys, and removed the `overflow` key. Added dereference with `[]`, named-axis syntax, tuple indexing, integer power rules and the full prelude list. Reserved `shared` and `weak`, freed `step` as an identifier and fixed documentation block endings. Required explicit orders for device atomics, a runtime-owned device queue and use of every task. Mapped every clause to a requirement through R36 to R42. |
| 0.6.0 | 2026-12-22 | Defined automatic safety checks, optional `check --prove` properties, inspection reports and verification evidence. Ordered device output publication against cancellation. Added compiler and runtime verification gates and conformance cases. Organized the design into architecture views and linked the requirements to their detailed clauses and tests. |
| 0.5.0 | 2026-12-16 | Required explicit `write` access and body-independent access on `public` declarations. Made conversions to floating types round and lengths signed. Added the `standard` default and `shader` math modes, inherited by callees. Added explicit borrow and effect contracts, callable types, combined bounds, trait implementations for all types, typed builders, exported C and Python functions and image targets. Fixed collective numbering, large counts, shader linkage and clip space. Defined widget inputs and state, closures in action slots, background jobs and multiple windows. Supersedes 1.2.5 C, 1.2.6 B, 1.2.7 C, 3.2 D, OOP.6 C and OOP.7 C where they differ. |
| 0.4.0 | 2026-12-16 | Added declarative blocks, native UI, plots and visual graphs. Defined the Rust/C++ compiler handoff, verification and UI lowering. |
| 0.3.0 | 2026-12-16 | Specified DirectX 12, FP8, JIT, runtime evaluation, procedural macros, external and conditional trait implementations, specialization precedence, additional shader stages, distributed training and the Rust/C++ compiler. |
| 0.2.2 | 2026-12-16 | Limited feature lists to this edition and specified the reference toolchain languages and code generation targets. |
| 0.2.1 | 2026-12-16 | Reconciled grammar, numeric conversions, access, cleanup, dispatch, execution policy and reductions. Added boundary cases. |
| 0.2.0 | 2026-12-16 | OOP.12 D. Completed delegated rules including 3.8–3.12, OOP.13–OOP.14, chapters 4–12 and appendices. |
| 0.1.25 | 2026-12-16 | OOP.11 D. Read defaults and grouped receiver access. |
| 0.1.24 | 2026-12-16 | OOP.10 D. Explicit trait conformance, associated members, composition and dispatch. |
| 0.1.23 | 2026-12-16 | OOP.9 C. Field conflict resolution and projections. |
| 0.1.22 | 2026-12-08 | 2.2.1 D. Indented refinement predicates supersede the equals form. |
| 0.1.21 | 2026-12-08 | 2.2.1 E and 1.N2. Initial refinement syntax and standalone statistics. |
| 0.1.20 | 2026-12-08 | 1.2.2a. Colon-delimited annotations. |
| 0.1.19 | 2026-12-08 | 1.N1. Lowercase built-ins and `str`. |
| 0.1.18 | 2026-12-08 | OOP.5.1 D. Individual and grouped visibility. |
| 0.1.17 | 2026-12-08 | OOP.8 C. Record extension. |
| 0.1.16 | 2026-12-08 | OOP.7 C. Method classification. |
| 0.1.15 | 2026-12-08 | OOP.6 C. Implicit receivers and bound methods. |
| 0.1.14 | 2026-12-08 | OOP.5 C. Visibility and field access. |
| 0.1.13 | 2026-12-08 | OOP.4 C. Deterministic cleanup. |
| 0.1.12 | 2026-12-08 | OOP.N1. `component` and `trait` terminology. |
| 0.1.11 | 2026-12-08 | OOP.3 C. Constructors. |
| 0.1.10 | 2026-12-08 | OOP.2 C. Record-backed component state. |
| 0.1.9 | 2026-12-08 | OOP.1. Data and behavior separation. |
| 0.1.8 | 2026-12-08 | 3.7 C. Explicit sharing. |
| 0.1.7 | 2026-12-08 | 3.6 C. Partial moves. |
| 0.1.6 | 2026-12-08 | 3.5 D. Region checks. |
| 0.1.5 | 2026-12-08 | 3.4 C. Lifetime inference. |
| 0.1.4 | 2026-12-08 | 3.3 C. Explicit borrow syntax. |
| 0.1.3 | 2026-12-08 | 3.2 D. Parameter access inference. |
| 0.1.2 | 2026-12-08 | 3.1 D. Type-defined assignment. |
| 0.1.1 | 2026-12-08 | 2.11 C. Definite initialization. |
| 0.1.0 | 2026-12-08 | Chapters 0–2 through 2.10. Targets, syntax and types. |

Initial selections were A for 1.1, 1.2.1 and 1.7.1, B for 1.2.6 and 1.3, D for 1.2.4, and C for 1.2.2, 1.2.3, 1.2.5, 1.2.7, 1.4–1.20 and 2.1–2.10. The custom binding rules in 1.2 and amendments to ranges, strings and comments take precedence.
