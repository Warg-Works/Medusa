# Source and syntax (1)

Part of the [Medusa specification](../specification.md). Clause numbers are fixed.

### 1. Source and syntax

Requirements · FR-1 · FR-2 · FR-3 · FR-4 · FR-5 · FR-6 · FR-7 · FR-11 · FR-15 · FR-21 · FR-39 · FR-41

#### 1.1 Block structure

Use UTF-8 without a byte order mark. Normalize CRLF to LF, also inside strings, and reject a carriage return elsewhere. A file has at most 16 MiB. A block header ends with `:` and a logical newline. Indent each block four spaces. Dedent to a previous level. Reject indentation tabs, semicolon separators and empty blocks. Use `pass` for an empty operation.

Ignore blank and comment-only lines for indentation. Inside balanced delimiters, physical newlines continue the statement. Backslash continuation is invalid. The indentation of a line is the spaces before its first token or block comment. A tab between tokens counts as a space. Blocks, brackets, prefixes and right associative operators nest at most 128 levels deep. What stands in the innermost level is none of its own. At EOF close the last logical line, then emit outstanding dedents.

Identifiers match ASCII `[A-Za-z_][A-Za-z0-9_]*` and are case sensitive. Leading underscores have no visibility effect. A standalone `_` discards a value.

Reserve `alias`, `and`, `as`, `async`, `await`, `borrow`, `break`, `case`, `component`, `comptime`, `continue`, `defer`, `delegate`, `discard`, `dyn`, `elif`, `else`, `enum`, `errdefer`, `fn`, `for`, `from`, `if`, `implements`, `import`, `in`, `inherit`, `is`, `launch`, `loop`, `match`, `move`, `not`, `or`, `parallel`, `pass`, `record`, `requires`, `return`, `shared`, `spawn`, `task_group`, `trait`, `unsafe`, `use`, `weak`, `where`, `while` and `with`. Treat `to` as a range keyword except in function names and member access. A field, parameter or variable cannot be named `to`. `step` is a range keyword only directly after `to` or `to+`, or after a completed stop bound. Elsewhere it is an ordinary identifier. Write `(step)` to use such a variable as a stop bound. Other word terminals are contextual keywords or literals (Appendix A).

#### 1.2 Variables and constants

After leading underscores, a lowercase initial denotes a mutable binding. A constant name contains at least one uppercase letter and otherwise only uppercase letters, digits or underscores. Reject other value names. Use `snake_case` for variables, functions, fields and modules, `UPPER_SNAKE_CASE` for constants and PascalCase for user-defined types, traits and variants. Generic parameters have a separate naming context. Formatting preserves identifiers.

```medusa
name = "Stacy"
NAME = "Stacy"
num: int = 7
num = f32(num)
num = num + 0.5
NUM: int = 7
converted = f32(NUM)
```

Initialize a constant once. Module constants require compile-time values with no mutable storage. Local constants allow runtime initialization. Reject reassignment, retyping, shadowing and writes through a constant, including interior writes. Independent handles can still modify shared storage. Moving a noncopyable local constant consumes it permanently.

##### 1.2.1 Type transitions

Only a direct, explicit conversion assigned to a mutable local can change its static type. In `num = f32(num)` evaluate the right side under the old type. End temporary reads and check that no live loan prevents replacement (3.8). Commit the new binding only after conversion succeeds. An unconsumed source survives a failed conversion.

Each reachable predecessor of a control-flow join must supply the same type for each surviving binding. Check loop entry, back edges, `continue` and exits. Assigning a member to an explicit union preserves its union type. Fields, elements, parameters, captured storage and module bindings have fixed types. An alias cannot retype its referent.

##### 1.2.2 Type annotations

Infer local types under 2.10. Annotate named function parameters and non-unit returns. An omitted return type means `unit`. Closures may use an expected signature.

##### 1.2.2a Annotation syntax

Whitespace on either side of the annotation colon is optional. Format `id:u32`, `id :u32`, `id: u32` and `id : u32` as `id: u32`. Section 2.2.1 defines constraint blocks.

##### 1.2.3 Numeric types and literals

| Kind | Types |
|---|---|
| Integers | `i8`, `i16`, `i32`, `i64`, `u8`, `u16`, `u32`, `u64`. `int` and `isize` alias `i64`. `usize` aliases `u64` and matches C `size_t`. Lengths and dimensions are `int`. |
| Floating point | `f8e4m3fn`, `f8e5m2` (1.2.8), `f16`, `bf16`, `f32` and `f64`. `float` aliases `f64`. |
| Extended integers | `i128` and `u128` on the host. Device execution requires a supporting variant. |

