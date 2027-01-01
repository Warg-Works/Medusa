//! Only what can be indexed or iterated allows it, with a fitting index.
//! @spec FR-3, NFR-2
mod findings;
mod occurrences;
mod semantics;
mod support;
use findings::at;
use occurrences::types;
use semantics::{accepts, rejects};

const SEQUENCES: [&str; 5] = [
    "list[int]",
    "slice[int]",
    "array[int, 4]",
    "buffer[int]",
    "bytes",
];

#[test]
fn every_integer_type_indexes_every_sequence() {
    for sequence in SEQUENCES {
        let mut source = String::from("fn f(");
        let kinds = [
            "i8", "i16", "i32", "i64", "u8", "u16", "u32", "u64", "i128", "u128",
        ];
        for kind in kinds {
            source.push_str(&format!("{kind}_: {kind}, "));
        }
        source.push_str(&format!("xs: {sequence}):\n"));
        for kind in kinds {
            source.push_str(&format!("    _ = xs[{kind}_]\n"));
        }
        source.push_str("    _ = xs[u8_ to i16_ step u8_]\n");
        accepts(&source);
    }
}

#[test]
fn another_index_type_is_reported_at_the_index() {
    for sequence in SEQUENCES {
        at(
            &format!("fn f(xs: {sequence}):\n    _ = xs[«True»]\n"),
            &["M2018"],
        );
    }
    at(
        "fn f(xs: list[int]):\n    _ = xs[«\"q\"»]\n    _ = xs[«0.5»]\n    _ = xs[0, «1»]\n    xs[«False»] = 1\n",
        &["M2018"; 4],
    );
    at(
        "fn g(n: int):\n    pass\nfn make() -> list[int] = [1]\nfn f(xs: list[int], ys: list[list[int]]):\n    _ = ys[0][«True»]\n    g(xs[«True»])\n    _ = make()[«True»]\n",
        &["M2018"; 3],
    );
    at(
        "fn f(xs: list[int]):\n    _ = xs[«True» to 2]\n    _ = xs[0 to «0.5»]\n    _ = xs[0 to 2 step «True»]\n",
        &["M2018"; 3],
    );
}

#[test]
fn a_value_that_cannot_be_indexed_is_reported_itself() {
    for kind in ["int", "f64", "bool", "str", "R", "unit", "fn(int) -> int"] {
        at(
            &format!("record R:\n    v: int\nfn f(x: {kind}):\n    _ = «x»[0]\n"),
            &["M2018"],
        );
    }
    at("fn f(x: int):\n    «x»[0] = 1\n", &["M2018"]);
}

#[test]
fn a_tuple_takes_a_known_int_and_gives_that_element() {
    types(
        "fn f(t: tuple[int, str]):\n    I = 1\n    a = t[0]\n    «b» = t[1]\n    «c» = t[I]\n    «d» = t[-1]\n",
        &["str", "str", "str"],
    );
    at("fn f(t: tuple[int, str]):\n    _ = t[«2»]\n", &["M2018"]);
    at(
        "fn f(t: tuple[int, str], i: int):\n    _ = t[«i»]\n",
        &["M2018"],
    );
}

#[test]
fn a_dictionary_takes_its_key_and_gives_its_value() {
    types("fn f(d: dict[str, u8]):\n    «v» = d[\"a\"]\n", &["u8"]);
    at("fn f(d: dict[str, int]):\n    _ = d[«1»]\n", &["M2018"]);
    at(
        "fn f(d: dict[u8, int], s: str):\n    d[«s»] = 1\n",
        &["M2018"],
    );
}

#[test]
fn a_loop_needs_something_to_iterate() {
    for kind in ["int", "f64", "bool", "R", "fn(int) -> int"] {
        let header = format!("record R:\n    v: int\nfn g(a: str):\n    pass\nfn f(x: {kind}):\n");
        // The loop variable has failed, so it gets no message of its own.
        at(
            &format!("{header}    for i in «x»:\n        g(i)\n        _ = i + 1\n"),
            &["M2018"],
        );
        at(
            &format!("{header}    _ = [g(i) for i in «x»]\n"),
            &["M2018"],
        );
    }
    at("fn f():\n    for i in «3»:\n        pass\n", &["M2018"]);
    rejects(
        "fn f():\n    for i in «True»:\n        pass\n",
        "M2018",
        &["bool"],
    );
    accepts(
        "fn f(a: list[int], b: slice[u8], c: array[int, 2], d: dict[str, int], e: set[int], g: buffer[int]):\n    for i in a:\n        pass\n    for i in b:\n        pass\n    for i in c:\n        pass\n    for i in d:\n        pass\n    for i in e:\n        pass\n    for i in g:\n        pass\n    for i in 0 to 3:\n        pass\n",
    );
}
