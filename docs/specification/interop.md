# Interoperability (9)

Part of the [Medusa specification](../specification.md). Clause numbers are fixed.

### 9. Interoperability

Requirements · FR-24 · FR-37

#### 9.1 Native boundary

```medusa
@link(library="example", symbol="c_length")
extern "C" fn c_length(data: ptr[u8], count: usize) -> usize
```

Each foreign declaration requires an ABI, symbol, calling convention and contracts for ownership, nullability, extent, aliasing, thread affinity and failure. The ABI string sets the calling convention. `@link` names the library and symbol. The symbol defaults to the function name. The library `example` means `libexample.so` on Linux and the import library of `example.dll` on Windows. Omit `library` when the host process supplies the symbol. State borrows and effects in `where` lines (3.2.1) and the remaining contracts in the documentation block. Treat every `ptr[T]` as nullable. The example gives the signature only. For `c_length` the wrapper must establish that `data` permits reading `count` bytes through the call.

Use the C type names from `std.ffi` in foreign signatures, because C types vary between targets. Medusa `int` is 64-bit, while C `int` is 32-bit. Warn on `int` in an `extern "C"` signature.

| `std.ffi` name | Linux | Windows |
|---|---|---|
| `c_char` | `i8` | `i8` |
| `c_int`, `c_uint` | `i32`, `u32` | `i32`, `u32` |
| `c_long`, `c_ulong` | `i64`, `u64` | `i32`, `u32` |
| `c_longlong`, `c_ulonglong` | `i64`, `u64` | `i64`, `u64` |
| `c_size` | `usize` | `usize` |
| `c_wchar` | `i32` | `u16` |

Pass ABI scalars, raw pointers, verified `@repr(C)` values and opaque handles directly. Represent slices and UTF-8 text by pointer and byte or element count with explicit units. Check lengths before size calculations. Validate tags, payloads and text before constructing safe values. Reject native strings, generic signatures, trait tables and unwinding across the boundary.

The allocating side supplies the matching destructor. C callbacks require a context pointer and status code. Retained callbacks require owned registration and draining before release. Call foreign functions under 3.11. Rust and C++ integrations use C-compatible shims. Native Medusa ABI stability across compiler versions is unspecified.

##### 9.1.1 Exported functions

```medusa
public extern "C" fn each_index(count: i32, callback: extern "C" fn(ptr[u8], i32) -> i32, context: ptr[u8]) -> i32:
    for i in 0 to count:
        unsafe:
            status = callback(context, i)
            if status != 0:
                return status
    return 0
```

An `extern "C"` function with a body is a definition that C can call. `public` adds its symbol to the library interface. Restrict its signature to the types in 9.1. `extern "C" fn(...) -> T` is the type of a C function pointer. Calling one is unsafe (3.11).

The `library` setting in 11.1 builds `src/lib.dusa` as a shared or static library with a generated C header. The header also declares a start and a stop function, prefixed with the package name. The host calls start before any function that uses Host services and stop after the last such call. Stopping cancels and drains outstanding work under 5.1 and 5.3. Both return a status code.

A trap inside a library aborts the host process (4.1). Report expected failures through status codes or `Err`.

#### 9.2 Python and array exchange

The optional `medusa.python` host bridge owns opaque Python handles. Acquire required interpreter access before use. Translate Python exceptions into bridge errors and a returned `Err` into a Python exception. A trap still aborts the Python process, so exported functions should return `result` for invalid external input. Python calls delimit scheduling regions. Release interpreter access during native work only while the operation is independent of Python state.

`@python.export` exposes a `public` function to Python when the package is built with `library = "python"` (11.1). Importing the module starts its Host services. Interpreter shutdown stops them.

```medusa
import medusa.python as python

@python.export
public fn average_loss(losses: tensor[f32, (?,)]) -> result[f32, StatsError]:
    return try_mean(losses)
```

An empty array raises a Python exception because `try_mean` returns `Err`.

For zero-copy exchange, verify element type, shape, device, extents, strides, alignment, permissions, lifetime and stream dependencies. Prevent conflicting writes throughout a read loan. Mutable imports require exclusivity. If only a synchronized snapshot is safe, require an explicit copy. Otherwise reject the import.

A versioned DLPack adapter consumes a transfer capsule once. Retain the exporter's storage and release callback until the final access completes. Invoke the callback exactly once. No implicit execution of foreign callbacks on devices.

#### 9.3 Model exchange

Optional SafeTensors and ONNX adapters declare supported versions, types and operators. Validate dimensions, byte ranges, allocation limits and operator semantics before execution. Report unsupported nodes and reasons. A host bridge must be an explicit dependency. Treat tensor bytes solely as data.