Parse decimal numbers and `0x`, `0b`, `0o` integers exactly. Allow underscores only between digits, and a decimal point only between two digits, so `1.` and `.5` are errors and `1.abs()` calls a method. Decimal fractions or exponents denote floating literals. Apply the sign before checking the signed minimum.

1. A numeric conversion receives the exact mathematical value of a direct literal argument (1.2.5).
2. Otherwise use an expected scalar type. In arithmetic a typed operand supplies context to an untyped literal of the same kind or to an integer literal paired with a float. An integer literal must fit exactly. A floating literal rounds once to the expected floating format, nearest with ties to even. Reject overflow and implicit float-to-integer conversion. A literal also takes the type of a typed value that it must agree with, within the same limits: the other side of a comparison, the other arm of a conditional expression, the other items of a list or set, the other values of `break` in one loop, and the other argument of `min` or `max`. An integer literal that does not fit the integer it is compared with falls under rule 3, because integers compare by mathematical value (1.2.6).
3. Without a determining context in the statement that holds the literal, default integers to `int` and floats to `float`. A later use does not change that type ([D-41](decisions/D-41.md)). An enclosing result annotation cannot turn two integer literals into floating operands of `/`.

##### 1.2.4 Integer overflow

Check every build profile. Reject a statically known violation on a reachable path. Trap on a dynamic violation. For addition, subtraction and multiplication, `checked.add` and its counterparts return `result[T, ArithmeticError]`, `wrapping.add` reduces modulo `2**width`, and `saturating.add` clamps to the type limits. These explicit policies also apply to constant operands.

Require `0 <= shift < width`. Left shift checks overflow. Right shift sign-extends signed values and zero-fills unsigned values. Bitwise operations use two's complement.

##### 1.2.5 Numeric conversions

`T(x)` converts a numeric value. Reject known failure and trap on dynamic failure. `T.try_from(x)` returns `result[T, ConversionError]` and succeeds only if `T` holds the exact value, including for failure known statically. Conversions between `char` and integers follow 1.11.

| Plain `T(x)` | Semantics |
|---|---|
| Any number to a floating type | Round once to nearest, ties to even. Fail on overflow. |
| Integer to integer | Preserve the value. Fail outside the destination range. |
| Floating to integer | Require an explicit mode unless the operand is a constant with an integral value. |

Thus `v: f32 = 0.1` and `f32(0.1)` give the same value, `f32(16777219)` yields `16777220` and `f32.try_from(0.1)` returns `Err`.

| Explicit mode | Semantics |
|---|---|
| `round` | Nearest representable value, ties to even. Reject overflow. |
| `floor`, `ceil`, `truncate` | Round toward negative infinity, positive infinity or zero before checking the integer destination. |
| `wrap` | Integer to integer only. For a destination of `w` bits, reduce modulo `2**w`. |
| `saturate` | Clamp finite values to the destination range. Within it, round to a floating type and require an exact value for an integer type. |

Name the mode in the call, as in `i32(x, mode=floor)`. Reject NaN and infinities for integer destinations. Float casts preserve signed zero and NaN classification. A cast of infinity preserves its sign if the destination supports infinity and fails otherwise. NaN payloads are unspecified.

##### 1.2.6 Implicit numeric promotion

For arithmetic, widen FP8 inputs under 1.2.8 before contextual literal typing. After literal typing, leave equal types unchanged. Choose the least common type that represents every value of each typed operand. Two integers require an integer. A floating operand requires a floating result with sufficient precision, range and subnormal support. Never introduce a type that no operand has if it is 128 bits wide or, in device code, `f64`. If no unique least type remains, require a cast. Promotion never changes a source binding.

When a tensor, vector or matrix meets a scalar of the same kind, integer or floating, convert the scalar to the element type under 1.2.5 instead. An `f64` learning rate thus scales an `f32` tensor without widening it. Comparisons between integer types compare mathematical values and need no common type. Other comparisons use the common type.

| Operands | Common type |
|---|---|
| `i8` and `u8` | `i16` |
| `i32` and `f32` | `f64` on the host, none in device code |
| `f16` and `bf16` | `f32` |
| `i64` and `f32` | None |
| `int` and `float` variables | None. `count * 0.5` also fails for an `int` variable `count`. Write `f64(count) * 0.5`. |
| `i64` and `u64` | None |
| `f32` tensor and `f64` scalar | `f32` elements |

##### 1.2.7 Floating-point arithmetic

