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

- `check` reports grammar, name and type errors, and constructs of a
  [later release](specification/first-release.md#later-constructs). It does not
  change the source or build a program. The default dev profile and `--release`
  apply the same source checks. A file that passes can still have errors: the
  checker is incomplete, and loans and initialization are not checked.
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
| `M2011` | Combining two number types could lose precision | Convert one explicitly, such as `f64(a)` |
| `M2018` | A value cannot be indexed or iterated, or an index, range bound, or step is invalid | Check the collection type, index, bounds, or step at the marked place |
| `M2021` | The name or value is not callable | Check what the name refers to and whether the type has a constructor |
| `M2027` | `break` or `continue` has no enclosing loop in the same function or closure | Move it inside that loop body, or return from the function or closure |
| `M2030` | An assignment or initializer does not fit the destination type | Supply a value of the declared type, or explicitly convert it where allowed |
| `M2031` | Branches or loop paths leave a variable with different types | Keep one type, or use two variables |
| `M2034` | The number or shape of assignment values does not match the targets | Supply one value per target, or unpack a value of the right shape |
| `M2035` | A type or a module stands where a value is needed, as in `h = int` | Make a value, such as `R(...)`, or name a variant, such as `E.A` |
| `M2036` | A function, constant, variable, or module stands where a type is needed | Name a type |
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

### What passes without a check

Parts of the language are not checked yet, and `check` says nothing about them:

- The values given to a record: `P(x="a", z=1)` passes for a record `P` whose
  only field is `x: int`.
- Generic records and functions, so `y: str = w.n` passes for `w: W[int]`, where
  `W[T]` has the field `n: T`.
- Text methods such as `"a".upper()`, text parsing with `parse[int](...)`, and
  values such as `set()` and `cell(1)`.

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
