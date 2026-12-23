# Design Record

Milestone A: CPU programs and NVIDIA compute. The design itself is part 2 of the [specification](../../docs/specification.md). This record names only what the release adds.

Interface: visual
The website and the VS Code extension are the visual part. They share syntax scopes; the editor supplies its own colors and controls.

- [Style guide](../../docs/style-guide.md) · [Wide preview](../../docs/style-guide.png) · [Narrow preview](../../docs/style-guide-narrow.png). Section 12 identifies additions to the binding original.

- Flows: [section 5](../../docs/specification.md#5-main-flows-and-rules)
- Parts, layout of the repository, calls: [section 7](../../docs/specification.md#7-parts-and-interfaces)
- Exact formats and interfaces: [contracts](../../docs/specification/contracts.md)
- Names of the standard library: [names](../../docs/specification/standard-library.md)
- Decisions of this step: D-18 to D-25. A second agent argued against the five large ones and tested several claims on the workstation. All five stayed. Changed after it: guards are compared before optimization, the clock for stuck device work has its own thread, floating constants cross as bit patterns, lowering runs in a child process, the archive also brings an unwinder and `libc.so.6`. D-25 came from the second reader.
- Decided by the user with this design: [Q-11](../../docs/specification.md#open-questions), the public operations for raw memory, and [Q-12](../../docs/specification.md#open-questions), what a kernel takes as parameters. Both as proposed.
- Order of the work: [roadmap](roadmap.md), 22 modules in milestone A. M1 (the way through C++ and LLVM) and M4 (ownership checker) come early, because they are the largest risks.

Entry point: tools/dev.py
Working directory: .
Launch command: `python3 tools/dev.py run -- --version`

<!-- overlord:ui-review 63b31d03842925d8e269d9a5fa76cd6a387fbb29c4449a7e8d4be95e0577917c -->