| Function mode | Contract |
|---|---|
| `standard`, default | Follow `strict` except in `@`, floating reductions and floating collectives (10.6). Those may use any order, fused operations and wider intermediates within their published error bounds. Vulkan compute may also flush subnormals (7.7). |
| `strict` | Round basic operations to nearest, ties to even. Preserve subnormals, signed zero, expression order and the reduction tree in 10.1. Prohibit implicit contraction. Prohibit implicit precision reduction except for the scalars in 1.2.6. `fma` requests one rounding. |
| `deterministic` | Apply strict rules and fix algorithm, schedule and random stream for the same build, target and inputs. Reject nondeterministic operations. |
| `relaxed` | Permit reassociation, contraction and alternative reduction trees. |
| `fast` | Also permit documented approximations and subnormal flushing. |
| `shader`, default in shader stages | Follow the precision, rounding and subnormal rules that the selected graphics API publishes (7.7). |

`@math(mode)` fixes the contract of a function and its specializations. Callers cannot weaken it. A function without the attribute uses its caller's mode, so one setting reaches the library code below it. Record an unset mode as inherited in the public interface. A function value or `dyn` entry keeps the mode of the code that created it. When a value enters `deterministic` code from another mode, reject it if it contains a callable or `dyn` type that does not name `Deterministic` (3.2.1). Code entered from outside Medusa or started by its runtime begins in `standard` unless the project selects another mode (11.1). Shader stages begin in `shader`.

All modes retain safety checks. Exclude unsupported targets. Publish the domain and error bounds of each mathematical library operation per target. Determinism does not guarantee bitwise agreement across targets.

##### 1.2.8 FP8 formats and arithmetic

