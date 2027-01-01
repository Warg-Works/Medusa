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

- `check` reports grammar, name and type errors, and later-release constructs.
  It does not change the source or build a program. The default dev profile
  and `--release` apply the same source checks.
- `fmt` rewrites the file in the [standard layout](specification/syntax.md#1n3-layout-of-medusa-fmt),
  which has no settings. A file with syntax errors stays as it was. A symbolic link
  stays a link, and the file keeps its permissions.
- `fmt` replaces the file, so it also rewrites a read-only file in a folder you
  can write to, and other hard links to the file keep the old text.
- `fmt --check` changes nothing. It reports `M1019` when the layout differs.

| Exit status | Meaning |
|---|---|
| 0 | No errors, possibly warnings |
| 1 | Errors in the source, or `fmt --check` found another layout |
| 2 | Wrong command line, or a file that cannot be read or written |

### Known fault

In a call of `write` with more than one argument inside an index, `fmt` removes
a space that carries meaning: `table[write(shared [1], 0)]` becomes
`table[write(shared[1], 0)]`, and `check` accepts both.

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
