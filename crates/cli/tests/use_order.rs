//! M27.5.2: every use waits its turn, also when its type is found later (D-45, D-47).
//! @spec FR-3, NFR-2
mod every;
mod semantics;
mod support;
mod written;
use every::{Cases, answer, at_line};
use written::{codes, function, said, same, written};

/// Uses of `x = []` that wait for the type of `z`.
const WAITING: [&str; 7] = [
    "x.append(z[0])",
    "x[0] = z[0]",
    "y = x.copy()\ny.append(z[0])",
    "x = [q for q in z if c]",
    "_ = [x, [z[0]]]",
    "_ = x == [z[0]]",
    "_ = x if c else [z[0]]",
];

/// Uses of `x = []` that have the type `int`.
const TYPED: [&str; 9] = [
    "x.append(1)",
    "x[0] = 1",
    "k: int = x[0]",
    "_ = gl(x)",
    "x = d",
    "_ = x == d",
    "k: slice[int] = x[0 to 1]",
    "for a in x:\n    k: int = a",
    "d.append(x[0])",
];

/// The same two kinds for `x = [[]]`.
const WAITING_DEEP: [&str; 1] = ["x.append([z[0]])"];

const TYPED_DEEP: [&str; 9] = [
    "x.append([1])",
    "x[0] = [1]",
    "k: int = x[0][0]",
    "_ = gl(x[0])",
    "x = [d]",
    "_ = x == [d]",
    "k: slice[int] = x[0][0 to 1]",
    "for a in x:\n    k: int = a[0]",
    "d.append(x[0][0])",
];

/// An empty list, the uses that wait, the typed uses, and its type with `§` as the item.
type Table = (
    &'static str,
    &'static [&'static str],
    &'static [&'static str],
    &'static str,
);

const TABLES: [Table; 2] = [
    ("[]", &WAITING, &TYPED, "list[§]"),
    ("[[]]", &WAITING_DEEP, &TYPED_DEEP, "list[list[§]]"),
];

/// With the item type of `x` written, `z` takes its type as the language says. That form
/// has one message, on one of the given lines of the body if any are given, and the open
/// program answers as it does.
fn refused(cases: &mut Cases, body: &str, on: Option<(usize, usize)>, ty: &str) {
    cases.case(body.replace('\n', "; "), || {
        let full = function(&written(body, &[("x", ty)]));
        let told = said(&full);
        assert_eq!(told.len(), 1, "the written form: {told:?}\n{full}");
        if let Some((line, lines)) = on {
            // The head of the program has three lines.
            let at = told[0].1 - 3;
            assert!(
                (line..line + lines).contains(&at),
                "the written form refuses line {at}, not {line}:\n{full}"
            );
        }
        same(&function(body), &full);
    });
}

#[test]
fn a_typed_use_behind_a_waiting_one_is_refused() {
    let mut cases = Cases::default();
    for (list, waiting, typed, ty) in TABLES {
        let ty = ty.replace('§', "str");
        for first in waiting {
            for second in typed {
                let body = format!("x = {list}\nz = []\n{first}\n{second}\nz.append(\"s\")");
                let line = 3 + first.lines().count();
                refused(&mut cases, &body, Some((line, second.lines().count())), &ty);
            }
        }
    }
    cases.finish();
}

#[test]
fn a_typed_use_in_front_decides() {
    let mut cases = Cases::default();
    for (list, waiting, typed, ty) in TABLES {
        let ty = ty.replace('§', "int");
        for first in typed {
            for second in waiting {
                let body = format!("x = {list}\nz = []\n{first}\n{second}\nz.append(\"s\")");
                refused(&mut cases, &body, None, &ty);
            }
        }
    }
    cases.finish();
}

/// `z` never gets a type of its own, so the typed use is the first one with a type.
#[test]
fn the_next_use_decides_when_the_first_has_no_type() {
    let mut cases = Cases::default();
    for first in &WAITING[..3] {
        for second in TYPED {
            let body = format!("x = []\nz = []\n{first}\n{second}");
            cases.case(body.replace('\n', "; "), || {
                let full = function(&written(&body, &[("x", "list[int]")]));
                assert_eq!(codes(&said(&full)), [""; 0], "the written form:\n{full}");
                same(&function(&body), &full);
            });
        }
    }
    cases.finish();
}

#[test]
fn a_key_that_waits_is_the_first_use_of_its_dictionary() {
    let body = "v = {panic(\"p\"): 1 for i in d}\nz = []\nv[z[0]] = 1\nv[1] = 1\nz.append(\"s\")";
    let full = function(&written(
        body,
        &[("v", "dict[str, int]"), ("z", "list[str]")],
    ));
    assert_eq!(codes(&said(&full)), ["M2018"], "the written form:\n{full}");
    let open = function(body);
    same(&open, &full);
    let found = answer(&open);
    let place = found.messages[0].1.start;
    let (line, column) = at_line(&open, place);
    assert_eq!(open.lines().nth(line - 1), Some("    v[1] = 1"), "{open}");
    assert_eq!(column, 7, "not at the key:\n{open}");
}
