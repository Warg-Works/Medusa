# Hardware routing (6)

Part of the [Medusa specification](../specification.md). Clause numbers are fixed.

### 6. Hardware routing

Requirements · FR-17 · FR-18 · FR-19 · FR-26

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

Report `DeviceError.TargetUnavailable` for an unavailable required target and `DeviceError.DeviceLost` when a device is lost or its work cannot be stopped (5.3). Preserve distinct allocation, shape and execution failures.

| `DeviceError` | Reported when |
|---|---|
| `TargetUnavailable` | No visible device fits the required target, or no packaged image fits the device |
| `InvalidLaunch` | Grid, workgroup, shape or binding violates a limit. Nothing was submitted |
| `OutOfMemory` | A reservation on the device failed. Nothing was submitted |
| `SubmissionFailed` | The driver refused the work, with its code |
| `ExecutionFailed` | A copy or the kernel failed in the driver for another reason, with its code. The device has stopped and stays usable |
| `KernelFault` | A check inside the kernel failed, with operation, source span and logical index (7.4) |
| `DeviceLost` | The device was lost or did not stop, with a flag that says whether storage was quarantined |

`launch` returns the first two. All others come from the event, since `launch` does not wait for the driver. With `OutOfMemory` and `SubmissionFailed` nothing was written. A fallible interface returns its declared error. An infallible operation traps at the first affected synchronization boundary, before any dependent result or effect becomes observable.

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
