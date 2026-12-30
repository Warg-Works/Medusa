# Standard library and machine learning (10)

Part of the [Medusa specification](../specification.md). Clause numbers are fixed.

### 10. Standard library and machine learning

Requirements · FR-5 · FR-6 · FR-25 · FR-26 · FR-27 · FR-28 · FR-29 · FR-40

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

##### 10.2.1 Services that a test can replace

Milestone C. `std.service` has the traits `FileSystem`, `Clock` and `Random`. `std` implements each with the real service, and with one for tests: files in memory that can be told to fail, a clock that only moves when it is told to, and random numbers from a seed. Code that wants to be tested takes the service as an ordinary parameter, `read fs: dyn FileSystem` or a generic one. There is no hidden provider: a signature shows what a function uses.

Effects follow the trait, not the implementation. A function with `where effects none` cannot call a `Clock`, also when a test passes one that stands still (3.2.1).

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
