# Medusa

Medusa is a statically typed systems language that is still being built. Today
`medusa` checks a `.dusa` source file for grammar, name, type and ownership
errors, and formats it. It cannot compile your programs yet.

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

Save this as `room.dusa`:

```text
fn area(width:f64,height:f64)->f64:
    return width*height

fn main():
    ROOM=area(3,4)
    ROOM=20.0
```

```sh
medusa check room.dusa   # finds the mistake
medusa fmt room.dusa     # rewrites the file in the standard layout
```

`check` answers:

```text
error[M2001]: Cannot reassign ROOM
  --> room.dusa:6:5
   |
 6 |     ROOM=20.0
   |     ^^^^
  declared  room.dusa:5:5  ROOM=area(3,4)
  cause: ROOM is a constant.
  help: Use a new variable for 20.0.
```

A name in capitals is a constant. Write `room` instead of `ROOM` in both lines
and `check` prints nothing.

The checker is incomplete: a file that passes can still have type and ownership
errors.

## More

- [Commands](docs/commands.md): options, exit statuses and limits
- [Language specification](docs/specification.md): the language and what the
  first release will contain
- [Development](docs/development.md): building and testing Medusa itself

## License

[MIT](LICENSE)
