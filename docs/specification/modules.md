# Modules and compile-time code (8)

Part of the [Medusa specification](../specification.md). Clause numbers are fixed.

### 8. Modules and compile-time code

Requirements · FR-22 · FR-23 · FR-38 · FR-39

#### 8.1 Packages, imports and visibility

Each `.dusa` file under `src/` defines a module. Resolve `src/models/linear.dusa` as `models.linear`. Prefix external imports with the package name. Compare paths case-sensitively and reject case-fold collisions. A package may contain both `src/main.dusa` for an executable and `src/lib.dusa` for library exports.

```medusa
import std.math as math
from std.ml import Linear, Adam
public from models.linear import Regressor
```

Imports bind names locally. Without `as`, an import binds the last component of its path, so `import std.math` binds `math`. A package root such as `std` is visible only in import paths and does not conflict with the prelude function `std`. Reject `import std` alone. A public import re-exports accessible declarations. Reject wildcards, duplicate bindings and package dependency cycles. Collect declarations before checking mutually recursive functions. Reject cyclic constant evaluation and recursive layouts without indirection. Modules cannot execute initialization statements. Initialize runtime services from `main` or from the start function of an exported library (9.1.1). Only GPU devices are opened before `main` ([driver](contracts.md#between-runtime-and-driver)).

Hosted `main` takes no runtime arguments. For synchronous or asynchronous entry, `unit` and `Ok(())` exit with status zero. An `i32` result supplies the exit status and must lie in 0 to 255, because Linux keeps only the low 8 bits. Reject a known value outside that range. Report a dynamic one to standard error and exit with 255. A trap ends the process with `SIGABRT` on Linux and a fail-fast status on Windows. For `result[unit, E]` require printable `E`, print an unhandled `Err` to standard error and exit with 1.

#### 8.2 Compile-time operations and reflection

`comptime fn` requires compile-time inputs and outputs. `comptime expression` forces evaluation during compilation. Permit checked arithmetic, aggregates, bounded loops, type queries and pure calls. Reject ambient file, network or clock access, runtime pointers, mutable globals, device launches and unbounded recursion. Hash manifest-declared resources as build inputs. Report the evaluation stack on exceeding published limits.

`@reflect` emits a versioned descriptor of exposed names, type IDs, permitted constructors and public fields. Persistent schemas need an explicit ID. Reflection grants neither private access nor mutation rights. Built-in derivation supports equality, hashing, display and serialization when all members qualify. User-defined derivation follows 8.4.

#### 8.3 Attributes and documentation

Attributes apply to the next declaration, field or parameter. Compiler attributes include `@link` (9.1), `@test` and `@bench` (11.2.3), `@property` (11.2.4), `@budget` (11.2.5), `@compare` (11.2.7) and `@linear` (3.13). Resolve compiler attributes and imported procedural macros before rejecting unknown attributes. Express capability requirements through variants or explicit features. Target filtering cannot silently remove public declarations. Generate API documentation from the interface metadata in 11.4. Compile documentation tests in isolated example modules.

#### 8.4 Procedural macros

A procedural macro is a host compile-time function marked `@proc_macro`. It accepts an owned `syntax.Item` and read-only `syntax.Args`, and returns `result[list[syntax.Item], syntax.Error]`. Import the macro by name and invoke it as a declaration attribute. The returned sequence replaces the annotated declaration. An empty sequence removes it.

```medusa
import std.syntax as syntax

@proc_macro
public comptime fn traced(owned item: syntax.Item, args: syntax.Args) -> result[list[syntax.Item], syntax.Error]:
    return syntax.instrument_calls(move item, args)
```

`std.syntax` exposes declaration, statement and expression nodes, source spans, traversal, construction and replacement. `syntax.instrument_calls` inserts a trace operation before each original call in the annotated function. Preserve argument evaluation order and evaluate each argument once. Reject a non-function input. Generated effects participate in normal checking. Reject `@traced` when the function contract forbids tracing.

1. Compile macro providers before users. Reject cyclic expansion dependencies. Load only explicitly authorized providers under 11.3.
2. Expand outer attributes first, in source order. Remove the invoking attribute before passing the item. Resolve generated names at the definition site unless explicitly bound to caller syntax. Preserve source spans and isolate fresh identifiers.
3. Enforce 8.2 and declared limits on steps, expansion depth and output size. Cache by provider digest, input syntax, edition, target configuration and declared resources. Reject an invalid result with its expansion trace.
4. Resolve and check expanded declarations, including visibility, specialization, ownership, effects and device eligibility. A macro cannot emit trusted IR or grant itself additional permissions.

#### 8.5 Runtime source evaluation

`std.eval` provides typed host sessions for scripts and notebooks. `session.eval[T](source)` evaluates one expression and returns `result[T, EvalError]`. `session.define(source)` compiles a module fragment and returns `result[unit, EvalError]`. An accepted fragment adds declarations to the session. Recheck OOP.15–OOP.16 against the session graph. Reject duplicate definitions or any change to an existing resolution. Publish no declarations on failure.

```medusa
import std.eval as eval

fn calculate() -> result[i64, eval.EvalError]:
    session = eval.Session()
    session.define("fn square(x: i64) -> i64 = x * x")?
    return session.eval[i64]("square(7)")
```

With `source_eval` enabled, `calculate()` returns `Ok(49)`. Parse source under the session edition, require the requested result type and run the normal type, access, lifetime and effect checks before execution. Name resolution sees only the session, a pure prelude and explicitly supplied bindings. Inputs and results must be owned or copyable values with compatible type identities. Reject references into caller or session storage.

Execute checked code in the host evaluator or, when enabled, compile the checked fragment under 6.6 with the evaluator as baseline. Sessions cannot run build macros, load dependencies, call foreign code, enter `unsafe` blocks or acquire undeclared effects. Return diagnostics for parse, type, policy and resource-limit failures. Ordinary traps retain 4.1 semantics. Isolate untrusted evaluation in a separate resource-limited process. Evaluation and compilation never run inside a device kernel.
