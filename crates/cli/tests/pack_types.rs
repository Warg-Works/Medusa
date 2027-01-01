//! M26.17.2: a type with a pack is a type, and so is every other type that the grammar has.
//! @spec FR-3, NFR-2
mod every;
mod semantics;
mod support;
use every::{Answer, Cases, answer, left_to};
use semantics::Example;

const HEAD: &str = "record R:
    x: int
enum E:
    A
trait Tr:
    fn go() -> int
trait U:
    fn use_it() -> int
record W[T]:
    v: T
type D = int
type P: int:
    where value > 0
component C:
    n: int
record O:
    record I:
        x: int
";

/// A form with a pack: its type and the generic list that declares the pack.
const PACKS: [(&str, &str); 12] = [
    ("tuple[*Ts]", "[*Ts]"),
    ("tuple[int, *int]", ""),
    ("fn(*Ts) -> unit", "[*Ts]"),
    ("fn(*int) -> int", ""),
    ("fn() -> tuple[*int]", ""),
    ("tensor[f32, *S]", "[*S]"),
    // The same forms inside other types.
    ("list[tuple[*Ts]]", "[*Ts]"),
    ("tuple[*Ts]?", "[*Ts]"),
    ("tuple[*int] | str", ""),
    ("dict[str, tuple[*int]]", ""),
    ("(fn(*int) -> int)?", ""),
    ("fn(int, *int) -> tuple[*int]", ""),
];

/// A type that a value of `ty` can never be: `str` is a member of the union that ends in it.
fn no_member(ty: &str) -> &'static str {
    if ty.ends_with("| str") { "bool" } else { "str" }
}

/// `int` and `i64` are one type, and a message may print either.
fn plain(text: &str) -> String {
    text.replace("i64", "int").replace("f64", "float")
}

/// One message with this code at the «mark», which names the type as it is written.
fn refused(marked: &str, code: &str, names: &[&str]) {
    let example = Example::new(marked);
    let found = answer(&example.source);
    assert_eq!(found.codes(), [code], "{:?}", found.messages);
    let (_, place, message) = &found.messages[0];
    let mark = &example.primary[0];
    assert!(
        mark.start <= place.start && place.end <= mark.end,
        "the place {:?} is outside of the mark",
        &example.source[place.clone()]
    );
    assert!(
        names.iter().any(|name| plain(message).contains(name)),
        "{names:?} is not named: {message}"
    );
}

fn checked(source: &str) -> Answer {
    let found = answer(source);
    assert!(!found.modules().contains("none"), "{:?}", found.undecided);
    found
}

/// No message. A later module may be named.
fn passes(source: &str) {
    let found = checked(source);
    assert!(found.messages.is_empty(), "{:?}", found.messages);
}

/// A message or a module that looks at it later, never silence.
fn answered(source: &str) {
    let found = checked(source);
    assert!(
        !found.messages.is_empty() || !found.undecided.is_empty(),
        "no message and no module"
    );
}

#[test]
fn a_parameter_and_a_local_with_a_pack() {
    let mut cases = Cases::default();
    for (ty, generics) in PACKS {
        let other = no_member(ty);
        let right = format!("fn f{generics}(a: {ty}):\n    b: {ty} = a\n    _ = b\n");
        cases.case(&right, || passes(&right));
        for wrong in [
            format!("fn f{generics}(a: {ty}):\n    «c»: {other} = a\n"),
            format!("fn f{generics}(a: {ty}):\n    x: {ty} = a\n    «c»: {other} = x\n"),
        ] {
            cases.case(&wrong, || refused(&wrong, "M2030", &[ty]));
        }
    }
    // A member of a union into its own union is looked at when the union is narrowed.
    let member = "fn f(a: tuple[*int] | str):\n    c: str = a\n";
    cases.case(member, || left_to(member, "M6"));
    cases.finish();
}

