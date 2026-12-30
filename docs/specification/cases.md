# Required test outcomes (B.3)

Part of the [Medusa specification](../specification.md). Clause numbers are fixed.

#### B.3 Required test outcomes

Each row is an independent fixture. A rejection identifies the failing operation and any conflicting declaration or earlier use. Requirement links return to [Part II](../specification.md#3-requirements).

[Syntax and type cases](#syntax-and-type-cases) · [Verification cases](#verification-cases) · [Numerical cases](#numerical-cases) · [Tensor and ownership cases](#tensor-and-ownership-cases) · [Object and error cases](#object-and-error-cases) · [Task and placement cases](#task-and-placement-cases) · [Compute and graphics cases](#compute-and-graphics-cases) · [Library and interoperation cases](#library-and-interoperation-cases) · [Compile-time and dynamic execution cases](#compile-time-and-dynamic-execution-cases) · [Distributed cases](#distributed-cases) · [Compiler interface and builder cases](#compiler-interface-and-builder-cases) · [UI and packaging cases](#ui-and-packaging-cases) · [Platform and tool cases](#platform-and-tool-cases) · [First release additions](#first-release-additions)

##### Syntax and type cases

| ID | Requirement | Input or condition | Required outcome |
|---|---|---|---|
| <a id="syn01"></a>SYN01 | FR-1 | Four accepted spacings around the annotation colon | Parse identically and format as `id: u32` |
| <a id="syn02"></a>SYN02 | FR-1 | A tab used for indentation | Lexical error with column |
| <a id="syn03"></a>SYN03 | FR-2 | Iterate `0 to 3`, `3 to+ 0 step -2` and `3 to 0` | Yield 0, 1, 2 then 3, 1 then no elements |
| <a id="syn04"></a>SYN04 | FR-2 | `255 to+ 255` with `u8` endpoints | One value, no wrapped step |
| <a id="syn05"></a>SYN05 | FR-1 | Incomplete match with only a guarded final variant | Compile error naming uncovered case |
| <a id="syn06"></a>SYN06 | FR-1 | `values[to step -1]` and `values[0 to+]` | Accept the reverse slice and reject the missing inclusive stop |
| <a id="syn07"></a>SYN07 | FR-1 | `-2 ** 2` and `(-2) ** 2` | Yield -4 and 4 |
| <a id="syn08"></a>SYN08 | FR-2 | Run `for i in len(xs) - 1 to+ 0 step -1` on an empty list | No iterations and no trap |
| <a id="syn09"></a>SYN09 | FR-2 | Iterate `0 to count` for an `i32` variable `count` | Every value has type `i32` |
| <a id="syn10"></a>SYN10 | FR-1 | A documentation block whose text contains `$[0, 1]$` | Keep the math in the text and end the block at the final `]$` |
| <a id="syn11"></a>SYN11 | FR-1 | `x = shared [1, 2]`, a record field named `step` and `values[to step -1]` | Share a list, accept the field and parse a reverse slice |
| <a id="typ01"></a>TYP01 | FR-3 | Retype one branch to `f32` and leave the other `int` | Reject at join |
| <a id="typ02"></a>TYP02 | FR-3 | Assign `f32(NUM)` back to constant `NUM` | Reject assignment |
| <a id="typ03"></a>TYP03 | FR-3 | `T??` storing `None` or `Some(None)` | Preserve two distinct cases |
| <a id="typ04"></a>TYP04 | FR-3 | Call `Grade.try_from(101.0)` | Return `Err` even though invalidity is known statically |
| <a id="typ05"></a>TYP05 | FR-3 | A refinement predicate reads a `cell` field | Reject the predicate |
| <a id="typ06"></a>TYP06 | FR-3 | Assign `sum = 0.0`, then call `sum(values)` in the same function | Create a local that hides the prelude function. Reject the call because an `f64` is not callable. |
| <a id="val01"></a>VAL01 | FR-41 | `len(text)` and `byte_len(text)` for one two-byte scalar | 1 and 2 |
| <a id="val02"></a>VAL02 | FR-41 | Delete the first key of a three-entry `dict` and insert it again | It moves to the end of the iteration order |
| <a id="val03"></a>VAL03 | FR-41 | Compare a tensor that contains NaN with itself using `==` | `False` |
| <a id="val04"></a>VAL04 | FR-41 | Read `pair[0]`, then `pair[i]` with a runtime `i`, from a tuple | Accept the first and reject the second |
| <a id="val05"></a>VAL05 | FR-41 | `c: char = 'a'`, `s = 'a'`, `c == ','` and `bad: char = 'ab'` | Type the first as `char` and the second as `str`. Accept the comparison. Reject the last. |
| <a id="val06"></a>VAL06 | FR-41 | `char("ab")`, then `char(text)` and `char.try_from(text)` for a runtime `text` of two scalars | Reject the first. Trap on the second. Return `Err` from the third. |
| <a id="val07"></a>VAL07 | FR-41 | For `c: char = 'a'`, evaluate `u32(c)`, `u32('a')` and `char(98)`. Then `char(0xD800)`, and `u8(e)` and `u8.try_from(e)` for a runtime `e` equal to `'\u{20AC}'` | Yield 97, 97 and `'b'`. Reject the surrogate. Trap on `u8(e)` and return `Err` from `u8.try_from(e)`. |

##### Verification cases

| ID | Requirement | Input or condition | Required outcome |
|---|---|---|---|
| <a id="ver01"></a>VER01 | FR-9 | Inspect `remaining` in 2.12 | Prove both the subtraction range and the result predicate without annotations |
| <a id="ver02"></a>VER02 | FR-10 | Run `check --prove check_remaining` in 11.2.1 | `proven` for all 101 inputs, exit 0 |
| <a id="ver03"></a>VER03 | FR-10 | After VER02 change only the body of `remaining` to `p` | Ordinary checking succeeds. Recheck the property and report `counterexample` with a legal input other than 50, exit 1 |
| <a id="ver04"></a>VER04 | FR-10 | Use `Percent(99 - p)` and check `assert(remaining(p) >= 0)` | Report `counterexample` at the constructor for `p = 100`, before the assertion completes |
| <a id="ver05"></a>VER05 | FR-10 | In a helper with `x: u8 = 0`, check `assert(x < 255)` | Report `counterexample` for 255 despite the default |
| <a id="ver06"></a>VER06 | FR-10 | Request proof of a helper whose only assertion is unreachable | `inconclusive`, exit 1. Plain checking still succeeds |
| <a id="ver07"></a>VER07 | FR-10 | Request proof of a valid helper using floating point, then independently exhaust the analysis budget on a supported helper | `inconclusive` with the specific reason in each case, exit 1 |
| <a id="ver08"></a>VER08 | FR-9 | Check a list for nonempty length, call a function that may resize it through `write`, then call `mean` | Discard the old length fact. Retain the nonempty check when the new length is unknown |
| <a id="ver09"></a>VER09 | FR-9 | Inspect the first `mean` in B.1 and in the generic body of B.2 | Report the nonempty condition as `proven` and `guarded` respectively |
| <a id="ver10"></a>VER10 | FR-10 | A helper takes `x: u8`, checks `assert(x >= 0)` and then evaluates `x + 1` | Report overflow at 255 even after a successful assertion |
| <a id="ver11"></a>VER11 | FR-10 | Two test modules declare `check_remaining` | Bare selector fails with exit 2. A qualified selector checks only the named helper |

##### Numerical cases

| ID | Requirement | Input or condition | Required outcome |
|---|---|---|---|
| <a id="num01"></a>NUM01 | FR-4 | `u8(255) + u8(1)` | Compile error in both build profiles |
| <a id="num02"></a>NUM02 | FR-4 | Dynamic checked add of 255 and 1 in `u8` | `Err`, while explicit wrapping yields 0 and saturation yields 255 |
| <a id="num03"></a>NUM03 | FR-4 | `f32(16777219)` and `f32.try_from(16777219)` | Yield 16777220 and `Err` |
| <a id="num04"></a>NUM04 | FR-4 | Add `i64` and `f32` variables | Reject implicit loss |
| <a id="num05"></a>NUM05 | FR-4 | `7 / 2`, `-7 // 2` and `-7 % 2` | Reject the first, yield -4 and 1 for the others |
| <a id="num06"></a>NUM06 | FR-4 | `v: f32 = 0.1`, `f32(0.1)` and `f32.try_from(0.1)` | The first two round once to the same value. The third returns `Err`. |
| <a id="num07"></a>NUM07 | FR-4 | Add typed `i8` and `u8` values, then separately `f16` and `bf16` values | Infer `i16` and `f32` respectively |
| <a id="num08"></a>NUM08 | FR-5 | Decode `0x01` and `0x7C` in each format | E4M3FN gives 2⁻⁹ and 384. E5M2 gives 2⁻¹⁶ and positive infinity. |
| <a id="num09"></a>NUM09 | FR-5 | Convert 1.0625 and 1.1875 to `f8e4m3fn` | Yield 1.0 and 1.25. `try_from` returns `Err` for both. |
| <a id="num10"></a>NUM10 | FR-5 | Quantize 65,536 with scale 1 | Saturating gives 448 or 57,344. Non-saturating gives NaN or positive infinity, respectively. |
| <a id="num11"></a>NUM11 | FR-5 | `round_trip(300.0)` in 10.3.1 | Clamp 600 to 448 and return 224.0 |
| <a id="num12"></a>NUM12 | FR-5 | Dot `[16, 16]` with itself in `f8e4m3fn` | Accumulate and return 512 in `f32` |
| <a id="num13"></a>NUM13 | FR-4 | Add `int` and `u64` variables, then compare them | Reject the addition without a cast. Compare the mathematical values. |
| <a id="num14"></a>NUM14 | FR-4 | Multiply an `f32` tensor by an `f64` scalar variable | Round the scalar once and keep `f32` elements |
| <a id="num15"></a>NUM15 | FR-4 | Convert an `f64` variable with `i32(x)`, then with `i32(x, mode=floor)` | Reject the first at compile time and accept the second |
| <a id="num16"></a>NUM16 | FR-6 | `sum([1e8, 1.0, -1e8, 1.0])` in `f32` under `@math(strict)` | Return 0.0 from the 10.1 tree |
| <a id="num17"></a>NUM17 | FR-6 | Call an unannotated function that uses `sum` from strict code, then from default code | Use the 10.1 tree in the first call. Permit any order in the second. |
| <a id="num18"></a>NUM18 | FR-6 | Pass a function from `standard` code to the plain `fn` parameter of a `@math(deterministic)` function | Reject the call. Accept it if the parameter names `Deterministic` and the function is in that mode. |
| <a id="num19"></a>NUM19 | FR-4 | `count * 0.5` for an `int` variable `count` | Reject and suggest `f64(count) * 0.5` |
| <a id="num20"></a>NUM20 | FR-4 | `2 ** -1`, then `2 ** n` with `n` equal to -1 at runtime | Reject the first and trap on the second |
| <a id="num21"></a>NUM21 | FR-4 | For a `u8` variable `x` equal to 6, apply `x &= 3`, `x ^= 5`, `x <<= 4`, `x >>= 1` and the vertical-bar form with 1, then `x <<= 8` | Yield 2, 7, 112, 56 and 57. Reject the last because the shift is not below the width. |

##### Tensor and ownership cases

| ID | Requirement | Input or condition | Required outcome |
|---|---|---|---|
| <a id="tns01"></a>TNS01 | FR-8 | Multiply matrices `(3,4)` and `(5,2)` | Compile error when known, preflight failure when dynamic |
| <a id="tns02"></a>TNS02 | FR-8 | Broadcast `(0,3)` with `(1,3)` | Shape `(0,3)`, no element loads |
| <a id="tns03"></a>TNS03 | FR-8 | Write through a repeated-address broadcast view | Reject exclusive view |
| <a id="tns04"></a>TNS04 | FR-8 | Contract shapes `(3,)` and `(3,)` with `@` | Scalar result, no residual vector axis |
| <a id="tns05"></a>TNS05 | FR-8 | Pass shape `(feature: 3, batch: 4)` where `(batch: 4, feature: 3)` is required | Reject and name the mismatched axes |
| <a id="own01"></a>OWN01 | FR-11 | Read an owning tensor after assigning it to another owner | Reject and point to move |
| <a id="own02"></a>OWN02 | FR-11 | Return a view of a local list | Reject with source lifetime |
| <a id="own03"></a>OWN03 | FR-11 | Two mutable contiguous slices ending and starting at the same exclusive boundary | Accept when within bounds |
| <a id="own04"></a>OWN04 | FR-11 | Dynamically overlapping requests to `try_borrow_regions` | Return error before either loan is granted |
| <a id="own05"></a>OWN05 | FR-13 | Drop a partially initialized buffer with two live resources | Exactly two destructions |
| <a id="own06"></a>OWN06 | FR-11 | Retype a binding while its read loan has a later use | Reject at conversion assignment |
| <a id="own07"></a>OWN07 | FR-13 | Weak upgrade racing final strong release | Return a live handle or absence, never a destroyed payload |
| <a id="own08"></a>OWN08 | FR-11 | Retain a loan through a returned view, then resize the source before the view's last use | Reject the resize |
| <a id="own09"></a>OWN09 | FR-12 | Modify an unannotated parameter | Reject and suggest `write`, `copy` or `owned` |
| <a id="own10"></a>OWN10 | FR-12 | Modify `self` in a `public` method that neither declares `write` nor implements a `write` requirement | Reject the body, not its callers |
| <a id="own11"></a>OWN11 | FR-11 | Call a field of type `owned fn() -> unit` twice | Reject the second call as a use after move |
| <a id="own12"></a>OWN12 | FR-12 | Keep a reference argument when the trait method has no `where self borrows` line | Reject the implementation |
| <a id="own13"></a>OWN13 | FR-12 | Assign a field in `public fn init` | Accept it without a `write` marker |
| <a id="own14"></a>OWN14 | FR-12 | Return a view of the argument as `Self.Output` from an implementation of `predict` in OOP.10 | Reject it because the trait declares no `where return borrows x` |
| <a id="own15"></a>OWN15 | FR-11 | Assign 5 to `writer[]`, then assign 5 to `writer`, for a `ref[write int]` | Update the referent, then reject the second assignment as a type change |
| <a id="saf01"></a>SAF01 | FR-36 | Two parallel children write the same element without synchronization | Reject the conflicting access |
| <a id="saf02"></a>SAF02 | FR-36 | Evaluate `p[]` for a raw pointer outside `unsafe` | Reject and point to the dereference |
| <a id="saf03"></a>SAF03 | FR-36 | Write a value, store a flag with `release`, then load the flag with `acquire` in another thread and read the value | A load that sees the flag also sees the value |

##### Object and error cases

| ID | Requirement | Input or condition | Required outcome |
|---|---|---|---|
| <a id="obj01"></a>OBJ01 | FR-14 | Same field inherited unchanged through both sides of a diamond | One field |
| <a id="obj02"></a>OBJ02 | FR-12 | Implement a read requirement by updating an ordinary counter | Reject access escalation |
| <a id="obj03"></a>OBJ03 | FR-14 | Two independent defaults and an unqualified call without a selector | Reject ambiguous call in either trait order |
| <a id="obj04"></a>OBJ04 | FR-14 | `use Database.connect` plus `server.Network.connect()` | The qualified call still invokes Network |
| <a id="obj05"></a>OBJ05 | FR-14 | A declared override without any matching default | Reject spurious override |
| <a id="obj06"></a>OBJ06 | FR-14 | Forward an exclusive method through a read-only dependency | Reject delegation |
| <a id="obj07"></a>OBJ07 | FR-14 | Override `reset` using both qualified defaults in OOP.12 | Each runs once, loss first, without recursion |
| <a id="obj08"></a>OBJ08 | FR-14 | Add an unrelated method to a delegated dependency | The wrapper gains no new public name |
| <a id="obj09"></a>OBJ09 | FR-44 | Declare an external implementation for a foreign trait and foreign component | Reject even if the target has a local alias |
| <a id="obj10"></a>OBJ10 | FR-44 | Apply the OOP.15 example to a type lacking `Width` | Reject the unsatisfied bound |
| <a id="obj11"></a>OBJ11 | FR-44 | Evaluate `Pair[Scalar].width()` and `Pair[Pair[Scalar]].width()` | Select the child then the general body. Return 2 and 4. |
| <a id="obj12"></a>OBJ12 | FR-44 | Two overlapping implementation domains without explicit precedence | Reject in either declaration order |
| <a id="obj13"></a>OBJ13 | FR-44 | A generic function child matches exactly its parent's domain | Reject non-strict specialization |
| <a id="obj14"></a>OBJ14 | FR-15 | Pass a type without `Ordered` to `[T: Numeric + Ordered]` | Reject the unsatisfied bound |
| <a id="obj15"></a>OBJ15 | FR-44 | Implement a local trait for a record and for `i64`, then a foreign trait for `i64` | Accept the first two and reject the third |
| <a id="obj16"></a>OBJ16 | FR-44 | Pass a `Grade` to `[T: Shift]` when a method of `Shift` for `f64` writes `self` | Reject the unsatisfied bound |
| <a id="err01"></a>ERR01 | FR-13 | Early `?` after two registered cleanup actions | Run second then first before returning the error |

##### Task and placement cases

| ID | Requirement | Input or condition | Required outcome |
|---|---|---|---|
| <a id="asy01"></a>ASY01 | FR-17 | Cancel a task after submission while its buffer is borrowed | Keep the buffer protected until finalization |
| <a id="asy02"></a>ASY02 | FR-16 | Spawn a task that captures a value without `Send`, such as a raw pointer in a record | Reject the capture, because the executor may move the task to another thread |
| <a id="asy03"></a>ASY03 | FR-16 | Handle a child's `Err` locally and await a sibling | No automatic sibling cancellation |
| <a id="asy04"></a>ASY04 | FR-17 | Driver starts writing before acknowledgment. The task observes cancellation and queue removal misses | Retain the loan until finalization, discard the output and release once |
| <a id="asy05"></a>ASY05 | FR-17 | Successful, visible device work with cancellation observed before commit, then repeat with the request still pending at commit | Discard the first result. Publish the second once even if the task observes cancellation later |
| <a id="asy06"></a>ASY06 | FR-17 | Driver cannot confirm quiescence and isolation is available | Disable the context, quarantine storage and withhold publication and loan release |
| <a id="asy07"></a>ASY07 | FR-16 | Call an `async fn` as a plain statement | Reject the unused task |
| <a id="asy08"></a>ASY08 | FR-17 | Cancel work in the runtime queue, then cancel work already submitted to a driver without an abort call, whose kernel finishes within the stop timeout | Remove the first and release its loan at once. Keep the second loan until the kernel completes. |
| <a id="asy09"></a>ASY09 | FR-17 | Await the event in ASY06 and drop its output buffer. In a second run read the buffer instead | Return `DeviceError.DeviceLost` within the stop timeout. Leak the memory and let the task group finish. In the second run trap at the read. |
| <a id="asy10"></a>ASY10 | FR-17 | The driver reports a device reset during a kernel and the runtime verifies the teardown | Return `DeviceError.DeviceLost` without quarantine. Accept the buffer again after reinitialization. |
| <a id="pln01"></a>PLN01 | FR-45 | Host inputs at N = 16,000 and 16,001 under 6.4 | CPU at tie, GPU above when eligible |
| <a id="pln02"></a>PLN02 | FR-45 | Hard AMD pin on a runtime with only NVIDIA | `DeviceError.TargetUnavailable` at a fallible boundary, no fallback |
| <a id="pln03"></a>PLN03 | FR-17 | GPU fails after a partial in-place write | Return `DeviceError.ExecutionFailed`, invalidate affected region and prohibit automatic replay |
| <a id="pln04"></a>PLN04 | FR-18 | Project default `hybrid`, entry `target=cpu` and explicit kernel launch | Reject the launch at build time |
| <a id="pln05"></a>PLN05 | FR-45 | Run on an AMD GPU that no packaged image covers | Treat it as unavailable under 6.5 |
| <a id="pln06"></a>PLN06 | FR-45 | Require `target=gpu` on a host whose only Vulkan device is llvmpipe, then set `MEDUSA_DEVICES` to `gpu.nvidia[0]=llvmpipe` | `DeviceError.TargetUnavailable`, then run on it and report `software` |

##### Compute and graphics cases

| ID | Requirement | Input or condition | Required outcome |
|---|---|---|---|
| <a id="gpu01"></a>GPU01 | FR-20 | One lane exits before a required workgroup barrier | Reject divergent barrier |
| <a id="gpu02"></a>GPU02 | FR-20 | Scale 257 values in groups of 256 | Two groups, exactly 257 writes, no out-of-bounds operation |
| <a id="gpu03"></a>GPU03 | FR-21 | Graphics input and output at the same location with incompatible types | Reject pipeline linkage |
| <a id="gpu04"></a>GPU04 | FR-21 | Build the 7.5 pipeline for both Windows backends | Validate SPIR-V and DXIL against the same logical interface and create both pipelines |
| <a id="gpu05"></a>GPU05 | FR-21 | Require `directx12` for a Linux target | Reject the target at build time |
| <a id="gpu06"></a>GPU06 | FR-21 | Supply `@tess_control` without `@tess_eval` | Reject the incomplete tessellation pair |
| <a id="gpu07"></a>GPU07 | FR-21 | Geometry expects lines after triangular tessellation output | Reject the topology mismatch |
| <a id="gpu08"></a>GPU08 | FR-21 | Combine `@mesh` and `@vertex` | Reject mixed pre-raster paths |
| <a id="gpu09"></a>GPU09 | FR-21 | Require a Direct3D 12 mesh pipeline on a device without mesh support | Report `DeviceError.TargetUnavailable` before drawing |
| <a id="gpu10"></a>GPU10 | FR-46 | Run 7.2 with 257 elements through Direct3D 12 compute | Dispatch two groups of 256, write each valid element once and complete the event after device writes |
| <a id="gpu11"></a>GPU11 | FR-45 | Enable two compute backends for one adapter, such as native and Vulkan on NVIDIA | Both variants use the same device, here `gpu.nvidia[0]`. Charge for transfers when storage cannot be shared. |
| <a id="gpu12"></a>GPU12 | FR-21 | Read locations 0 and 2 in a fragment stage whose vertex stage writes 0, 1 and 2 | Create the pipeline on both backends |
| <a id="gpu13"></a>GPU13 | FR-21 | Draw a triangle in the upper left of clip space through Vulkan and Direct3D 12 | Cover the same pixels, in the upper left of both images |
| <a id="gpu14"></a>GPU14 | FR-21 | Build a fragment shader for a Vulkan device that cannot preserve `f32` subnormals | Accept it by default. Exclude the variant under `@math(strict)`. |
| <a id="gpu15"></a>GPU15 | FR-21 | Read clip distances but not the position in a fragment stage whose vertex stage writes both | Create the pipeline on both backends |
| <a id="gpu16"></a>GPU16 | FR-46 | Launch 7.2 with 16,776,961 elements on a device limited to 65,535 groups per axis | Return `Err` before submission and write nothing |
| <a id="gpu17"></a>GPU17 | FR-46 | Use an atomic without an order in device code, then `seq_cst` in a Vulkan shader | Reject the first. Exclude the Vulkan variant for the second. |
| <a id="gpu18"></a>GPU18 | FR-46 | Run 7.2 with 257 elements through Vulkan compute | Dispatch two groups of 256 and write each valid element once |
| <a id="gpu19"></a>GPU19 | FR-43 | Build 7.2 for a Vulkan device that cannot preserve `f32` subnormals, first in `standard` mode, then under `@math(strict)` | Accept the first and show subnormal flushing in the execution plan. Exclude the variant for the second. |

##### Library and interoperation cases

| ID | Requirement | Input or condition | Required outcome |
|---|---|---|---|
| <a id="lib01"></a>LIB01 | FR-25 | Empty `sum`, empty `try_mean` and dynamic sample variance with one observation | Zero, `Err` and a trap, respectively |
| <a id="lib02"></a>LIB02 | FR-25 | `mean([2.0, 4.0])`, population and sample variance | 3.0, 1.0, 2.0 |
| <a id="lib03"></a>LIB03 | FR-25 | Reduce shape `(2, 3)` on axis `-1` with `keepdims=True` | Shape `(2, 1)` |
| <a id="lib04"></a>LIB04 | FR-26 | Fuse or split a random operation with fixed seed, stream, epoch and draw indices | Preserve every output draw |
| <a id="lib05"></a>LIB05 | FR-25 | `mean` of 16,777,217 `f32` values, one of them 16,777,216 and the rest zero | Return 0.99999994 without a trap |
| <a id="ad01"></a>AD01 | FR-27 | Scalar `b` broadcast into three outputs, loss is their sum | Gradient with respect to `b` equals 3 |
| <a id="ffi01"></a>FFI01 | FR-24 | Reuse a consumed external tensor capsule | Reject before second transfer |
| <a id="ffi02"></a>FFI02 | FR-24 | Python calls an exported function that returns `Err`, then one that traps | Raise a Python exception, then abort the process |
| <a id="ffi03"></a>FFI03 | FR-37 | Bind a C function that returns `long` as `c_long` and build for both hosts | `i64` on Linux and `i32` on Windows |
| <a id="ffi04"></a>FFI04 | FR-37 | Use `int` in an `extern "C"` signature | Warn and suggest `c_int` or `i64` |
| <a id="ffi05"></a>FFI05 | FR-37 | Load a SafeTensors file with a byte range past its end | Reject before reading tensor data |
| <a id="ffi06"></a>FFI06 | FR-37 | Call `each_index` in 9.1.1 from C with a count of 5 and a callback that returns 7 on its third call | Invoke the callback three times and return 7 |

##### Compile-time and dynamic execution cases

| ID | Requirement | Input or condition | Required outcome |
|---|---|---|---|
| <a id="mod01"></a>MOD01 | FR-22 | A compile-time function reads the ambient clock | Reject as an undeclared runtime effect |
| <a id="mod02"></a>MOD02 | FR-39 | `import std.math`, then use `math.sqrt(x)` and the prelude function `std(values)` | Resolve both without a conflict |
| <a id="mod03"></a>MOD03 | FR-39 | Two module paths that differ only in case | Reject, also on Linux where both files can exist |
| <a id="mod04"></a>MOD04 | FR-48 | A new version changes a `read` parameter to `owned` | Report a breaking change |
| <a id="mod05"></a>MOD05 | FR-48 | Build B.1 and B.2 with the compiler running on Windows, then on Linux | The same diagnostics, public interfaces and program output |
| <a id="jit01"></a>JIT01 | FR-19 | Run 6.6 under `@math(strict)` with JIT disabled, then with a matching specialization | Same result and access contract |
| <a id="jit02"></a>JIT02 | FR-19 | Change a cached stride guard or exhaust the compilation budget | Use a legal baseline without replaying side effects |
| <a id="jit03"></a>JIT03 | FR-19 | Warm the JIT cache before a deterministic call | Keep the fixed baseline schedule |
| <a id="mac01"></a>MAC01 | FR-22 | A macro introduces a second live mutable loan | Reject after expansion and identify the invocation |
| <a id="mac02"></a>MAC02 | FR-22 | A provider exceeds the expansion limit or lacks authorization | Reject without publishing its output |
| <a id="evl01"></a>EVL01 | FR-23 | Run `calculate()` in 8.5 with evaluation enabled and JIT disabled | `Ok(49)` |
| <a id="evl02"></a>EVL02 | FR-23 | Define a fragment containing a type error | Return `Err` and expose none of its names |
| <a id="evl03"></a>EVL03 | FR-23 | Evaluated source requests a foreign call | Reject before executing it |

##### Distributed cases

| ID | Requirement | Input or condition | Required outcome |
|---|---|---|---|
| <a id="dst01"></a>DST01 | FR-29 | Two ranks contribute scalar gradients `[2, 4]` and `[12]` | Global sum 18, count 3, mean 6 |
| <a id="dst02"></a>DST02 | FR-28 | Ranks call different collectives at the same sequence number | Fail the group and discard partial results |
| <a id="dst03"></a>DST03 | FR-29 | A rank fails before the checkpoint manifest commits | Restore the previous committed step into a new generation |
| <a id="dst04"></a>DST04 | FR-29 | One rank reports a nonfinite gradient | Every rank skips the update |
| <a id="dst05"></a>DST05 | FR-28 | Reduce FP8 contributions with encoded values 2 and 4 and scales 0.5 and 2 | Decode first, then return the `f32` sum 9 |
| <a id="dst06"></a>DST06 | FR-28 | Start two `all_reduce` calls of equal shape in opposite orders on two ranks | Pair them by call order and return both correct sums |
| <a id="dst07"></a>DST07 | FR-28 | Call collectives on one group from two concurrent tasks | Reject the conflicting access to the group |
| <a id="dst08"></a>DST08 | FR-28 | Call `all_reduce` on 1e8, 1, -1e8 and 1 as `f32` across four ranks in `standard` mode | Return identical bits to every rank |

##### Compiler interface and builder cases

| ID | Requirement | Input or condition | Required outcome |
|---|---|---|---|
| <a id="abi01"></a>ABI01 | FR-35 | Pass an unsupported IR or C ABI version to the native backend | Reject before lowering or taking ownership of buffers |
| <a id="abi02"></a>ABI02 | FR-35 | C++ reports an object or image that drops a required bounds guard, then one that keeps the guard but no longer lets the access depend on it | Rust rejects both before packaging or loading |
| <a id="abi03"></a>ABI03 | FR-47 | Compile the UI.2 program for CPU compute with software rendering | Use the Rust front end and C++ host backend. Require no GPU image. |
| <a id="bld01"></a>BLD01 | FR-7 | Evaluate `total()` in 1.21 | Add 1, 2, 3 and 4 once each, then return 10 |
| <a id="bld02"></a>BLD02 | FR-7 | Assign a local, then use it in a bare child expression | Emit only the bare child |
| <a id="bld03"></a>BLD03 | FR-7 | Supply a string child to `Total` or attach a suite to a scalar call | Reject at the child or head respectively |
| <a id="bld04"></a>BLD04 | FR-7 | Propagate failure before the last child | Drop initialized values without calling `finish` or emitting the incomplete builder |
| <a id="bld05"></a>BLD05 | FR-7 | A builder keeps a reference to a child local beyond the block | Reject the escaping loan |
| <a id="bld06"></a>BLD06 | FR-7 | Compose layers with statically incompatible feature counts | Reject the second layer before training |
| <a id="bld07"></a>BLD07 | FR-7 | Add a layer that changes the feature count inside a `Sequential` loop | Reject the loop body |

##### UI and packaging cases

| ID | Requirement | Input or condition | Required outcome |
|---|---|---|---|
| <a id="ui01"></a>UI01 | FR-30 | Click `+`, `+`, `-` and `Reset` in UI.2 | Display 1, 2, 1 and 0 in order |
| <a id="ui02"></a>UI02 | FR-30 | Bind two write handlers during a read render | Store action identities and acquire one write loan per dispatch |
| <a id="ui03"></a>UI03 | FR-30 | Replace the target before delivery of a queued action | Drop the stale action even if the key is reused |
| <a id="ui04"></a>UI04 | FR-30 | Reorder keyed siblings, then attempt duplicate keys | Preserve state and focus on reorder. Reject the duplicate tree before commit. |
| <a id="ui05"></a>UI05 | FR-31 | Change only the text color | Repaint without remeasuring the widget |
| <a id="ui06"></a>UI06 | FR-31 | On Windows omit `graphics`, then explicitly select Vulkan | Prefer compatible Direct3D 12 first, then honor the explicit Vulkan choice |
| <a id="ui07"></a>UI07 | FR-31 | Request a mandatory GPU shader on a software-only system | Fail before presenting a partial frame |
| <a id="ui08"></a>UI08 | FR-31 | Animate for zero duration | Show the endpoint on the first sample |
| <a id="ui09"></a>UI09 | FR-32 | Move a node on the canvas, then change a model parameter | Run no computation for the move. Invalidate the model and its dependents for the edit. |
| <a id="ui10"></a>UI10 | FR-32 | Connect ports of incompatible known shapes | Reject the edit and retain the valid graph |
| <a id="ui11"></a>UI11 | FR-33 | Close a window while a worker and a plot submission are active | Cancel, drain and release retained resources once |
| <a id="ui12"></a>UI12 | FR-30 | Activate a focused enabled button through its accessibility action | Invoke the same handler once as for pointer activation |
| <a id="ui13"></a>UI13 | FR-31 | A plot contains one nonfinite sample | Break the line at that index and retain original source indices |
| <a id="ui14"></a>UI14 | FR-33 | A background GPU write precedes an interactive read | Preserve the dependency and visibility transition regardless of priority |
| <a id="ui15"></a>UI15 | FR-30 | Render a parent again with a new input for a mounted child | Replace the input and keep the child's `@state` fields |
| <a id="ui16"></a>UI16 | FR-30 | Insert a conditional sibling above an unkeyed text field | Keep the field's mount, text and focus |
| <a id="ui17"></a>UI17 | FR-30 | Click `Select` in the third row of the UI.4 example | Call `select` once with the identifier of the third row |
| <a id="ui18"></a>UI18 | FR-33 | Finish a job while its window closes and its progress is undelivered | Release both payloads once without blocking the worker |
| <a id="ui19"></a>UI19 | FR-33 | Open a second window from a handler, then close the first | Keep the event loop running until the second closes |
| <a id="ui20"></a>UI20 | FR-31 | On Linux omit `graphics` in a Wayland session without an X11 server, then remove every GPU driver | Open the window with Vulkan, then with software |
| <a id="ui21"></a>UI21 | FR-31 | Hide a Wayland window during an animation, then close it | Pause rendering, keep handling events and close without waiting for a frame callback |
| <a id="pkg01"></a>PKG01 | FR-34 | Change dependency content without changing the locked hash | Fail verification before extraction |

##### Platform and tool cases

| ID | Requirement | Input or condition | Required outcome |
|---|---|---|---|
| <a id="tgt01"></a>TGT01 | FR-40 | Set `profile = "core"` and reach `print` | Reject and show the call path |
| <a id="tgt02"></a>TGT02 | FR-49 | Package a Linux program that needs a glibc symbol newer than 2.34 | Reject and name the symbol |
| <a id="tgt03"></a>TGT03 | FR-40 | Build B.1 and B.2 for `x86_64-windows` on a Linux host | Both programs print their expected output on Windows |
| <a id="tgt04"></a>TGT04 | FR-40 | Add `overflow` to a build profile | Report an unknown key and exit 2 |
| <a id="cli01"></a>CLI01 | FR-38 | Return 256 from `main` as a constant, then as a runtime value | Reject the constant. Report the runtime value and exit with 255. |
| <a id="cli02"></a>CLI02 | FR-38 | Use `medusa run` on a program that reads past the end of a list on Linux, in both profiles | The program names the failed check, index, length, file, line and column on standard error. `medusa` reports `SIGABRT` and exits with 134 |
| <a id="cli03"></a>CLI03 | FR-38 | Run one passing, one failing and one trapping test | Report all three results and exit 1 |
| <a id="cli04"></a>CLI04 | FR-38 | Run a test marked `@test(target=gpu.nvidia)` on a machine without an NVIDIA GPU | Report it as skipped |
| <a id="cli05"></a>CLI05 | FR-38 | Run `medusa test percent`, then repeat with a name that matches no test | Run only tests with `percent` in their file path or name, then exit 2 |
| <a id="cli06"></a>CLI06 | FR-38 | Run `check`, then `build`, on a package whose only type error is in a test | `check` reports the error and exits 1. `build` succeeds and leaves the test out. |
| <a id="evd01"></a>EVD01 | FR-42 | A GPU case passes only on a simulator or software device | Report that level and keep the case deferred, unless 12.2.1 accepts that level for it |
| <a id="evd02"></a>EVD02 | FR-42 | Change a backend after its cases passed on hardware | Defer the affected cases until they pass again |

##### First release additions

| ID | Requirement | Input or condition | Required outcome |
|---|---|---|---|
| <a id="cli07"></a>CLI07 | FR-50 | Run `medusa new demo`, then `medusa run` inside `demo`, then `medusa new demo` again | The new package checks, builds and runs without an edit. The second `new` changes no file and exits 2. |
| <a id="cli08"></a>CLI08 | FR-50 | Run `medusa init` in a folder that already has `src/main.dusa` | Add only the missing files. `src/main.dusa` stays byte for byte the same. |
| <a id="cli09"></a>CLI09 | FR-51 | Run `medusa lint` on a file with an unused import and an unused local | Report both with their source spans, change no file, exit 1 |
| <a id="cli10"></a>CLI10 | FR-51 | Run `medusa doc` on a package with one documented function, whose example has a type error | Write a page for the function, report the error at the example, exit 1 |
| <a id="cli11"></a>CLI11 | FR-51 | Run `medusa bench` on one benchmark | Report sample count, median, 95th percentile and spread, measured in the release profile |
| <a id="cli12"></a>CLI12 | FR-54 | Check a file that uses `@proc_macro`, then one that uses `@vertex` | Name each construct as unsupported in this release at its span, exit 1. No internal fault. |
| <a id="cli13"></a>CLI13 | FR-54 | Check a file with `on gpu:` around tensor code, then build a program with `launch` for Windows | Name each as unsupported in this release at its span, exit 1. No internal fault |
| <a id="cli14"></a>CLI14 | FR-54 | Build with `host = ["x86_64-none"]`, then with the example manifest of 11.1 after emptying `[dependencies]` and leaving only `x86_64-linux` in `host` | Name the first as unsupported and exit 2. Build the second and warn about `gpu.amd`, `amd`, `directx12` and `graphics` |
| <a id="cli15"></a>CLI15 | FR-56 | Run `medusa run b1.dusa` with B.1 in a folder without `Medusa.toml`, then `medusa check` on a file that does not exist | Print the B.1 output and leave no file in the folder. The second names the path and exits 2 |
| <a id="gpu20"></a>GPU20 | FR-6 | Compile one `@math(strict)` kernel for NVIDIA that applies `+`, `*`, `/`, `sqrt` and `fma` to `f32` values, with subnormals, signed zeros and ties among them | Bit for bit the results of the scalar evaluator |
| <a id="gpu21"></a>GPU21 | FR-20 | Launch `scale_kernel` while no NVIDIA device is visible (`MEDUSA_DEVICES` maps `gpu.nvidia[0]` to a name that matches nothing) | `launch` returns `Err(DeviceError.TargetUnavailable)`, nothing is written and the loan ends |
| <a id="gpu22"></a>GPU22 | FR-20 | The driver refuses a submission that was handed over at once, then one that waited in the queue of the runtime, then one whose task was cancelled while the driver was refusing | The event returns `Err(DeviceError.SubmissionFailed)` in the first two runs. In the third the cancellation stays. Nothing is written and each loan ends once |
| <a id="gpu23"></a>GPU23 | FR-20 | Remove the condition `i < N` from `scale_kernel` and launch it with 257 elements in groups of 256 | No write outside the tensor. The event gives `DeviceError.KernelFault` with the indexed write, its span and an index from 257 to 511. The output is discarded |
| <a id="lib06"></a>LIB06 | FR-25 | `parallel for x in xs reduce(total, add, 10.0)` with `total += x`, for `[1.0, 2.0]` and for an empty list | 13.0 and 10.0 |
| <a id="typ07"></a>TYP07 | FR-3 | Match an `Outcome[int]` (2.3) without an arm for `Missing`, then with it | Reject the first and name `Missing`. The second gives the value of the matching arm |
| <a id="typ08"></a>TYP08 | FR-3 | Declare `alias Input = int \| str`, pass a `str`, and use it as `int` before a match | Reject the use before the match. Inside `case` it has the type of that member |
| <a id="obj17"></a>OBJ17 | FR-15 | Call two overloads that match equally well, then add an exact one | Reject the first call and name both. The second takes the exact one |
| <a id="obj18"></a>OBJ18 | FR-15 | Declare `@operator("+")` for a distinct type of the package, then for two `int` operands | Accept the first and use it for `+`. Reject the second |
| <a id="obj19"></a>OBJ19 | FR-15 | Call `predict` through `dyn Predictor[Input=int, Output=int]` for two components, then leave `Output` unbound | Each call runs the method of its component. Reject the unbound type |
| <a id="own16"></a>OWN16 | FR-11 | Reset an arena while a view into it is used later | Reject the reset and name the later use |
| <a id="own17"></a>OWN17 | FR-11 | Store a read loan of a list in a variable in one pass of a loop, change the list in the next pass, then use the variable | Reject the change and name the loan and the later use, although the change stands before the loan in the text |
| <a id="own18"></a>OWN18 | FR-11 | Move an owner inside a loop body, then assign it again before the next pass in a second version | Reject the first as a use after move in the second pass. Accept the second |
| <a id="lin01"></a>LIN01 | FR-58 | Return early between creating and redeeming a `Ticket` of 3.13, then redeem it on both paths | Reject the first and name the value, its creation and the exit. Accept the second |
| <a id="lin02"></a>LIN02 | FR-58 | Use `drop(ticket)`, `_ = move ticket`, and assign a new ticket over a live one | Reject each at its place |
| <a id="lin03"></a>LIN03 | FR-58 | Put a `Ticket` into a record without `@linear`, then return `result[Ticket, int]` and match it | Reject the record and name the field. The arm `Err` owes nothing, the arm `Ok` owes the ticket |
| <a id="lin04"></a>LIN04 | FR-58 | Use `Ticket` as type argument of an own generic record | Reject the argument |
| <a id="lin05"></a>LIN05 | FR-58 | Redeem a ticket inside a loop that can run twice, then after a `?` that can leave before it | Reject the first as a use after move, the second at the `?` |
| <a id="lin06"></a>LIN06 | FR-58 | Hold a ticket across an `await`, then again with an `errdefer` that consumes it | Reject the first at the `await`, accept the second. After a cancellation the action ran once |
| <a id="err02"></a>ERR02 | FR-59 | Register `defer` A, `errdefer` B and `defer` C, then leave with `Ok`, with `return Err` and by `?` | C, A for `Ok`. C, B, A for the two others, and the error is unchanged |
| <a id="err03"></a>ERR03 | FR-59 | `errdefer (move t).abort()`, then a step that fails, then in a second run `return (move t).commit()` with a `commit` that fails | The first run aborts once. The second does not call `abort` |
| <a id="err04"></a>ERR04 | FR-59 | Use `errdefer` in a function that returns `int`, then put a `?` into its action | Reject both |
| <a id="tst01"></a>TST01 | FR-60 | A property that fails for each list with a negative number after a positive one, with 1,000 trials | Fail with a list of two elements, name the seed, write a replay file, exit 1. A second run gives the same report except for the time |
| <a id="tst02"></a>TST02 | FR-60 | A property that traps by reading past the end for lists longer than 3 | The runner survives and reports a list of 4 elements with the failed check |
| <a id="tst03"></a>TST03 | FR-60 | Run the replay file of TST01, then again after the parameter became `list[str]` | The same failure with exit 1, then exit 2 naming the file |
| <a id="tst04"></a>TST04 | FR-60 | A property over a refinement that accepts no value that is found, and one with `reach` for a name that is never met | Both fail, each with its own reason |
| <a id="tst05"></a>TST05 | FR-60 | A property over two tensors of rank two that fails only for an axis of length zero, with an unrelated shape error for other shapes | The report keeps the first failure and does not end at the shape error |
| <a id="tst06"></a>TST06 | FR-61 | `@budget(heap_allocations=0)` on a test that appends to an empty list, then on one that only adds numbers | Fail the first and name `append`, the limit 0 and the count. Pass the second |
| <a id="tst07"></a>TST07 | FR-61 | A test with `@budget(buffer_copies=1)` whose two child tasks copy one list each | Fail with the count 2 |
| <a id="tst08"></a>TST08 | FR-61 | `bench --save a`, add one `.copy()`, `bench --compare a`, then `--compare b` | Show one more copy than before and exit 0. The last names `b` and exits 2 |
| <a id="tst09"></a>TST09 | FR-62 | Two tasks load an `atomic`, reach a checkpoint and store the value plus one, under `@test(schedules=100)` | Find an order that loses an update, and repeat it with `--replay` |
| <a id="tst10"></a>TST10 | FR-62 | Sleep for one hour under `schedules`, then wait for a channel that nobody closes or sends to | The first passes in less than a second. The second fails and names the `receive` |
| <a id="asy11"></a>ASY11 | FR-63 | `timeout` on a task that sleeps longer, whose `defer` writes a mark | `Err(Elapsed)`, and the mark was written before the call returned |
| <a id="asy12"></a>ASY12 | FR-63 | `first_ok` with one task that fails, one that succeeds and one that would sleep, then with two that fail | The success, with the sleeper cancelled and drained. Then both errors in the order of the tasks |
| <a id="cmp01"></a>CMP01 | FR-64 | `@compare` with a planted fault in one backend that shows only for odd lengths | Name the backend, the smallest odd length and both results |
| <a id="cmp02"></a>CMP02 | FR-64 | `@compare` for `cpu` and `gpu.amd` on a machine without an AMD GPU | Compare the CPU with the reference and name `gpu.amd` as skipped |
| <a id="bud01"></a>BUD01 | FR-65 | A function with `@budget(transfer_bytes=0)` whose inputs lie on two devices | Reject it and name the operation that needs the transfer |
| <a id="svc01"></a>SVC01 | FR-66 | Run one function with the real `FileSystem` and with files in memory that fail at the second read | The same result for good files, then the `Err` of the failed read |
| <a id="svc02"></a>SVC02 | FR-66 | Call `Clock.now` in a function with `where effects none` and pass a clock that stands still | Reject the call |
| <a id="sel01"></a>SEL01 | FR-67 | Change a body that one of two tests reaches through a generated helper, then run `test --affected` | Run this test and reuse the other. A test that reads a file runs in any case |
| <a id="hot01"></a>HOT01 | FR-68 | Change the text of a widget while a counter stands at 3 and a task runs, then change the type of the state | Keep 3 and finish or cancel the task once. Then start the state new and say so |
| <a id="lsp05"></a>LSP05 | FR-52 | Type an error and correct it while the check of the wrong text still runs | The message of the wrong text never appears after the correction |
| <a id="cli16"></a>CLI16 | FR-35 | Let the native library abort during `medusa build` by a planted fault | Report an internal fault that names the function, exit 3, publish nothing |
| <a id="gpu24"></a>GPU24 | FR-20 | Call `std.math.sin` in a kernel | Name it as unsupported in kernels in this release, exit 1 |
| <a id="saf04"></a>SAF04 | FR-36 | Add from two threads under a `mutex` 100,000 times each | The sum is exactly 200,000 |
| <a id="saf06"></a>SAF06 | FR-36 | Hold a `mutex` guard across an `await` | Reject the `await` and name the guard |
| <a id="saf05"></a>SAF05 | FR-36 | Send three values through a channel of capacity 2, close it and receive four times | The three values in order, then absence |
| <a id="pln07"></a>PLN07 | FR-45 | Put `on gpu:` around a tensor operation on a machine without a GPU, then with one | `DeviceError.TargetUnavailable` without a CPU substitute, then run on the GPU |
| <a id="tgt05"></a>TGT05 | FR-57 | Build a program for `x86_64-none` with its own entry and abort handler, and start it in an emulator | It runs, and a trap reaches the abort handler |
| <a id="lsp01"></a>LSP01 | FR-52 | With B.1 open in VS Code, change `Grade(96.0)` to `Grade(101.0)` without saving | Show the same code, text and span as `medusa check` gives for that text |
| <a id="lsp02"></a>LSP02 | FR-52 | Undo the change of LSP01 | The message disappears |
| <a id="lsp03"></a>LSP03 | FR-52 | Send a file with an unclosed string and wrong indentation, then a correct one | Report the errors, keep running and answer for the correct file |
| <a id="lsp04"></a>LSP04 | FR-52 | In B.1 ask for the type at `score` in `report`, for the definition of `average`, and for formatting | Show `f64`, go to `fn average`, and give the same text as `medusa fmt` |
| <a id="web01"></a>WEB01 | FR-53 | Build the site with an example that does not pass `medusa check` | The build fails and names the page and the example |
| <a id="web02"></a>WEB02 | FR-53 | Open the site with a dark system theme, then use its theme button and reload | It starts dark, changes to light and stays light |
| <a id="web03"></a>WEB03 | FR-53 | Follow every internal link of the built site | Each leads to an existing page and heading |
| <a id="ins01"></a>INS01 | FR-55 | On a fresh Fedora 45 without LLVM or Rust, follow only the published install steps, then run B.1 | The program prints the B.1 output, and `medusa --version` names the release |