Use the byte layouts in [OCP OFP8 1.0, section 5](https://www.opencompute.org/documents/ocp-8-bit-floating-point-specification-ofp8-revision-1-0-2023-12-01-pdf-1#page=13). `f8e4m3fn` uses OCP E4M3 and `f8e5m2` uses OCP E5M2. Each value occupies one byte. Bit 7 is the sign. Both formats preserve signed zeros and subnormals. The remaining seven bits encode the exponent followed by the fraction.

| Type | Exponent bits / bias | Fraction bits | Min positive subnormal | Min positive normal | Max finite | Special magnitudes (sign removed) |
|---|---|---|---|---|---|---|
| `f8e4m3fn` | 4 / 7 | 3 | 2⁻⁹ | 2⁻⁶ | 448 | `0x7F` NaN. No infinity. |
| `f8e5m2` | 5 / 15 | 2 | 2⁻¹⁶ | 2⁻¹⁴ | 57,344 | `0x7C` infinity, `0x7D`–`0x7F` NaN |

For exponent field `e`, fraction field `f`, fraction width `m` and bias `b`, decode special magnitudes first. For `e = 0` the magnitude is `(f / 2**m) * 2**(1 - b)`. Otherwise it is `(1 + f / 2**m) * 2**(e - b)`. Apply the sign bit last.

Casts follow 1.2.5. Only explicit quantization (10.3.1) maps conversion overflow to special values. Raw byte copies preserve all bits. Require the format identifier in serialized and foreign tensors.

Widen FP8 operands to `f32` for binary arithmetic, `fma` and `@` before applying the ordinary promotion rules. Negation preserves the element type. Never narrow an arithmetic result to FP8 implicitly. A plain cast uses the encoded value without scaling. Use native instructions or equivalent lowering only when encoding, rounding, accumulation and special values match the selected policy. Otherwise exclude the variant under 6.2.

#### 1.3 Function declarations

```medusa
fn scale(x: f32, factor: f32 = 2.0) -> f32:
    return x * factor

fn square(x: f32) -> f32 = x * x
```

Named functions and bound methods are first-class values. Calling `async fn` produces a task whose completion type is the declared return type (5.1).

#### 1.4 Returns

A non-unit block must return explicitly, propagate failure or diverge on every reachable path. An expression body after `=` returns its value. Bare `return` returns `()` of type `unit`. Returned views obey 3.4.

#### 1.5 Arguments and defaults

```medusa
fn generate(seed: int, /, *, steps: int = 20, guidance: f32 = 7.5):
    pass
```

Parameters before `/` are positional-only. Parameters after `*` or a variadic `*values: T` are named-only. The variadic parameter collects remaining positional arguments as a read-only sequence. Each marker may appear once. Place `/` before the star and required positional parameters before optional ones.

Evaluate the callee and supplied arguments once in source order. Reject duplicate, unknown or missing required arguments. Defaults are pure compile-time expressions. Instantiate omitted defaults per call in declaration order with independent mutable storage.

#### 1.6 Scope and shadowing

Unannotated assignment updates the nearest visible mutable binding or creates a local if no binding exists. An annotated declaration in a nested block shadows a variable. Evaluate its initializer before introducing the new binding. Reject same-block redeclaration. A parameter or local may reuse the name of a function, module or prelude entry. It hides that entry until its scope ends.

Branch-local bindings expire at block exit. Loop targets and pattern bindings scope over their body, including applicable guards. Declare a shared result before a branch to initialize it on multiple paths.

#### 1.7 Control flow

`if`, `elif` and `while` require `bool`. Evaluate only the selected conditional arm. Sequential `for` follows source iteration order. A value-producing `loop` requires matching types on all reachable `break expression` exits. `continue` runs local cleanup before the next iteration. Section 5.2 governs parallel loops.

##### 1.7.1 Ranges

`to` excludes the endpoint. `to+` includes it when reached. `0 to 100` yields 0 through 99. `100 to+ 0 step -1` yields 100 through 0. With equal endpoints only the inclusive form yields a value.

Evaluate integer bounds and step once. A typed bound gives its type to an untyped literal bound, so `0 to count` yields `i32` values for an `i32` count. Then promote bounds to their common integer type. The step is a signed displacement, default +1. It may have any integer type, and a literal step does not take its type from the bounds ([D-42](decisions/D-42.md)). Reject a known zero step and trap on a dynamic zero. A step pointing away gives an empty range. Compare the mathematical next value to the endpoint before incrementing to prevent wraparound. Open bounds require a slice. Use `linspace` for floating progressions.

#### 1.8 Pattern matching

Evaluate the subject once. Test arms in source order without fallthrough. Patterns include literals, ranges, tuples, fields, variants, union types, alternatives and `_`. Alternatives must bind identical names and types.

Guards borrow read-only. Commit bindings and moves only after the guard succeeds. Guarded arms cannot establish exhaustiveness. Reject incomplete matches and warn on unreachable arms. Value arms use `case pattern => expression` and require a common static result type.

#### 1.9 Operators

Precedence decreases down the table and within rows marked "then". Binary operators associate left unless specified. Evaluate operands left to right subject to short-circuiting and branch selection.

| Group | Operators |
|---|---|
| Postfix | Call, indexing, `.` including trait qualification, `?.`, propagation `?` |
| Power | `**`, right associative, allows a prefix on the right |
| Prefix | `+`, `-`, `~`, `move`, `borrow`, `await`, `spawn`, `comptime`, `shared`, `weak` |
| Products | `*`, `/`, `//`, `%`, matrix multiplication `@` |
| Sums and shifts | `+ -` then `<< >>` |
| Bitwise | `&` then `^` then vertical bar |
| Range | `to` or `to+` with optional `step`, non-associative |
| Comparison | `==`, `!=`, `<`, `<=`, `>`, `>=`, `is`, `is not`, `in`, `not in` |
| Logic | `not` then `and` then `or`, Boolean operands only |
| Recovery and choice | `??` then `a if test else b`, both lazy and right associative |

Chained comparisons evaluate each middle value once and stop at the first false result. `and` and `or` short-circuit. The conditional evaluates its test first. Assignment is a statement. Compound assignment evaluates its destination address once. Its forms are `+=`, `-=`, `*=`, `/=`, `//=`, `%=`, `@=`, `**=`, `&=`, `|=`, `^=`, `<<=` and `>>=`. Each computes the result of its operator under the same rules and checks, then assigns it. Tokenize `to+` as one token. Write `to +x` for an exclusive bound with unary plus.

Integer `**` requires a nonnegative exponent and keeps the type of its base. Reject a known negative exponent and trap on a dynamic one. Overflow follows 1.2.4, and `0 ** 0` is 1. Floating `**` uses the common type of its operands and the error bound published for `pow` (1.2.7).

#### 1.10 Division and modulo

`/` requires a floating operand and a common type under 1.2.6 after contextual typing. `7 / 2` fails. `f64(7) / 2` yields `3.5`. Floating division follows IEEE special-value rules.

Integer `//` rounds toward negative infinity. For nonzero `b`, `a % b` is zero or has the sign of `b` and satisfies `a = b * (a // b) + a % b` in mathematical integers. Thus `-7 // 2` yields `-4` and `-7 % 2` yields `1`. A zero integer divisor fails. Division also fails if the quotient cannot be represented. Minimum signed integer modulo minus one yields zero without computing an overflowing quotient. `trunc_div` and `rem` truncate toward zero. Use explicit math functions for floating floor division and modulo.

#### 1.N1 Built-in names

Built-in types use lowercase, including `str`, `char`, `bytes`, `bool`, `unit`, `option`, `result`, `shared` and the containers in 1.14. Boolean literals are `True` and `False`. Standard variants include `Some`, `None`, `Ok` and `Err`. Built-in options such as `floor`, `omit` and `seq_cst` are lowercase words that only the receiving parameter interprets. They remain ordinary names elsewhere.

#### 1.11 Strings

`str` holds immutable UTF-8. Literals may use static storage. Owned strings move. `char` represents one Unicode scalar. `len(text)` counts scalars and `byte_len(text)` counts bytes. Reject integer indexing on `str`. Use `chars`, `bytes_of` or `graphemes`. Byte ranges exposed as text must start and end at scalar boundaries.

Single or double quotes delimit strings. Triple quotes allow newlines. The `r` prefix disables escape processing. Ordinary escapes include backslash, quotes, `\n`, `\r`, `\t` and `\u{...}` for a valid scalar, with one or more hexadecimal digits. Leading zeros are allowed. The `$` prefix enables interpolation. Evaluate fields once from left to right. Double braces escape braces. A field may contain strings with either quote and further fields. The first `:` outside of its brackets and strings begins the format suffix. A line break inside a field needs triple quotes. A format suffix can set alignment, width and precision. Formatting produces owned text unless sent directly to a writer.

```medusa
message = $"Hello, {name}"
summary = $"Mean = {mean(grades):.2f}"
```

A literal of exactly one scalar, counted after escape processing, takes type `char` where `char` is the expected type: an annotated binding, a parameter, a return, a pattern for a `char` subject or a comparison with a `char` operand. Either quote style works. Without that context it is a `str`. It is also a `str` where both types are acceptable, as among overloads. Reject any other literal where `char` is expected, including an interpolated one.

```medusa
comma: char = ','           # A char
is_comma = letter == ','    # A char, because letter is one
label = ','                 # A str
```

`char(text)` converts a `str` of exactly one scalar. As in 1.2.5, reject a known failure and trap on a dynamic one. `char.try_from(text)` returns `result[char, ConversionError]`.

`T(c)` converts a `char` to an integer type `T` and yields its scalar value under the integer rules of 1.2.5, so `u32(c)` always succeeds. `char(n)` converts an integer that is a Unicode scalar value: 0 to `0x10FFFF` without the surrogates `0xD800` to `0xDFFF`. Both reject a known failure, trap on a dynamic one and offer `try_from`. The argument of an integer conversion is a `char` context, so `u32('a')` is 97. Reject arithmetic on a `char`. Convert first, as in `char(u32(c) + 1)`.

#### 1.12 Comments and documentation

`#` starts a line comment. `#[ ... ]#` delimits a nestable block comment. `$[ ... ]$` contains non-nesting Markdown documentation for the next declaration at the same scope. The closing `]$` must start a line or follow whitespace, and must end its line. Math such as `$[0, 1]$` therefore stays inside the block. A blank line before the declaration detaches it and generates a warning, and so does the end of the file. A variant can have one too. Recognize multi-character delimiters first. Ignore comment delimiters inside strings.

#### 1.13 Destructuring

Evaluate sources before writing targets. Check arity, types, moves and destination overlap as a group. A dynamic length mismatch traps before any write. `x, y = y, x` swaps distinct values. `Point(x, y) = p` follows field declaration order. `Point(x=left, y=top) = p` selects fields by name. Drop discarded owned temporaries. A borrowed pattern cannot extract ownership.

#### 1.14 Collections

| Type | Storage and iteration |
|---|---|
| `array[T, N]`, `tuple[A, B]` | Fixed homogeneous array or heterogeneous tuple, in declaration order |
| `list[T]`, `buffer[T]` | Growable sequence or fixed-length owning allocation |
| `slice[T]` | Borrowed span with length, stride and source lifetime |
| `dict[K, V]`, `set[T]` | Insertion order. Replacement preserves position. Deletion followed by reinsertion appends. |
| `vec[T, N]`, `matrix[T, R, C]` | Fixed numerical vectors and matrices. A vector constructor concatenates scalar and vector arguments into exactly `N` elements of type `T`. |
| `tensor[T, Shape]` | Numerical array with explicit or inferred layout and placement (2.4–2.7) |

Infer empty collection types under 2.10. `[]` is a list, `{}` a dictionary and `set()` an empty set. Nonempty braces without key-value pairs form a set. For duplicate keys the last value wins. Keys require a stable equivalence relation and equal hashes for equal values.

An exclusive iterator may modify its current element. Reject structural mutation, including reallocation, while any view or iterator remains live.

#### 1.15 Indexing and slicing

An index may have any integer type. For length `n`, add `n` once to each negative explicit index. Element indices must lie in `[0, n)`. Reject invalid bounds without clipping. Use `get(values, i)` for an optional borrowed element. Index a tuple with a compile-time constant, as in `pair[0]`, because each element can have a different type.

| Slice | Start and stop |
|---|---|
| Forward exclusive | Both in `[0, n]`. Defaults are 0 and `n`. |
| Reverse exclusive | Explicit bounds name elements. Defaults are the last element and a sentinel before zero. Explicit `-1` always names the last element. |
| Inclusive | The stop is required. Both bounds must name elements. An omitted start follows the step direction. |

A full exclusive slice of an empty sequence is empty in either direction. Apply 1.7.1 after normalization. A scalar index removes one axis. A slice retains it. Omitted trailing axes span their full extent. Slices borrow by default. Changing an element through a slice needs the permission to change its source. `slice[T]` in a type only allows reads, and `slice[write T]` allows changes ([D-53](decisions/D-53.md)). Writable views require exclusive, injective addressing (3.5).

```medusa
values = [10, 20, 30, 40, 50]
last = values[-1]
view = values[1 to 4]
reverse = values[4 to+ 0 step -1]
independent = values[1 to 4].copy()
```

#### 1.16 Comprehensions

`[x ** 2 for x in 0 to 10 if x % 2 == 0]` builds a list. Braces build a set or dictionary. Parentheses form a lazy single-pass generator. Evaluate nested clauses left to right.

A comprehension is a loop ([D-44](decisions/D-44.md)). Only the first iterable always runs. The other clauses and the item run any number of times, also never, so the code behind is reachable even when an item never completes, as with `panic(...)`. Such an item gives no element type: it comes from the context or a later use, as for `[]` (2.10).

`[f(x) parallel for x in xs on gpu]` preserves logical input order. Compact filtered results stably. Resolve duplicate keys in source order. `tensor[f32, (N,)](x for x in xs)` checks count and conversion before publishing the tensor.

#### 1.17 Optional values

`T?` means `option[T]`. Each `?` adds a layer. `Some(None)` and `None` are distinct in `T??`. A context requiring `T?` accepts `None`, `Some(x)` or a `T` wrapped as `Some`. An absence check narrows a stable binding until invalidated by mutation, aliasing or a control-flow merge.

`?.` skips access on absence and flattens one optional result. `??` evaluates its fallback only on absence. `unwrap()` traps on absence. See 4.2 for propagation. A raw null pointer cannot form a safe reference.

#### 1.18 Equality and identity

`==` and `!=` return one `bool`. Floating NaNs compare unequal, including to themselves. Signed zeros compare equal. Compare records by fields, sequences by ordered elements, sets by membership, maps by key-value pairs and tensors by shape and corresponding elements. Tensor equality never broadcasts. Show required reductions and synchronization in the execution plan. `eq_elements(a, b)` returns an elementwise comparison with broadcasting.

`is` and `is not` test optional absence or handle identity. Two shared handles are identical if they refer to the same allocation. `memory.overlaps` tests physical overlap. Byte comparison requires initialized, padding-free representations. `is_close` uses explicit or documented tolerances.

#### 1.19 Overloads

Consider only the root of each specialization family (OOP.16). Filter candidates by name, arity, labels, generic bounds and legal conversions. Rank exact matches before lossless promotions. Prefer a candidate no worse on every argument and better on at least one. For identical matches prefer a concrete declaration over a generic one. Reject remaining ties. Return type and target speed never resolve source overloads.

Bind an operator to a named function of the required arity with `@operator("+")`, `@operator("<")` or `@operator("[]")` for addition, less-than or indexing respectively. At least one operand must have a nominal type local to the package. Reject duplicate overload signatures, new operators and changes to operator precedence. Comparisons return `bool`. A returned indexing view borrows its source. Assignment, short-circuiting, identity, propagation and ranges cannot be overloaded.

Target variants of one operation share a signature, access and effect contracts, and numerical policy. Resolve the overload first, the explicit specialization second (OOP.16) and the target variant last (6.1).

#### 1.20 Closures

```medusa
square = (x: f32) => x * x
doubled = map(numbers, x => x * 2)
work = move () => process(data)
fetch = async (url: str) => await http.get(url)
```

Multiline closures use anonymous `fn` bodies. An unannotated parameter takes its access from the expected callable type. Otherwise it is `copy` for a copyable type and `read` for any other, as on a `public` declaration (3.2, [D-52](decisions/D-52.md)). State it as in `(write xs: list[int]) => xs.append(1)`. Capture only referenced fields. Infer shared reads or exclusive writes. By-value captures copy copyable values. Capturing an existing noncopyable owner requires `move`. A closure that consumes a capture is single-use. Reject escapes beyond borrowed lifetimes. Apply chapters 5 and 7 to parallel and device closures.

A callable type records how it may be called. `fn(T, U) -> V` allows repeated calls through shared access. `write fn(T) -> U` allows repeated calls but needs exclusive access, because a call may change captured state. `owned fn(T) -> U` allows one call, which consumes the callable without a `move` marker. An input without an access word is copied when its type is copyable and read otherwise. Reject a closure where the expected type allows more than the closure does. Section 3.2.1 gives the lifetime and effect contracts of callable types, and 5.2 their thread safety.

#### 1.21 Declarative blocks

A call followed by an indented block builds a value. Use it as a statement, the right side of a local binding or the operand of `return`. The head is a named or qualified call with optional type arguments. Parentheses are required. Existing control headers retain their meaning. In `if ready():` the suite belongs to `if`.

`@builder` marks a component with one or more accessible `write fn add(child: T) -> unit` overloads and one accessible `owned fn finish() -> R`. A builder may instead declare `owned fn add(child: T) -> B`, where `B` is also a builder. Each child then consumes the current builder and yields the next, whose type can record the children so far. The head must return a builder by value. Ordinary calls without a block return the component unchanged. Use normal overload, access and effect checks, including for user-defined builders.

1. Evaluate the head once under 1.5. Bind its result to a fresh, inaccessible local. Enter a lexical scope.
2. For each executed bare expression of non-unit type, call `add` once with that expression. A consuming `add` replaces the current builder with its result. Evaluate unit expressions for effect. Assignments, declarations and `pass` emit no child. Select the overload statically and apply 3.2 to existing move-only arguments.
3. Branches and sequential loops emit into the nearest builder in execution order. With a consuming `add`, all branches must leave the same builder type and a loop body must preserve it. An unbound nested block emits its completed value. A bound block only stores its result. A function or closure body starts a separate context.
4. On normal completion, leave the child scope and consume the current builder with `finish` exactly once. The block has type `R`. A bare outer block must return `unit`. Bind or return other results.
5. On early exit or error propagation, skip `finish` and clean up under 3.12. Earlier effects remain observable. Reject children or outputs that outlive their sources. Parallel iterations cannot append to the same builder.

```medusa
record SumState:
    value: i64 = 0

@builder
component Total:
    state: SumState = SumState()

    public write fn add(child: i64):
        self.state.value += child

    public owned fn finish() -> i64:
        return self.state.value

fn total() -> i64:
    return Total():
        1
        for i in 2 to+ 4:
            i
```

`total()` returns 10. The block emits four integers. A child of type `str` fails at its source span because no `add` overload accepts it.

The same rules apply to `std.ml.Sequential` and `std.data.Pipeline`. Both use a consuming `add`, so their types carry the shape and dtype at each end. `Sequential[In, Out]` declares `owned fn add[L: Layer[Out]](owned layer: L) -> Sequential[In, L.Output]`. `Layer[X]` is a trait for layers that accept `X`, with an associated `Output`. An empty `Sequential()` has type `Sequential[T, T]`, and its layers determine `T`, the input type. A layer that does not accept `Out` fails at its own line. A loop may add layers that keep `Out` unchanged. A pipeline checks each stage's input against the preceding output in the same way. Emit guards for dynamic dimensions. Building a description runs neither training nor data processing.

```medusa
from std.ml import Sequential, Linear, ReLU
from std.data import Pipeline, Normalize, Split

model = Sequential():
    Linear(784, 256)
    ReLU()
    Linear(256, 10)

pipeline = Pipeline():
    Split(train=0.8, test=0.2)
    Normalize()
```

On split data, `Normalize` fits statistics on the training partition and applies them to both partitions (10.5).

#### 1.N2 Prelude

The prelude supplies built-in types, constructors, variants and the names below. Its functions have no automatic member aliases. Names that need Host services, such as `print` and `box`, are unavailable in the Core profile.

| Group | Names |
|---|---|
| Output and checks | `print`, `assert`, `debug_assert`, `panic` |
| Reductions (10.1) | `sum`, `mean`, `median`, `min`, `max`, `variance`, `std`, their fallible forms such as `try_mean`, and `StatsError` |
| Collections and text | `len`, `byte_len`, `numel`, `map`, `get`, `parse`, `chars`, `bytes_of`, `graphemes`, `linspace`, `broadcast_to` |
| Numbers | `fma`, `ceil_div`, `trunc_div`, `rem`, `is_close`, `eq_elements` |
| Ownership | `drop`, `box`, `pin`, `split_at_mut`, `try_borrow_regions`, `replace_fields`, `project` |
| Types | `typeof`, `sizeof`, `alignof`, `bitcast` |
| Traits and bounds | `Numeric`, `Ordered`, `Device`, `Send`, `Sync`, `Pure`, `Deterministic` |
| Error types | `ArithmeticError`, `BorrowError`, `ConstraintError`, `ConversionError`, `DeviceError` |
| Namespaces | `checked`, `wrapping`, `saturating` (1.2.4), `memory` (1.18) |
| Device code only (7.2–7.3) | `global_id`, `barrier`, `workgroup_array` |

#### 1.N3 Layout of `medusa fmt`

There is one layout and no setting ([D-31](../specification.md#d-31-one-layout-without-settings)). Formatting changes spaces, line breaks and a comma before a closing bracket, nothing else. Names, numbers, strings with their fields, documentation and the inner lines of a block comment stay as written. Formatting twice gives the same text. The output ends each line with LF and the file with one LF.

| Subject | Rule |
|---|---|
| Indentation | Four spaces for each block |
| Spaces | One around binary operators, `=`, `->` and `=>`, one after `,` and after `:`. None inside brackets, before a call or an index, around `.`, after a sign, or around the `=` of a named argument and of `grid=`. `shared` and `weak` have a space before a list, as in `shared [1, 2]`, and none as a type, as in `list[shared[Node]]`. Their place decides which one it is (Appendix A), not the space in the source. `f()? .g` and `f()? ?` keep their space, because they mean something else without it. |
| Empty lines | At most one in a row. None at the beginning of a file or block, at the end, or before `elif` and `else`. None before the comments in front of these two either, but one between two comments stays, and so does one between a comment or detached documentation and what follows. Exactly one before and after each declaration at the level of the file that has a block. Its documentation, its attributes and the comments that touch it stay with it. Documentation stays attached or detached as it was (1.12). |
| Contracts | Each `where` of a signature on its own line, as deep as the signature |
| Line length | 100 characters, without a comment at the end of the line. A bracket that fits on its line is joined, also when it was broken before. |
| Too long a line | Break the longest bracket outside of other brackets, in a signature its parameters. Of several equally long ones break the middle one, and of an even number the first behind the middle. In this choice brackets without content do not count, and neither does a last comma that the layout adds or removes. An added comma counts in the length of the line where it stands, also with a comment behind it. The part before a bracket that breaks is measured with this bracket. Then do the same with each new line. A line without a bracket stays long. |
| Broken bracket | Each element on its own line, one step deeper, with a comma after the last. No such comma in the target policy of `main`, in the index of a place after `on`, in `grid=(...)`, in the parameters of a callable type, in `reduce(...)`, after a parenthesized expression or after a comprehension. `(x,)` always keeps its comma. In the brackets after a name, `write(...)` with one unnamed argument keeps its comma or its lack of one, since the parentheses can hold a type (Appendix A). |
| Broken expression | An element that is still too long breaks before each operator of its weakest rank, before `if` and `else` of a choice, and before `for`, `parallel for` and `if` of a comprehension. These lines stand one step deeper when the bracket has more elements. |
| Lists of numbers | Fill their lines instead |
| `#` comment at the end of a line | Stays behind its token, at the end of the line where this token lands, two spaces after the code. In brackets it keeps them broken. Spaces and tabs at the end of a `#` comment go, also on a line of its own. |
| Comment on its own line | This holds for both kinds of comments. A comment is on its own line when no code stands on it. In brackets it keeps them broken. It stays before the same token, as deep as the next line, and before a closing bracket as deep as the elements. In a bracket it is no element, so it does not decide how deep the lines of a broken element stand. After a block, its own column decides to which block it belongs. |
| Block comment beside code | Stays between its neighbors, with one space on each side. None beside a bracket. It does not hide the start of a block, a branch or a declaration. |
| String over several lines | Never indented anew. Its first and last line count for the length. |