#[test]
fn a_result_with_a_pack() {
    let mut cases = Cases::default();
    for (ty, generics) in PACKS {
        let right = format!("fn f{generics}(a: {ty}) -> {ty}:\n    return a\n");
        cases.case(&right, || passes(&right));
        let wrong = format!("fn f{generics}() -> {ty}:\n    return «True»\n");
        cases.case(&wrong, || refused(&wrong, "M2026", &[ty]));
        // A call of a generic function is left to a later module.
        if generics.is_empty() {
            let source = format!("fn r() -> {ty}:\n    return panic(\"x\")\n");
            let right = format!("{source}fn f():\n    b: {ty} = r()\n    _ = b\n");
            cases.case(&right, || passes(&right));
            let wrong = format!("{source}fn f():\n    «c»: {} = r()\n", no_member(ty));
            cases.case(&wrong, || refused(&wrong, "M2030", &[ty]));
        }
    }
    cases.finish();
}

#[test]
fn a_field_with_a_pack() {
    let mut cases = Cases::default();
    for (ty, generics) in PACKS {
        let record = format!("record B{generics}:\n    v: {ty}\n");
        cases.case(&record, || passes(&record));
        if generics.is_empty() {
            let right = format!("{record}fn f(b: B):\n    y: {ty} = b.v\n    _ = y\n");
            cases.case(&right, || passes(&right));
            let wrong = format!("{record}fn f(b: B):\n    «c»: {} = b.v\n", no_member(ty));
            cases.case(&wrong, || refused(&wrong, "M2030", &[ty]));
        } else {
            // A part of a generic record is left to a later module.
            let right = format!("{record}fn f{generics}(b: B{generics}):\n    _ = b\n");
            cases.case(&right, || passes(&right));
            let wrong = format!("{record}fn f(b: B[int]):\n    c: str = b.v\n");
            cases.case(&wrong, || answered(&wrong));
        }
    }
    cases.finish();
}

#[test]
fn the_right_side_of_an_alias_with_a_pack() {
    let mut cases = Cases::default();
    for (ty, generics) in PACKS {
        if generics.is_empty() {
            let alias = format!("alias A = {ty}\n");
            let right = format!("{alias}fn f(a: A, z: {ty}):\n    b: A = z\n    y: {ty} = a\n");
            cases.case(&right, || passes(&right));
            let wrong = format!("{alias}fn f(a: A):\n    «c»: {} = a\n", no_member(ty));
            let name = "assign A ";
            cases.case(&wrong, || refused(&wrong, "M2030", &[ty, name]));
        } else {
            // A generic alias is left to a later module.
            let alias = format!("alias A{generics} = {ty}\n");
            let right = format!("{alias}fn f(a: A[int]):\n    b: A[int] = a\n    _ = b\n");
            cases.case(&right, || passes(&right));
            let wrong = format!("{alias}fn f(a: A[int]):\n    c: str = a\n");
            cases.case(&wrong, || answered(&wrong));
        }
    }
    cases.finish();
}

#[test]
fn a_variadic_parameter_of_a_pack() {
    let mut cases = Cases::default();
    let head = "fn f[*Ts](*args: *Ts):\n";
    let right = format!("{head}    _ = args\n");
    cases.case(&right, || passes(&right));
    let wrong = format!("{head}    «c»: str = args\n");
    cases.case(&wrong, || refused(&wrong, "M2030", &["*Ts"]));
    let local = format!("{head}    x = args\n    «c»: str = x\n");
    cases.case(&local, || refused(&local, "M2030", &["*Ts"]));
    for use_of in ["_ = args[0]", "return args"] {
        let source = format!("fn f[*Ts](*args: *Ts) -> str:\n    {use_of}\n    return \"\"\n");
        cases.case(&source, || answered(&source));
    }
    cases.finish();
}

