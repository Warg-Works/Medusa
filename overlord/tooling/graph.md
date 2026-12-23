# Project Architecture

How the system is built. Read this first, then the page of the component you need, then the files it names.

## Contents

- [Data flow](#data-flow)
- [Layers](#layers)
- [Allowed exceptions](#allowed-exceptions)
- [Planned and other parts](#planned-and-other-parts)
- Components, written by `work.py map` from the code

## Data flow

What moves through the system.

<!-- Replace the starter node as architecture becomes known. Show entry points, data stores, external systems, and what passes between them. Label each arrow with the data. Keep it under 15 boxes; leave out plain code dependencies, which are in the component map. -->

```mermaid
flowchart LR
    author(["Author"]) -->|".med files, Medusa.toml"| cli["cli"]
    editor["VS Code extension"] <-->|"Text, messages"| lsp["lsp"]
    cli -->|Source text| syntax["syntax"]
    lsp -->|Changed text| syntax
    syntax -->|Lossless trees| check["check"]
    std[("std, written in Medusa")] -->|Checked library| check
    check -->|"Flow IR, conditions"| plan["plan"]
    check -->|"Flow IR, one property"| prove["prove, with eval"]
    plan -->|"MLIR text, expected contract"| backend["backend"]
    backend <-->|"C ABI in a child process: module, object or PTX with metadata"| native["native, C++ and LLVM"]
    runtime["runtime"] -->|Static library| backend
    backend -->|Validated and linked| program[("target/: program, kernels")]
    program -->|"Copies and launches, through the linked runtime"| driver["NVIDIA driver"]
```

## Layers

From what the user sees down to the shared basics. A component uses only its own layer and the ones below.

<!-- Group the components in this order, with their exact names. Mark approved designs without code as planned. -->

- **Around the toolchain**: site (planned), vscode (planned)
- **Tools**: conformance (planned), cli (setup), lsp (planned)
- **Build**: backend (planned), plan (planned)
- **Properties**: prove (planned), eval (planned)
- **Front end**: check (planned), syntax (planned)
- **Reports**: report (planned)
- **Native code**: native (SDK smoke test), runtime (planned)

## Allowed exceptions

Uses that go against the layers or close a circle, and that the user accepted. The gate refuses a module for any other.

<!-- - storage → ui: the progress bar, until M12 -->

## Planned and other parts

What the component map does not show.

<!-- Planned components, scripts, samples and external systems. In a project without generated maps, list every component here. Use paths relative to the workspace root. -->

| Part | Responsibility | Workspace path | Status |
| --- | --- | --- | --- |
| report | Spans, diagnostics, codes, text and JSON output | `crates/report` | Planned |
| syntax | Lexer, lossless tree with recovery, formatter | `crates/syntax` | Planned |
| check | Names, types, shapes, flow IR, ownership, facts, checked interfaces | `crates/check` | Planned |
| eval | Evaluator over the flow IR, reference for the differential tests | `crates/eval` | Planned |
| prove | Checks one requested property | `crates/prove` | Planned |
| plan | Specialization, plans, guards, writes the MLIR text | `crates/plan` | Planned |
| native | C++ library with MLIR and LLVM behind the C ABI | `native` | SDK smoke test only; lowering planned |
| backend | Calls the native library in a child process, compares with the plan, links | `crates/backend` | Planned |
| runtime | Tasks, memory, device queue and drivers, linked into programs | `crates/runtime` | Planned |
| lsp | Language server | `crates/lsp` | Planned |
| cli | The program `medusa` | `crates/cli` | Headless version command only |
| conformance | Runs the cases, keeps the evidence | `crates/conformance` | Planned |
| vscode | The VS Code extension, starts `medusa lsp` | `editors/vscode` | Planned |
| site | The documentation website | `site` | Planned |
| Standard library | Written in Medusa, not read by the map | `std` | Planned |
| Cases | Acceptance cases as files | `cases` | Planned |
| Grammar | Coloring rules for extension and website | `grammar` | Planned |
| Packaging | Archive and sysroot | `packaging` | Planned |
| Development commands | `tools/dev.py` builds and checks in the output folder of D-12 | `tools` | Setup |
| NVIDIA driver | External, `libcuda.so.1`, loaded by the runtime | – | External |
| LLVM and MLIR 23.1, lld | External, from Fedora 45 | – | External |

<!-- overlord:map -->
<!-- /overlord:map -->
