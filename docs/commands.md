# Commands

```text
medusa check FILE.dusa [--release] [--json]
medusa fmt [--check] FILE.dusa [--json]
medusa build --thin INDEX [--release] [--json]
medusa run --thin INDEX [--release] [--json]
medusa --version
```

## `check` and `fmt`

One file for each call, at most 16 MiB. The extension is `.dusa` in lower case.

- `check` reports grammar, name, type and [ownership](#who-owns-a-value) errors,
  and constructs of a
  [later release](specification/first-release.md#later-constructs). It does not
  change the source or build a program. The default dev profile and `--release`
  apply the same source checks. A file that passes can still have errors: the
  checker is [incomplete](#what-passes-without-a-check).
- `fmt` rewrites the file in the [standard layout](specification/syntax.md#1n3-layout-of-medusa-fmt),
  which has no settings. It does not check names or types. A file with syntax
  errors stays as it was. A symbolic link stays a link, and the file keeps its
  permissions.
- `fmt` does not rewrite a file that you may not write, also through a symbolic
  link. It reports `M8003` with exit status 2 and leaves the file as it is. Allow
  writing first, or format a copy. `check`, `fmt --check` and `fmt` on a file that
  is already in the standard layout work without write access.
- `fmt` replaces the file, so other hard links to it keep the old text.
- `fmt --check` changes nothing. It reports `M1019` when the layout differs.

| Exit status | Meaning |
|---|---|
| 0 | No errors, possibly warnings |
| 1 | Errors in the source, or `fmt --check` found another layout |
| 2 | Wrong command line, or a file that cannot be read or written |
| 3 | An internal checker fault (`M9002`), even if there are also source errors |

### Reading an error

Save this as `main.dusa` and run `medusa check main.dusa`:

```text
fn main():
    LIMIT = 10
    LIMIT = 11
```

```text
error[M2001]: Cannot reassign LIMIT
  --> main.dusa:3:5
   |
 3 |     LIMIT = 11
   |     ^^^^^
  declared  main.dusa:2:5  LIMIT = 10
  cause: LIMIT is a constant.
  help: Use a new variable for 11.
```

The first place is what failed. The lines below it name the declaration or path
that explains it. All errors of a file are reported together.

| Code | Meaning | What helps |
|---|---|---|
| `M2002` | A name that nothing declares | Correct the spelling or declare it |
| `M2007` | No use determines a missing collection item type, as with an unused empty list or a comprehension whose item never produces a value | Give the collection a type, as in `values: list[i32] = []` |
| `M2009` | A value has no member of that name, as for a misspelled method | Correct the name |
| `M2011` | Combining two number types could lose precision | Convert one explicitly, such as `f64(a)` |
| `M2018` | A value cannot be indexed or iterated, or an index, range bound, or step is invalid | Check the collection type, index, bounds, or step at the marked place |
| `M2021` | The name or value is not callable | Check what the name refers to and whether the type has a constructor |
| `M2027` | `break` or `continue` has no enclosing loop in the same function or closure | Move it inside that loop body, or return from the function or closure |
| `M2030` | An assignment or initializer does not fit the destination type | Supply a value of the declared type, or explicitly convert it where allowed |
| `M2031` | Branches or loop paths leave a variable with different types | Keep one type, or use two variables |
| `M2034` | The number or shape of assignment values does not match the targets | Supply one value per target, or unpack a value of the right shape |
| `M2035` | A type or a module stands where a value is needed, as in `h = int` | Make a value, such as `R(...)`, or name a variant, such as `E.A` |
| `M2036` | A function, constant, variable, or module stands where a type is needed | Name a type |
| `M3101` | A value is used after it was moved | Use `.copy()` where the value was moved, if both places need one |
| `M3105` | A variable is read before it has a value on every path | Give it a value in every branch, or before them |
| `M3106` | A parameter or a lent value is changed without permission | Declare the parameter `write`, `copy` or `owned` |
| `M3107` | A value that is only lent is taken, as in `first = names[0]` | Take a copy with `.copy()` |
| `M3108` | A value is handed to a function that keeps it, without `move` | Write `move` in front of the argument |
| `M3110` | A function can end while a `write` parameter has no value | Give the parameter a new value on every way out |
| `M3112` | A `copy` parameter has a type that moves | Use `read` to borrow the value or `owned` to take it over |
| `M3113` | A function used as a value takes ownership without declaring it | Declare the parameter `owned`, so calls through the value know to take ownership |
| `M8005` | A construct of a later release | The cause names the milestone |
| `M9002` | Medusa could not check a value | Report the marked line and your Medusa version |

### Numbers without a type

If the statement gives a numeric literal no type, it defaults to `int` (the
same as `i64`) for an integer or `float` for a floating-point literal. Later
statements do not change that type. After `values = [1, 2, 3]`, returning
`values[0]` from a function that returns `i32` does not fit. Give the list a
type where you create it:

```text
fn f() -> i32:
    values: list[i32] = [1, 2, 3]
    return values[0]
```

### Empty collections

A later use can determine the item type of an empty list. For example,
`x = []` followed by `x.append(1)` gives `x` the type `list[int]`. A place
with one accepted type can also determine it: `k: int = x[0]` does, but
`k: int? = x[0]` and `x[0] == 1` do not. Using a value as a list index does
not give that value a type; using it as a dictionary key can, if the
dictionary's key type is known.

A use can reach an empty list inside another value. In
`[("a", ["x"]), ("b", [])]`, the first row gives the second row's list the
type `list[str]`. The first use in evaluation order that supplies a type wins,
even if its type is found later. The type applies from the literal onward.
When a use disagrees, the diagnostic points back to what supplied the type.
See [inference](specification/types.md#210-inference) for which uses count.

### Who owns a value

Numbers and `bool` are copied. Text, lists and dictionaries are moved:
after `b = a`, the name `a` has no value until you give it a new one. Save this
as `own.dusa`:

```text
fn keep(name: str) -> str:
    return name

fn add_score(write scores: list[int]):
    scores.append(1)

fn main():
    name = "Ada"
    first = keep(move name)
    second = first.copy()
    scores = [90]
    add_score(scores)
    rows = [[1], [2]]
    for row in rows:
        row.append(0)
    print("{first} {second} {len(scores)} {len(rows)}")
```

`medusa check own.dusa` prints nothing.

- **Move.** A function that returns or stores a parameter keeps the value, and
  the call has to say `move`. Without it, `keep(name)` is `M3108`. With
  `--json`, the help of this error carries the edit that inserts the word.
  Putting a value into a list or a dictionary moves it too, without the word.
- **Copy.** `.copy()` makes an independent value, so both names stay usable.
- **Parameters.** A function may only change a parameter that says so. `write`
  changes the value of the caller, `copy` changes a local copy of a number or
  `bool`, and `owned` takes the value over. Without `write`, `add_score` is
  refused with `M3106`.
- **Function values and closures.** A named function may infer that it takes a
  parameter. To use that function as a value, declare the parameter `owned`
  explicitly (`M3113`). A closure must declare `owned` on a parameter it takes.
- **Loops.** `for row in rows` lends each row: `row.append(0)` changes `rows`,
  but `row` cannot be moved elsewhere. `for row in move rows` hands each row
  over.
- **Slices.** An inline slice such as `xs[0 to 2]` has the permissions of `xs`.
  A declared `slice[T]` only allows reads. Use `slice[write T]` to permit
  changes through the view, as long as the storage it comes from also allows
  changes.

A function with a name or type error gets no ownership messages. Correct that
error first, and more messages can appear.

### What passes without a check

Parts of the language are not checked yet, and `check` says nothing about them:

- The values given to a record: `P(x="a", z=1)` passes for a record `P` whose
  only field is `x: int`.
- Generic records and functions, so `y: str = w.n` passes for `w: W[int]`, where
  `W[T]` has the field `n: T`.
- Text parsing with `parse[int](...)`, and values such as `set()` and `cell(1)`.
- Loans: changing or moving a list inside its own `for` loop or while a slice of
  it is still used, and passing one value to two parameters of which one changes
  or keeps it.
- Ownership in a whole function, when it uses `defer`, `unsafe`, `parallel`,
  `borrow`, `self`, a generic parameter, a closure that changes or takes a
  variable from outside, or anything else that is not checked yet. The same
  holds for a function that hands a value, without `move`, to a parameter of
  such a function that has no `write`, `copy` or `owned`. `check` does not name
  the functions that it left out.
- Ownership in a function that binds an owning value in a `match` pattern,
  changes through a slice held in a local variable, or takes a value whose
  copyability is not decided yet (such as an enum or a generic record).
  Reading a value whose copyability is undecided does not by itself leave
  the function unchecked.

## `build` and `run`

These do not take source files yet. With `--thin` they compile
[one built-in program](development.md#the-built-in-program), which shows that
the path from the compiler to a running program works. They need the
[development setup](development.md): a `medusa` installed with `cargo install`
alone reports a missing part (`M6003`).

| Exit status | Meaning |
|---|---|
| 2 | Wrong command line, a missing part of the installation or a file that cannot be written |
| 3 | The compiler or linker failed |
| 128 + signal | The program that `run` started was killed |

Otherwise `run` exits with the status of the program.

## Messages

Messages go to standard error. With `--json` each one is a JSON object on its own
line, followed by a summary. See the
[format](specification/contracts.md#diagnostics) and the
[list of codes](../crates/report/codes.toml).
