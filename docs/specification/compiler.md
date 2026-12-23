# Reference compiler (12.1, 12.3)

Part of the [Medusa specification](../specification.md). Clause numbers are fixed.

### 12. Implementation and release gates

Requirements · FR-9 · FR-10 · FR-35 · FR-42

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
| Link and load | Rust checks the returned metadata against the submitted plan. Reject missing guards, changed access, unsupported features and incompatible bindings. Guards are compared as LLVM receives them. What LLVM does afterwards is trusted and covered by differential tests ([formats](contracts.md#between-rust-and-c)). Publish only complete, validated artifacts. Release native output through the originating library. |

A backend may optimize within the submitted contract. It must report an unsupported variant to the planner before any alternative is selected. Apply 6.5 for mandatory targets. A JIT failure can reuse a checked baseline under 6.6. Both paths preserve the original source location in diagnostics.

##### 12.1.2 UI compilation example

In UI.2, Rust resolves `Column` and `Row` to builder operations and checks that `Counter.render` returns an owned `View`. It records the dependency on `state.count` and validates each `Action[unit]` entry. A write handler acquires its receiver at dispatch (UI.4). No mutable reference to `Counter` crosses the compiler interface.

C++ lowers the checked host operations and event entry points to x86-64 code. It compiles reachable graphics programs for the selected backends. Rust packages the host code, images and binding maps. The UI runtime applies input and tree updates on the owner thread. A rendered loss chart and a training kernel may share a device only under the memory and visibility rules of 7.3.

##### 12.1.3 Verification evidence

Generate obligations from typed operations, following the approach in [Rattle](https://github.com/anthropics/rattle/blob/main/rattle/README.md). Record each condition with its operation ID, source span, supporting facts and dependencies for 11.2.2. Start with integer intervals, equalities and branch conditions. Share facts with the shape and loan analyses. Keep ordinary checking independent of optional proof search.

Before removing a guard, validate the reasoning against the current IR and the operation's exact semantics. A solver may propose evidence. A separate checker must validate that evidence before the compiler relies on it. On failure, apply 2.12. Recheck affected conditions after transformations. A backend cannot drop a guard required by the submitted plan (12.1.1). Apply the same rules to CPU, device and JIT variants.

For 11.2.1, check the helper and all calls in the selected body using typed IR. Exhaustive evaluation may cover small domains such as the 101 values of `Percent`. For symbolic checks, validate coverage of every legal input and path. Replay a proposed counterexample in the checked evaluator before reporting it. Report `inconclusive` if the evidence cannot be validated and no other verdict is established. Keep the proof engine and its dependencies out of application binaries.

#### 12.3 Verification and performance

Run positive, compile-fail, differential, property and fault-injection tests in development and release builds. Include overlapping views, storage reuse, cancellation at submission boundaries and noncoherent transfers. Report each device result with its evidence level (12.2.1). Exercise the compiler interface with incompatible schemas, malformed metadata and failed backend verification. Compare UI state and accessibility snapshots across renderers. Measure input latency and frame times during concurrent training.

Compare CPU, pinned GPU and hybrid execution against a reference with equivalent algorithms, kernels, precision, weights, batch sizes, layouts and input residency. Report AOT build time, cold startup, JIT compilation, warm cache hits and steady state separately. For distributed runs report rank count, interconnect, communication time and global samples per second. End-to-end timing includes transfers and final synchronization. Report sample count, median, tail latency, throughput, peak memory and variability. Include workloads dominated by launch or transfer costs.

##### 12.3.1 Checking compiler rules and runtime protocols

Run these checks in the reference compiler and runtime continuous integration (CI) jobs. Application packages require no proof tools or model files.

- Use [Lean 4](https://lean-lang.org/doc/reference/latest/Tactic-Proofs/) for reusable compiler rules. Start with the index bound for `0 to N` under 1.7.1, including `N = 0` and the maximum `int`. Record the assumptions and test the corresponding IR transformation against the reference evaluator. A checked theorem covers its stated model only.
- Use TLA+ and [TLC](https://lamport.azurewebsites.net/tla/tools.html) for device cancellation. Run the [single-operation model](models/DeviceLoan.tla) with its [configuration](models/DeviceLoan.cfg). Check loan retention, release exactly once at finalization, both cancellation orderings in 5.3 and completion of every cancelled task even if the driver hangs. Each configuration in `models/defects/` plants one defect and must fail ([list](device-protocol.md#what-the-model-checks)). Replay the orderings against a simulated driver (ASY04–ASY06 and ASY09). Record the model bounds and keep the hardware tests in 12.3.
- Measure cold and incremental checking time with and without optional property checking. Report remaining guards, inconclusive results and any source edits required for B.1 and B.2. Separate compiler checking time from code generation and runtime costs.

### Evidence for one operation

**C4 level 4 · Logical records in the safety checker.** This design sketch names the data required by [§12.1.3](compiler.md#1213-verification-evidence). An arrow is a reference. Multiplicities count records. The sketch leaves field encoding and native layout to the implementation.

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

In [§7.2](kernels.md#72-compute-entry-points), the source branch supplies the fact `i < N` for one indexed write. Removing a redundant bounds validation inside that branch still leaves the branch itself in force. A separate obligation covers physical disjointness. The [inspection report](tools.md#1122-inspecting-safety-conditions) identifies the relevant body or specialization.