#[test]
fn a_part_a_return_and_a_call_of_a_pack_type_have_an_answer() {
    let mut cases = Cases::default();
    for (ty, generics) in PACKS {
        let source = format!("fn f{generics}(a: {ty}) -> str:\n    return a\n");
        cases.case(&source, || answered(&source));
    }
    for (ty, generics) in [
        ("tuple[*Ts]", "[*Ts]"),
        ("tuple[int, *int]", ""),
        ("tensor[f32, *S]", "[*S]"),
    ] {
        let source = format!("fn f{generics}(a: {ty}):\n    c: str = a[0]\n");
        cases.case(&source, || answered(&source));
    }
    for (ty, generics) in [("fn(*Ts) -> unit", "[*Ts]"), ("fn(*int) -> int", "")] {
        let source = format!("fn f{generics}(h: {ty}):\n    c: str = h(True)\n");
        cases.case(&source, || answered(&source));
    }
    cases.finish();
}

/// Each kind of type of the grammar: names, paths, type arguments of every form, shapes,
/// parentheses, options, unions, bounds and function types.
const KINDS: [&str; 52] = [
    "int",
    "float",
    "bool",
    "char",
    "unit",
    "str",
    "R",
    "E",
    "D",
    "P",
    "C",
    "O.I",
    "StatsError",
    "ArithmeticError",
    "dyn Tr",
    "dyn Tr + U",
    "(fn() -> int) + U",
    "list[int]",
    "dict[str, int]",
    "set[int]",
    "tuple[int, str]",
    "array[int, 3]",
    "slice[int]",
    "slice[write int]",
    "buffer[int]",
    "option[int]",
    "result[int, str]",
    "ptr[int]",
    "shared[int]",
    "weak[int]",
    "cell[int]",
    "atomic[int]",
    "mutex[int]",
    "rwlock[int]",
    "vec[f32, 4]",
    "matrix[f32, 2, 2]",
    "tensor[f32, (2,)]",
    "tensor[f32, (?, n: 3)]",
    "W[int]",
    "W[T=int]",
    "W[write int]",
    "(int)",
    "(int)?",
    "int?",
    "int??",
    "int | str",
    "fn() -> unit",
    "(fn() -> int)?",
    "read fn(write int, copy str) -> unit",
    "owned fn() -> int",
    "fn(fn(int) -> str) -> int?",
    "array[int, 2]?",
];

#[test]
fn every_kind_of_type_has_an_answer_in_each_place() {
    let mut cases = Cases::default();
    for ty in KINDS {
        let other = if ty == "bool" { "str" } else { "bool" };
        let head = format!("{HEAD}record B:\n    v: {ty}\nalias A = {ty}\n");
        let head = format!("{head}fn r() -> {ty}:\n    return panic(\"x\")\n");
        let program = |lines: &str| format!("{head}fn f(a: {ty}, b: B, z: A):\n{lines}");
        // The parameter, the result, the local, the field and the alias.
        for value in ["a", "r()", "x", "b.v", "z"] {
            let first = if value == "x" {
                format!("    x: {ty} = a\n")
            } else {
                String::new()
            };
            let right = program(&format!("{first}    y: {ty} = {value}\n    _ = y\n"));
            cases.case(format!("{ty}: {value} as itself"), || passes(&right));
            let wrong = program(&format!("{first}    c: {other} = {value}\n"));
            cases.case(format!("{ty}: {value} as {other}"), || answered(&wrong));
        }
    }
    cases.finish();
}

#[test]
fn a_type_that_the_table_cannot_build_keeps_its_cause() {
    let mut cases = Cases::default();
    for ty in [
        "tuple[Missing, *int]",
        "fn(*int) -> Missing",
        "fn(*Missing) -> unit",
        "tuple[*Missing]",
        "list[tuple[*Missing]]",
    ] {
        for source in [
            format!("fn f(a: {ty}):\n    c: str = a\n"),
            format!("record B:\n    v: {ty}\nfn f(b: B):\n    c: str = b.v\n"),
            format!("alias A = {ty}\nfn f(a: A):\n    c: str = a\n"),
        ] {
            cases.case(&source, || {
                let found = checked(&source);
                assert_eq!(found.codes(), ["M2002"], "{:?}", found.messages);
            });
        }
    }
    cases.finish();
}
