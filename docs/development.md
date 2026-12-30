# Development

Medusa is developed on Fedora 45. All commands run from the repository root.

## Setup

Either build the rootless Podman image (no `sudo` needed):

```sh
podman build --ignorefile tools/.containerignore \
  --tag localhost/medusa-dev:fedora45 --file tools/Containerfile .
```

or install the tools on the host:

```sh
sudo dnf install clang cmake compiler-rt gcc-c++ lld llvm-devel mlir-devel \
  libffi-devel libxml2-devel ninja-build python3 rustup zlib-ng-compat-devel
rustup-init -y --no-modify-path --default-toolchain none
~/.cargo/bin/rustup toolchain install --no-self-update
```

Rust is pinned in [`rust-toolchain.toml`](../rust-toolchain.toml). The native
library needs LLVM and MLIR 23.1. No NVIDIA driver is needed. When native tools
are missing on the host, `tools/dev.py` uses the local image and does not pull
one.

`tools/dev.py` puts build output outside the checkout, under
`~/.cache/medusa-build/`, in a folder for each checkout and build environment.
The container sees the checkout read-only.

## Everyday commands

```sh
python3 tools/dev.py run -- --version                # build and start medusa
python3 tools/dev.py test                            # native, Rust, ordinary-build tests and cases
python3 tools/dev.py test -- rust report unplaced    # one Rust test
python3 tools/dev.py test -- native versions         # one native test
python3 tools/dev.py test -- release                 # no planted test faults in the ordinary build
python3 tools/dev.py cases                           # the cases in cases/
python3 tools/dev.py cases -- SYN02                  # one case
python3 tools/dev.py lint                            # rustfmt and Clippy
```

`tools/dev.py run` starts `medusa` in a work folder inside the build folder, so
relative file names are looked up there.

## The built-in program

[`thin.dusa`](../crates/plan/src/thin.dusa) is compiled until Medusa can compile
source. The number after `--thin` replaces the index in `pick([7, 42, 9], 1)`.

```sh
python3 tools/dev.py run -- run --thin 1
```

| Index | Result |
|---|---|
| `1` | prints `picked`, exit status 42 |
| `-1` | prints `picked`, exit status 9 |
| `3` or `-4` | stops with a bounds trap, exit status 134 |

`build` writes `target/dev/x86_64-linux/thin` below the current folder, or
`target/release/...` with `--release`.

## Before a change goes in

`python3 tools/check.py` runs the compiler tests, the cases, startup and the
style-board accessibility test.

Also run `python3 tools/dev.py lint` and `python3 tools/dev.py audit`, which
checks the JavaScript test dependencies. The accessibility and dependency checks
need Node.js 22, npm and Google Chrome.
