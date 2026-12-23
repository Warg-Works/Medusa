# Medusa

Medusa is a statically typed systems language in development. On x86-64 Linux it
checks the grammar of a `.dusa` file and formats it. It does not compile your files
yet; it can build and run one built-in program.
See the [specification](docs/specification.md) for the language and release scope.

## Check and format a file

After the [setup](#develop-on-fedora-45), from the repository root, build
`medusa` and name it:

```sh
python3 tools/dev.py run -- --version
cache=$(python3 -B -c 'import sys; sys.path.insert(0, "tools"); import dev; print(dev.CACHE)')
medusa=$cache/container/cargo-target/debug/medusa   # host/ instead of container/ for a host build
```

`tools/dev.py run` starts `medusa` in its own work folder, so call the program
directly for your files:

```sh
printf 'fn main()->i32:\n    value=[1,2,3]\n    return value[0]\n' > hello.dusa
$medusa check hello.dusa         # no output: no grammar mistakes
$medusa fmt --check hello.dusa   # error[M1019], exit status 1
$medusa fmt hello.dusa           # rewrites the file
cat hello.dusa
```

```text
fn main() -> i32:
    value = [1, 2, 3]
    return value[0]
```

```text
medusa check FILE.dusa [--json]
medusa fmt [--check] FILE.dusa [--json]
```

- `check` reports every grammar mistake with its line and column. It does not
  check names or types yet, so an unknown name passes.
- `fmt` rewrites the file in place. A file with errors stays as it was. `fmt
  --check` changes nothing. There are no layout settings.
- Indent with four spaces. A tab gives `error[M1004]`.
- One file per call, 16 MiB at most. Exit status 0 without errors (also with
  warnings), 1 for errors in the source or a file that is not formatted, 2 for a
  wrong command line or a file that cannot be read or written.
- **Known fault:** `fmt` removes a needed space in a call of `write` with more
  than one argument inside an index: `table[write(shared [1], 0)]` becomes
  `table[write(shared[1], 0)]`, which means something else, and `check` accepts
  it.

## Try the built-in program

After the [setup](#develop-on-fedora-45), from the repository root:

```sh
python3 tools/dev.py run -- run --thin 1
```

It prints `picked` and exits with status 42. The program is
[`thin.dusa`](crates/plan/src/thin.dusa); the number after `--thin` replaces the
index in `pick([7, 42, 9], 1)`.

| Index | Result |
|---|---|
| `1` | prints `picked`, exit status 42 |
| `-1` | prints `picked`, exit status 9 |
| `3` or `-4` | stops with a bounds trap, exit status 134 |

```text
trap: index 3 is out of range for length 3, in values[index]
  --> thin.dusa:2:12
error[M8001]: Program ended with signal: 6 (SIGABRT) (core dumped)
```

`tools/dev.py` also prints its build steps.

```text
medusa build --thin INDEX [--release] [--json]
medusa run --thin INDEX [--release] [--json]
medusa --version
```

- `build` writes `target/dev/x86_64-linux/thin`, or `target/release/...` with
  `--release`, below the current folder. It prints nothing when it succeeds. A
  failed build leaves an earlier program as it was. Through `tools/dev.py`, the
  current folder is `work` inside the build directory under `~/.cache/medusa-build/`.
- `run` builds, then runs what it built, and exits with the program's status.
- `--json` writes messages and a closing summary to standard error, one JSON
  object on each line. The program's own output stays on standard output.
- `build` and `run` exit with 2 for a wrong command line, a missing part of the
  installation or a file they cannot write, with 3 when the compiler or linker
  fails, and with 128 plus the signal number when the program is killed.
- [`codes.toml`](crates/report/codes.toml) lists the message codes. The JSON form
  is described under [diagnostics](docs/specification/contracts.md#diagnostics).

## Develop on Fedora 45

From the repository root, either build the rootless Podman image (no `sudo`
needed):

```sh
podman build --ignorefile tools/.containerignore \
  --tag localhost/medusa-dev:fedora45 --file tools/Containerfile .
```

Or install the same tools directly on the host:

```sh
sudo dnf install clang cmake compiler-rt gcc-c++ lld llvm-devel mlir-devel \
  libffi-devel libxml2-devel ninja-build python3 rustup zlib-ng-compat-devel
rustup-init -y --no-modify-path --default-toolchain none
~/.cargo/bin/rustup toolchain install --no-self-update
```

Rust is pinned in [`rust-toolchain.toml`](rust-toolchain.toml). The native build
requires LLVM and MLIR 23.1. No NVIDIA driver is required for setup. If the
native executables are missing on the host, `tools/dev.py` uses the local image
without pulling it. The container sees the checkout read-only and writes to the
Linux cache. The checkout stays on the Windows-formatted drive; artifacts go to
`~/.cache/medusa-build/` in a directory for each checkout and build environment.

```sh
python3 tools/dev.py run -- --version   # prints medusa 0.0.0
python3 tools/dev.py test              # native, Rust, ordinary-build tests and cases
python3 tools/dev.py cases             # the cases in cases/
python3 tools/dev.py cases -- SYN02    # one case
python3 tools/dev.py test -- rust report unplaced   # one Rust test
python3 tools/dev.py test -- native versions        # one native test
python3 tools/dev.py test -- release   # no planted test faults in the ordinary build
python3 tools/dev.py lint              # rustfmt and Clippy
```

On the Fedora 45 workstation, the first startup from an empty build directory
took 3.35 s in rootless Podman with Rust 1.100.0 and LLVM/MLIR 23.1.8 (not
including image setup).

`python3 tools/check.py` runs the compiler tests, the cases, startup and the
style-board accessibility test in one command.

Run the full local pipeline on a clean checkout with
`python3 overlord/tooling/pipeline.py --ci`. The accessibility and dependency
checks also need Node.js 22, npm, and installed Google Chrome. The browser test
audits the style-guide board in both themes at 1280 and 320 pixels. It is not
evidence for the future Astro site or editor flows.
