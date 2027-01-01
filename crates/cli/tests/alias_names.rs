//! M26.18.2: an alias answers like the type that it names.
//! @spec FR-3, FR-54, NFR-2
mod every;
mod semantics;
mod support;
use every::{Cases, answer, at_line};
use std::collections::BTreeSet;

const HEAD: &str = "record R:
    x: int
component K:
    n: int
enum En:
    A
trait Tr:
    fn go() -> int
type Di = int
type Pos: int:
    where value > 0
record W[T]:
    v: T
";

/// Each type, and how the same program writes it where an alias stands. A function, an
/// option and a shared value cannot be written in front of a call, so the type that
/// answers like them stands for them.
const TYPES: [(&str, &str); 28] = [
    ("R", "R"),
    ("K", "K"),
    ("En", "En"),
    ("Tr", "Tr"),
    ("int", "int"),
    ("float", "float"),
    ("bool", "bool"),
    ("str", "str"),
    ("unit", "unit"),
    ("Di", "Di"),
    ("Pos", "Pos"),
    ("StatsError", "StatsError"),
    ("list[int]", "list[int]"),
    ("dict[str, int]", "dict[str, int]"),
    ("set[int]", "set[int]"),
    ("tuple[int, str]", "tuple[int, str]"),
    ("array[int, 3]", "array[int, 3]"),
    ("slice[int]", "slice[int]"),
    ("bytes", "bytes"),
    ("buffer[int]", "buffer[int]"),
    ("cell[int]", "cell[int]"),
    ("ptr[int]", "ptr[int]"),
    ("shared[int]", "cell[int]"),
    ("tensor[f32, (2,)]", "tensor[f32, (2,)]"),
    ("W[int]", "W[int]"),
    ("option[int]", "option[int]"),
    ("int?", "option[int]"),
    ("fn(int) -> int", "tuple[int]"),
];

/// Code, line and column of each message, and each module.
type Seen = (Vec<(&'static str, usize, usize)>, BTreeSet<&'static str>);

/// `@` in the form is the name of the type. A column behind the name is counted as if the
/// name were one letter long, so that both programs count alike.
fn seen(head: &str, form: &str, name: &str) -> (Seen, Vec<(&'static str, String)>) {
    let source = format!("{head}{}", form.replace('@', name));
    let found = answer(&source);
    assert!(!found.modules().contains("none"), "{:?}", found.undecided);
    let line_of_form = head.lines().count();
    let places = found
        .messages
        .iter()
        .map(|(code, range, _)| {
            let (line, mut column) = at_line(&source, range.start);
            if line > line_of_form {
                let text = form.lines().nth(line - line_of_form - 1).unwrap();
                if let Some(first) = text.find('@')
                    && column > first + 1
                {
                    column = column + 1 - name.len();
                }
            }
            (*code, line, column)
        })
        .collect();
    let words = found
        .messages
        .iter()
        .map(|(code, _, words)| (*code, words.clone()))
        .collect();
    ((places, found.modules()), words)
}

/// `name` as a word of its own.
fn names(words: &str, name: &str) -> bool {
    words
        .split(|c: char| !c.is_alphanumeric() && c != '_')
        .any(|word| word == name)
}

fn alike(form: &str) {
    let mut cases = Cases::default();
    for (ty, written) in TYPES {
        for alias in ["A", "B"] {
            let head = format!("{HEAD}alias A = {ty}\nalias B = A\n");
            cases.case(format!("{alias} = {ty}: {form}"), || {
                let (expected, direct) = seen(&head, form, written);
                let (found, through) = seen(&head, form, alias);
                assert_eq!(found, expected, "{through:?}, written {direct:?}");
                // A message about the call names what the author wrote there.
                if ty == written {
                    let head_name = written.split('[').next().unwrap();
                    for ((code, direct), (_, through)) in direct.iter().zip(&through) {
                        if matches!(*code, "M2013" | "M2021") && names(direct, head_name) {
                            assert!(names(through, alias), "{alias} is not named: {through}");
                        }
                    }
                }
            });
        }
    }
    cases.finish();
}

#[test]
fn a_call_with_one_argument() {
    alike("fn f():\n    _ = @(1)\n");
}

#[test]
fn a_call_without_an_argument() {
    alike("fn f():\n    _ = @()\n");
}

#[test]
fn a_member_that_is_unknown() {
    alike("fn f():\n    _ = @.nope\n");
}

#[test]
fn a_fallible_conversion() {
    alike("fn f():\n    _ = @.try_from(1)\n");
}

#[test]
fn a_member_with_the_name_of_the_alias() {
    alike("fn f():\n    _ = @.A\n");
}

#[test]
fn a_call_as_an_initializer() {
    alike("fn f():\n    c: R = @(1)\n");
}

#[test]
fn a_call_as_a_default() {
    alike("fn g(a: R = @(1)):\n    pass\n");
}
