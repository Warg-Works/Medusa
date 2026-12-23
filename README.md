# Medusa

Medusa is a statically typed systems language in development. This checkout can
build and report the toolchain version. It does not compile `.med` programs yet.
See the [specification](docs/specification.md) for the language and release scope.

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
python3 tools/dev.py test              # native SDK and Rust tests
python3 tools/dev.py test -- rust report unplaced   # one test
python3 tools/dev.py lint              # rustfmt and Clippy
```

On the Fedora 45 workstation, the first startup from an empty build directory
took 3.35 s in rootless Podman with Rust 1.100.0 and LLVM/MLIR 23.1.8 (not
including image setup).

Run the full local pipeline on a clean checkout with
`python3 overlord/tooling/pipeline.py --ci`. The accessibility and dependency
checks also need Node.js 22, npm, and installed Google Chrome. The browser test
audits the style-guide board in both themes at 1280 and 320 pixels. It is not
evidence for the future Astro site or editor flows.
