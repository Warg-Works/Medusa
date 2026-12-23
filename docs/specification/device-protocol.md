# Device protocol: cancellation, loss and release

Part of the [Medusa specification](../specification.md). Background and model for [5.3](concurrency.md#53-cancellation-transfers-and-buffers) and [7.3](kernels.md#73-memory-synchronization-and-hazards).

## States and events

[5.3](concurrency.md#53-cancellation-transfers-and-buffers) holds the rules. This table applies them to every state and event of one device operation. A launch and the copies of its arguments to the device and back are one operation. The runtime takes it from the queue before it hands it to the driver. From then on a removal misses, although the operation stays Queued until the driver answers. It becomes Submitted when the driver accepts it or when a removal misses, whichever comes first, and stays so until the last copy has stopped. "Not possible" means that the runtime must treat the event as an internal fault.

| Event | Created | Queued | Submitted | Quiescent | Finalized | Quarantined |
|---|---|---|---|---|---|---|
| The runtime starts it | Go to Queued | Not possible | Not possible | Not possible | Not possible | Not possible |
| The driver accepts it | Not possible | Go to Submitted | Nothing changes, a missed removal came first | Not possible | Not possible | Ignore it |
| The reservation fails or the driver refuses the submission | Not possible | Release the loans without output, report `OutOfMemory` or `SubmissionFailed` | A missed removal came first: go to Quiescent, discard, release once. The cancellation stays effective | Not possible | Not possible | Ignore it |
| The handle is dropped or drained | Release captures and loans, no result | Keep it, wait for its outcome | Keep all loans and wait | Go on to finalization | Nothing more to release | Nothing is released |
| Cancellation is requested, not observed | Nothing changes yet | Nothing changes yet | Nothing changes yet | A successful result is still published | Too late, the result stays | Nothing changes |
| The task observes cancellation | Release captures and loans | Try to remove it from the queue. Confirmed: release and discard. Missed: go to Submitted, then as there | Stop dependent submissions, start the stop timeout, keep all loans | Discard the output at the commit | Too late, the result stays | The task stays cancelled and reports the loss as a secondary diagnostic |
| The driver reports success | Not possible | Go to Submitted, then as there | Go to Quiescent, then make the output visible | Not possible | Not possible | Ignore it |
| The driver reports success, but the kernel recorded a fault | Not possible | Go to Submitted, then as there | Go to Quiescent, discard the output, report `KernelFault` | Not possible | Not possible | Ignore it |
| The driver reports failure | Not possible | Go to Submitted, then as there | Go to Quiescent, discard the output | Not possible | Not possible | Ignore it |
| The stop timeout ends, or the driver cannot confirm a stop | Not possible | Not possible | Disable the context, go to Quarantined, complete the event with `DeviceLost` | Ignore it, the device has stopped | Ignore it | Nothing changes |
| The driver reports a lost device and the teardown is verified | Nothing changes, a later launch uses the new context or finds the device unavailable | Try to remove it from the queue. Confirmed: release the loans, report `DeviceLost`. Missed: go to Submitted, then as there | Go to Quiescent, finalize as failed with `DeviceLost`, no quarantine | Finalize as failed with `DeviceLost` | Nothing changes | Nothing changes |
| Another operation on the same context is quarantined | Its later launch finds the device unavailable | Try to remove it from the queue. Confirmed: release the loans, report `DeviceLost`. Missed: go to Submitted, then as there | Treat it as lost, go to Quarantined | Finalize as failed with `DeviceLost`, release each loan once, no quarantine | Nothing changes | Nothing changes |
| The commit | Not possible | Not possible | Not possible | Publish or discard once, release each loan once, go to Finalized | Not possible | Never happens |
| The program touches the storage | Allowed by its loans | Rejected, the loan is held | Rejected, the loan is held | Rejected, the loan is held | Published: allowed. Discarded: only after complete reinitialization | Trap |

## What the model checks

[DeviceLoan.tla](models/DeviceLoan.tla) models one queued operation, one borrowed buffer and a driver that can begin writing before the host sees an acknowledgment. It tests a narrow part of [§5.3](concurrency.md#53-cancellation-transfers-and-buffers) and [§7.3](kernels.md#73-memory-synchronization-and-hazards).

**Device commit order in §5.3.** Section 5.1 distinguishes requesting cancellation from observing it. The model gives each operation a single commit point. Cancellation observed before commit discards the result. A request still pending at commit permits publication of a successful, visible result. Later cancellation cannot retract it. [ASY05](cases.md#asy05) covers both orderings.

With the [default configuration](models/DeviceLoan.cfg), TLC explored **57 reachable states** and found no violation. The host must confirm removal or establish that device access has stopped before releasing the loan. Each finalized operation releases it once. Quarantine keeps it held. Publication requires success, visibility and no effective cancellation.

**Lost devices in §5.3.** A driver can hang and never confirm a stop. After the stop timeout, the host quarantines the storage and completes the event with `DeviceLost`. The property `CancelCompletes` states that a cancelled task always reaches an outcome. It assumes that the host keeps taking steps and assumes nothing about the driver. The version of the model without this path left the task waiting forever. [ASY09](cases.md#asy09) covers the behavior.

The constant `Defect` plants one of eight defects. Each has a configuration in `models/defects/`. TLC caught all eight on 2026-12-23, each by the check named here.

| Configuration | Deliberate change | Check that failed |
|---|---|---|
| [`release_on_miss`](models/defects/release_on_miss.cfg) | Release when removal loses the race to device start | `LoanProtected` |
| [`release_twice`](models/defects/release_twice.cfg) | Release twice at commit | `ReleaseOnce` |
| [`publish_unseen`](models/defects/publish_unseen.cfg) | Publish before making the result visible | `PublicationSafe` |
| [`ignore_cancel`](models/defects/ignore_cancel.cfg) | Ignore effective cancellation at commit | `PublicationSafe` |
| [`discard_on_request`](models/defects/discard_on_request.cfg) | Discard a successful result on a pending request alone | `SuccessfulCommit` |
| [`release_lost`](models/defects/release_lost.cfg) | Release the loan when reporting a lost device | `LoanProtected` |
| [`never_report_lost`](models/defects/never_report_lost.cfg) | Never report the lost device | `CancelCompletes` |
| [`no_timeout`](models/defects/no_timeout.cfg) | Wait only for the driver, with no timeout | `CancelCompletes` |

The first counterexample starts with the host believing the job is queued. The driver starts writing, cancellation is requested, the task observes cancellation, and removal misses. The faulty policy releases the buffer while the driver is still writing. [ASY04](cases.md#asy04) specifies this regression test alongside `ASY01` and `PLN03`.

This finite model checks one operation. It omits the length of the timeout, progress without cancellation, other removal failures, discard-path cache maintenance, reinitialization, later buffer reads and multiple jobs. Runtime and hardware tests remain necessary.

### Reproduce the race

Use Java and the [TLA+ tools 1.8.0 release](https://github.com/tlaplus/tlaplus/releases/tag/v1.8.0). From the workspace root, set `TLA_JAR` to the absolute path of `tla2tools.jar`. Run the checks in a temporary directory. The first must find no error, and each of the others must fail with the check in the table above.

```sh
work=$(mktemp -d)
cp -r docs/specification/models/. "$work/"
cd "$work" || exit 1
java -XX:+UseParallelGC -jar "$TLA_JAR" -workers 1 DeviceLoan.tla
for defect in defects/*.cfg; do
    java -XX:+UseParallelGC -jar "$TLA_JAR" -workers 1 -config "$defect" DeviceLoan.tla
done
```

## One dispatch from launch to completion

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
| Before submission | Validate grid, image and capabilities. A failed `launch` returns an error without a live event. A refusal by the driver comes from the event. | [§7.2](kernels.md#72-compute-entry-points) |
| During execution | The final group has one valid lane. Exactly 257 elements are written on success. | [GPU02](cases.md#gpu02), [GPU10](cases.md#gpu10) |
| Start races with removal | Until queue removal is confirmed, treat the operation as submitted. | [ASY04](cases.md#asy04) |
| Finalization | A pending request alone leaves a successful publication intact. Observed cancellation before commit suppresses it. | [ASY05](cases.md#asy05) |
| Device failure | Drain and invalidate affected output. Never replay partial work. If a stop cannot be established, quarantine the storage and complete the event with `DeviceLost`. | [PLN03](cases.md#pln03), [ASY06](cases.md#asy06), [ASY09](cases.md#asy09) |

The [state rules](concurrency.md#53-cancellation-transfers-and-buffers) govern these paths. The [TLA+ model](models/DeviceLoan.tla) isolates the queue race and the lost-device path for one loan. In the model a cancelled task always completes, even if the driver hangs. The model does not establish hardware behavior or correctness of multiple concurrent submissions.
