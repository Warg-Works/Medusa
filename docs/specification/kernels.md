# Kernels and shaders (7)

Part of the [Medusa specification](../specification.md). Clause numbers are fixed.

### 7. Kernels and shaders

Requirements · FR-6 · FR-17 · FR-20 · FR-21 · FR-33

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

A kernel returns `unit`. `launch` evaluates arguments once and returns `result[event[unit], DeviceError]`. The first `?` propagates a launch that was rejected before it began (6.5). `await event` consumes the event and yields `result[unit, DeviceError]` for completion. Retain launch loans through finalization under 5.3. Reject unused events on successful paths. Drain them on failure and cancellation.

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
