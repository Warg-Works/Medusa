# Targets and execution (0)

Part of the [Medusa specification](../specification.md). Clause numbers are fixed.

### 0. Targets and execution

Requirements · FR-18 · FR-19 · FR-20 · FR-21 · FR-40

#### 0.1 Scope and conformance

Chapters 0–11, the object model, user interfaces and Appendix A define this edition. The [main document](../specification.md) explains the design and lists the requirements. The detailed clauses govern if a summary or diagram differs. Imperatives, **shall** and **must** specify requirements. **May** permits a choice. Implementations must declare supported profiles and targets, and diagnose unsupported constructs. Safe code relies on the contracts of unsafe and foreign operations.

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
| `x86_64-none` | Freestanding code in the Core profile, from milestone C on |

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

### Deployment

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


