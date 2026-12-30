# Which clauses each requirement covers

Part of the [Medusa specification](../specification.md). A clause is binding even when it has no example of its own. 0.1 and OOP.N1 only define terms. When a requirement changes, look at its clauses, the interfaces that they touch (11.4) and its [cases](cases.md) together. FR-50 to FR-56 name their clauses in the main document.

| Requirement | Clauses |
|---|---|
| FR-1 | [1.1](syntax.md#11-block-structure), [1.2.2](syntax.md#122-type-annotations)–[1.2.2a](syntax.md#122a-annotation-syntax), [1.3](syntax.md#13-function-declarations), [1.5](syntax.md#15-arguments-and-defaults), [1.8](syntax.md#18-pattern-matching)–[1.9](syntax.md#19-operators), [1.12](syntax.md#112-comments-and-documentation), [1.15](syntax.md#115-indexing-and-slicing), [A](grammar.md#appendix-a-core-grammar) |
| FR-2 | [1.7.1](syntax.md#171-ranges) |
| FR-3 | [1.2](syntax.md#12-variables-and-constants), [1.2.1](syntax.md#121-type-transitions), [1.4](syntax.md#14-returns), [1.6](syntax.md#16-scope-and-shadowing)–[1.7](syntax.md#17-control-flow), [1.13](syntax.md#113-destructuring), [1.17](syntax.md#117-optional-values), [2.1](types.md#21-aliases-and-distinct-types)–[2.3](types.md#23-enumerations-and-unions), [2.8](types.md#28-casting-and-reflection), [2.10](types.md#210-inference) |
| FR-4 | [1.2.3](syntax.md#123-numeric-types-and-literals)–[1.2.6](syntax.md#126-implicit-numeric-promotion), [1.9](syntax.md#19-operators)–[1.10](syntax.md#110-division-and-modulo) |
| FR-5 | [1.2.8](syntax.md#128-fp8-formats-and-arithmetic), [10.1](library.md#101-reductions-and-statistics), [10.3.1](library.md#1031-scaled-fp8-conversion) |
| FR-6, FR-43 | [1.2.7](syntax.md#127-floating-point-arithmetic), [3.2.1](ownership.md#321-explicit-contracts), [7.7](kernels.md#77-graphics-backends), [10.1](library.md#101-reductions-and-statistics) |
| FR-7 | [1.21](syntax.md#121-declarative-blocks), [3.12](ownership.md#312-destruction-and-outstanding-work) |
| FR-8 | [2.4](types.md#24-tensor-shape-typing)–[2.7](types.md#27-device-aware-types), [3.5](ownership.md#35-disjoint-access) |
| FR-9 | [2.12](types.md#212-automatic-verification), [11.2.2](tools.md#1122-inspecting-safety-conditions), [12.1.3](compiler.md#1213-verification-evidence) |
| FR-10 | [4.1](errors.md#41-failure-categories), [11.2.1](tools.md#1121-checking-a-property), [11.3](tools.md#113-resolution-and-reproducibility), [12.1.3](compiler.md#1213-verification-evidence) |
| FR-11 | [1.20](syntax.md#120-closures), [3.1](ownership.md#31-assignment), [3.3](ownership.md#33-borrowing)–[3.6](ownership.md#36-partial-moves), [3.8](ownership.md#38-rebinding-captures-and-invariants), [3.10](ownership.md#310-storage-allocation-and-pinning) |
| FR-12 | [3.2](ownership.md#32-function-parameter-access-contracts), [3.2.1](ownership.md#321-explicit-contracts), [OOP.3](objects.md#oop3-construction), [OOP.6](objects.md#oop6-instance-methods), [OOP.10](objects.md#oop10-traits-and-capability-interfaces)–[OOP.11](objects.md#oop11-access-for-required-trait-methods) |
| FR-13 | [2.11](types.md#211-initialization), [3.7](ownership.md#37-shared-ownership), [3.12](ownership.md#312-destruction-and-outstanding-work), [OOP.4](objects.md#oop4-cleanup), [4.2](errors.md#42-propagation-and-matching)–[4.3](errors.md#43-failure-boundaries) |
| FR-14 | [OOP.1](objects.md#oop1-foundational-model)–[OOP.2](objects.md#oop2-record-backed-component-state), [OOP.5](objects.md#oop5-encapsulation)–[OOP.5.1](objects.md#oop51-visibility-syntax), [OOP.7](objects.md#oop7-type-associated-methods)–[OOP.9](objects.md#oop9-field-conflicts-and-projection), [OOP.12](objects.md#oop12-overrides-and-independent-trait-implementations)–[OOP.13](objects.md#oop13-composition-and-delegation) |
| FR-15, FR-44 | [1.19](syntax.md#119-overloads), [2.9](types.md#29-generics-and-polymorphism), [OOP.14](objects.md#oop14-dispatch-and-type-values)–[OOP.16](objects.md#oop16-user-defined-specialization-precedence) |
| FR-16 | [5.1](concurrency.md#51-tasks-and-scopes)–[5.2](concurrency.md#52-threads-and-parallelism) |
| FR-17 | [5.3](concurrency.md#53-cancellation-transfers-and-buffers), [6.5](routing.md#65-fallback-and-failure), [7.3](kernels.md#73-memory-synchronization-and-hazards) |
| FR-18, FR-45 | [0.2](targets.md#02-target-platforms)–[0.3](targets.md#03-compilation-and-execution), [6.1](routing.md#61-selection-policy)–[6.5](routing.md#65-fallback-and-failure), [11.1](tools.md#111-project-format) |
| FR-19 | [0.3](targets.md#03-compilation-and-execution), [6.6](routing.md#66-just-in-time-specialization) |
| FR-20, FR-46 | [0.2](targets.md#02-target-platforms), [5.4](concurrency.md#54-shared-memory-and-channels), [7.1](kernels.md#71-shared-device-subset)–[7.4](kernels.md#74-device-diagnostics) |
| FR-21 | [0.2](targets.md#02-target-platforms), [1.2.7](syntax.md#127-floating-point-arithmetic), [7.5](kernels.md#75-graphics)–[7.7](kernels.md#77-graphics-backends), [11.1](tools.md#111-project-format) |
| FR-22 | [8.2](modules.md#82-compile-time-operations-and-reflection), [8.4](modules.md#84-procedural-macros), [11.3](tools.md#113-resolution-and-reproducibility) |
| FR-23 | [8.5](modules.md#85-runtime-source-evaluation) |
| FR-24 | [4.1](errors.md#41-failure-categories), [9.2](interop.md#92-python-and-array-exchange) |
| FR-25 | [10.1](library.md#101-reductions-and-statistics) |
| FR-26 | [6.2](routing.md#62-plan-construction), [10.3](library.md#103-arrays-tables-and-random-streams) |
| FR-27 | [10.4](library.md#104-automatic-differentiation) |
| FR-28 | [10.1](library.md#101-reductions-and-statistics), [10.6](library.md#106-distributed-training) |
| FR-29 | [10.5](library.md#105-training-and-evaluation)–[10.6](library.md#106-distributed-training) |
| FR-30 | [UI.2](ui.md#ui2-declarative-hierarchy)–[UI.4](ui.md#ui4-events-and-ownership), [UI.7](ui.md#ui7-standard-widgets), [UI.14](ui.md#ui14-accessibility-and-internationalization) |
| FR-31 | [UI.5](ui.md#ui5-layout-and-positioning)–[UI.6](ui.md#ui6-styles-and-themes), [UI.8](ui.md#ui8-windows-and-displays)–[UI.11](ui.md#ui11-scientific-visualization), [UI.15](ui.md#ui15-custom-widgets-and-shaders) |
| FR-32 | [UI.12](ui.md#ui12-visual-node-graphs) |
| FR-33 | [5.3](concurrency.md#53-cancellation-transfers-and-buffers), [7.3](kernels.md#73-memory-synchronization-and-hazards), [UI.8](ui.md#ui8-windows-and-displays), [UI.13](ui.md#ui13-asynchronous-work-and-priorities), [UI.16](ui.md#ui16-resource-lifetime-and-performance) |
| FR-34 | [11.3](tools.md#113-resolution-and-reproducibility) |
| FR-35, FR-47 | [12.1](compiler.md#121-hybrid-reference-compiler)–[12.1.3](compiler.md#1213-verification-evidence) |
| FR-36 | [3.9](ownership.md#39-interior-mutation-and-synchronization), [3.11](ownership.md#311-representation-pointers-and-unsafe-operations), [5.4](concurrency.md#54-shared-memory-and-channels) |
| FR-37 | [9.1](interop.md#91-native-boundary)–[9.1.1](interop.md#911-exported-functions), [9.3](interop.md#93-model-exchange) |
| FR-38 | [8.1](modules.md#81-packages-imports-and-visibility), [11.2](tools.md#112-command-contract), [11.2.3](tools.md#1123-declaring-tests-and-benchmarks) |
| FR-39, FR-48 | [1.N2](syntax.md#1n2-prelude), [8.1](modules.md#81-packages-imports-and-visibility), [8.3](modules.md#83-attributes-and-documentation), [11.4](tools.md#114-compatibility-and-distribution) |
| FR-40, FR-49 | [0.2](targets.md#02-target-platforms), [0.4](targets.md#04-runtime-profiles), [10.2](library.md#102-library-boundaries), [UI.1](ui.md#ui1-architecture), [11.1](tools.md#111-project-format) |
| FR-41 | [1.N1](syntax.md#1n1-built-in-names), [1.11](syntax.md#111-strings), [1.14](syntax.md#114-collections)–[1.16](syntax.md#116-comprehensions), [1.18](syntax.md#118-equality-and-identity) |
| FR-42 | [12.2](gates.md#122-implementation-sequence)–[12.3.1](compiler.md#1231-checking-compiler-rules-and-runtime-protocols) |
| FR-58 | [3.13](ownership.md#313-linear-types) |
| FR-59 | [4.4](errors.md#44-cleanup-after-a-failure) |
| FR-60 | [11.2.4](tools.md#1124-generated-tests) |
| FR-61, FR-65 | [11.2.5](tools.md#1125-budgets-and-saved-measurements) |
| FR-62 | [11.2.6](tools.md#1126-repeating-the-order-of-tasks) |
| FR-63 | [5.1.1](concurrency.md#511-racing-and-time-limits) |
| FR-64 | [11.2.7](tools.md#1127-comparing-targets) |
| FR-66 | [10.2.1](library.md#1021-services-that-a-test-can-replace) |
| FR-67 | [11.2.8](tools.md#1128-running-only-affected-tests) |
| FR-68 | [UI.17](ui.md#ui17-changing-a-running-interface) |
