# Medusa

Medusa is a statically typed systems language that is still being built. Today
`medusa` checks the grammar of a `.dusa` source file and formats it. It cannot
compile your programs yet.

## What you need

- Linux
- `git`
- Rust, installed with [rustup](https://rustup.rs)
- a C linker, such as `gcc`

## Install

```sh
git clone -b dev https://github.com/Warg-Works/Medusa.git
cd Medusa
cargo install --locked --path crates/cli
```

This puts `medusa` into `~/.cargo/bin`, which rustup adds to your `PATH`.

## Example

Save this as `hello.dusa`:

```text
fn main()->i32:
    value=[1,2,3]
    return value[0]
```

```sh
medusa check hello.dusa   # prints nothing: the grammar is fine
medusa fmt hello.dusa     # rewrites the file in the standard layout
```

The file now reads:

```text
fn main() -> i32:
    value = [1, 2, 3]
    return value[0]
```

A mistake is reported with its place. Indent with spaces: a tab gives

```text
error[M1004]: A tab cannot indent a line
```

`check` does not look at names or types yet, so a misspelled name passes.

## More

- [Commands](docs/commands.md): options, exit statuses and limits
- [Language specification](docs/specification.md): the language and what the
  first release will contain
- [Development](docs/development.md): building and testing Medusa itself

## License

[MIT](LICENSE)
