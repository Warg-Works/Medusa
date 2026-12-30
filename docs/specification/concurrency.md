# Concurrency and memory ordering (5)

Part of the [Medusa specification](../specification.md). Clause numbers are fixed.

### 5. Concurrency and memory ordering

Requirements · FR-16 · FR-17 · FR-20 · FR-33 · FR-36 · FR-63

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

##### 5.1.1 Racing and time limits

`std.task` has three operations that end work which is no longer needed. Each owns its tasks in a group of its own. It cancels the rest and drains it before it returns, so no child outlives the call. The names and types stand in [the library](standard-library.md#tasks-and-synchronization).

| Operation | Outcome |
|---|---|
| `timeout` | The value of the task, or `Err(Elapsed)` when the time ends first |
| `race` | The value of the first task that completes. An empty list traps |
| `first_ok` | The first `Ok`. When all fail, `Err` with every error in the order of the tasks. An empty list gives `Err([])` |

When several complete at the same step of the executor, the first in the list wins. Cancellation is cooperative, so `timeout` can return later than its limit. A device operation is drained as in 5.3. Cancelling the caller cancels every task.

#### 5.2 Threads and parallelism

`Send` permits moving a value between threads. `Sync` permits sharing read references across threads. The compiler derives these predicates from fields, ownership and interior effects. Raw pointers, local reference counts and unverified foreign handles receive neither predicate automatically. A callable or `dyn` type has one only if it names it, as in `(fn() -> unit) + Send` or `dyn Predictor + Send`. Task migration requires `Send` for every live capture and local. Otherwise require a local executor and reject cross-thread spawn. The executor of `async fn main` may move every spawned task between its threads. Only the task of `main` itself stays on its thread and may hold such values. Local executors come with user interfaces (UI.13).

`parallel:` runs independent child statements and joins them at block exit. `parallel for` evaluates bounds once. Iteration order is unspecified. Require disjoint mutable regions, declared reductions or compatible atomics. Reject early `break`, cross-iteration `return` and order-dependent effects outside declared synchronization. Preserve logical order for ordered outputs. If independence cannot be established, reject explicit parallelism and leave ordinary loops sequential.

```medusa
fn scale_all[N](write data: tensor[f32, (N,)], factor: f32):
    parallel for i in 0 to N:
        data[i] *= factor
```

`reduce(total, add, 0.0)` in a loop header permits exactly one access to `total` per iteration, `total += expression`. Combine contributions under 10.1, then add the initializer once. Empty loops yield the initializer. `add` is the only reduction of the first release, a word that only `reduce` interprets.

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

Effective cancellation, or a failure that the driver reports while work may still run, starts the stop timeout (`device_stop_timeout`, 11.1). A kernel that runs normally has no time limit. If the timeout expires, or the driver reports that it cannot establish quiescence, disable the device context and quarantine affected storage. Neither publish outputs nor release retained loans while quarantined. Abort if isolation cannot be maintained, for example when the storage lies in a stack frame that is about to return.

Then complete the event with `DeviceError.DeviceLost`, so that waiting tasks, task groups and windows can finish. A cancelled task stays cancelled and reports the loss as a secondary diagnostic. Treat all unfinished work on that context as lost. Remove the work that is still in the runtime queue. Where the removal is confirmed, the work never reached the device, so release its loans and report the same error. Where it misses, treat the work as submitted, because the driver may already be starting it. Later launches treat that device as unavailable for the rest of the process (6.5).

Quarantined storage stays unusable for the rest of the process. Check validity before each access and trap on any read or write, including reinitialization. Dropping its owner leaks the memory instead of returning it to an allocator. Ignore a completion signal that arrives later.

A driver may instead report that its device was lost, for example after a reset. Once the runtime verifies the teardown, that work is quiescent and needs no quarantine. Finalize it as failed with `DeviceLost`. Its storage follows the discard rules above, and a new context can replace the old one (UI.16) where the driver allows one in the same process. The error states whether storage was quarantined.

#### 5.4 Shared memory and channels

Safe code excludes data races. Two accesses by different agents race if they overlap, at least one writes, at least one is non-atomic and neither happens before the other. Reject overlapping atomic accesses with incompatible widths or scopes.

Happens-before is the transitive closure of program order and synchronization edges. Edges include spawn to child start, child completion to join, lock release to subsequent acquisition, send to matching receive and device dependencies under 7.3.

- Host atomics default to `seq_cst`. Device code must name an order, and so must code shared by host and device. Exclude a variant whose target lacks that order. Vulkan, for example, [does not allow `seq_cst`](https://docs.vulkan.org/spec/latest/appendices/spirvenv.html). Besides `seq_cst`, loads allow `relaxed` and `acquire`, and stores allow `relaxed` and `release`. Read-modify-write operations allow all five orders, including `acq_rel`. Compare-exchange failure requires a valid load order no stronger than the successful operation's read order.
- A release synchronizes with a compatible acquire that reads its write on the same atomic location. Relaxed access guarantees atomicity only. Sequentially consistent operations share a total order within their common scope. Switching between atomic and ordinary access requires exclusive access and synchronization.
- A channel has fixed capacity. Zero capacity requires a rendezvous. Ownership transfers when send commits. Failure or cancellation before commitment returns ownership to the sender. A closed channel drains in commit order, then yields absence. Blocking sends and receives in a task are cancellation points.
