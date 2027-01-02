//! M27.2.1: the code behind a comprehension is reachable, whatever its item does (D-44).
//! @spec FR-3, FR-4, NFR-2
mod every;
mod findings;
mod occurrences;
mod semantics;
mod support;
use every::{Cases, answer, help, within};
use findings::at;
use occurrences::types;
use semantics::accepts;

const HEAD: &str = "fn gl(a: list[int]) -> int = 0\nfn gs(a: set[int]) -> int = 0\n";

fn function(signature: &str, lines: &str) -> String {
    let mut source = format!("{HEAD}{signature}:\n");
    for line in lines.lines() {
        source.push_str(&format!("    {line}\n"));
    }
    source
}

const H: &str = "fn h(d: list[int]) -> int";
const VOID: &str = "fn f(d: list[int])";

/// Comprehensions whose code behind runs when `d` is empty, each with a type that holds it.
const TYPED: [(&str, &str); 7] = [
    ("list[int]", "[panic(\"a\") for a in d]"),
    ("list[int]", "[a for a in d if panic(\"a\")]"),
    ("list[int]", "[b for a in d for b in panic(\"a\")]"),
    ("list[tuple[int, int]]", "[(a, panic(\"a\")) for a in d]"),
    ("set[int]", "{panic(\"a\") for a in d}"),
    ("dict[int, int]", "{panic(\"a\"): 1 for a in d}"),
    ("dict[int, int]", "{1: panic(\"a\") for a in d}"),
];

/// The same without a type, and the generator, which cannot be written.
fn forms() -> Vec<String> {
    let mut forms: Vec<_> = TYPED
        .iter()
        .map(|(_, form)| format!("_ = {form}"))
        .collect();
    forms.push("_ = (panic(\"a\") for a in d)".to_owned());
    forms.extend(TYPED.iter().map(|(ty, form)| format!("z: {ty} = {form}")));
    forms
}

/// The M2026 of the `for` loop with the same body.
fn loop_answer(last: &str) -> Vec<(&'static str, String)> {
    let source = function(H, &format!("for a in d:\n    panic(\"a\")\n{last}"));
    let found = answer(&source);
    assert_eq!(found.codes(), ["M2026"], "{source}");
    found
        .messages
        .into_iter()
        .map(|(code, _, words)| (code, words))
        .collect()
}

/// `M2026` as the loop says it. An item without a type may add its M2007.
fn like_the_loop(cases: &mut Cases, last: &str) {
    let expected = loop_answer(last);
    for form in forms() {
        let source = function(H, &format!("{form}\n{last}"));
        cases.case(&source, || {
            let found = answer(&source);
            let reached: Vec<_> = found
                .messages
                .iter()
                .filter(|(code, ..)| *code != "M2007" || form.starts_with("z:"))
                .map(|(code, _, words)| (*code, words.clone()))
                .collect();
            assert_eq!(reached, expected, "{:?}", found.messages);
        });
    }
}

#[test]
fn a_missing_return_behind_it_is_reported() {
    let mut cases = Cases::default();
    like_the_loop(&mut cases, "");
    cases.finish();
}

#[test]
fn a_wrong_return_behind_it_is_reported() {
    let mut cases = Cases::default();
    like_the_loop(&mut cases, "return \"a\"");
    cases.finish();
}

#[test]
fn the_places_are_the_function_name_and_the_returned_value() {
    for (marked, code) in [
        (
            "fn «h»(d: list[int]) -> int:\n    z: list[int] = [panic(\"a\") for a in d]\n",
            "M2026",
        ),
        (
            "fn h(d: list[int]) -> int:\n    z: list[int] = [panic(\"a\") for a in d]\n    return «\"a\"»\n",
            "M2026",
        ),
    ] {
        within(marked, &[code]);
    }
}

#[test]
fn an_overflow_and_a_zero_divisor_behind_it_are_reported() {
    let mut cases = Cases::default();
    for (ty, form) in TYPED {
        for (line, code) in [("_ = u8(255) + u8(1)", "M2012"), ("_ = 1 // 0", "M2015")] {
            let source = function(VOID, &format!("z: {ty} = {form}\n{line}"));
            cases.case(&source, || {
                let found = answer(&source);
                assert_eq!(found.codes(), [code], "{:?}", found.messages);
            });
        }
    }
    cases.finish();
}

#[test]
fn a_context_gives_the_type_of_an_item_that_never_completes() {
    let mut cases = Cases::default();
    for (signature, lines) in [
        (VOID, "z: list[int] = [panic(\"a\") for a in d]"),
        (VOID, "_ = gl([panic(\"a\") for a in d])"),
        (
            "fn f(d: list[int]) -> list[int]",
            "return [panic(\"a\") for a in d]",
        ),
        (VOID, "z: set[int] = {panic(\"a\") for a in d}"),
        (VOID, "_ = gs({panic(\"a\") for a in d})"),
        (
            "fn f(d: list[int]) -> set[int]",
            "return {panic(\"a\") for a in d}",
        ),
        (VOID, "z: dict[str, int] = {panic(\"a\"): 1 for a in d}"),
        (VOID, "z: dict[int, str] = {1: panic(\"a\") for a in d}"),
        (
            "fn f(d: list[int]) -> dict[int, str]",
            "return {1: panic(\"a\") for a in d}",
        ),
    ] {
        let source = function(signature, lines);
        cases.case(&source, || {
            accepts(&source);
        });
    }
    cases.finish();
}

#[test]
fn a_later_use_gives_the_type_of_an_item_that_never_completes() {
    let mut cases = Cases::default();
    for (marked, ty) in [
        (
            "fn f(d: list[int]):\n    v = [panic(\"a\") for a in d]\n    v.append(1)\n    _ = «v»\n",
            "list[i64]",
        ),
        (
            "fn f(d: list[int]):\n    v = {panic(\"a\") for a in d}\n    z: set[int] = v\n    _ = «z»\n",
            "set[i64]",
        ),
        (
            "fn f(d: list[int]):\n    v = {1: panic(\"a\") for a in d}\n    v[2] = \"b\"\n    _ = «v»\n",
            "dict[i64, str]",
        ),
    ] {
        cases.case(marked, || types(marked, &[ty]));
    }
    cases.case("a generator that a loop reads", || {
        accepts(&function(
            VOID,
            "v = (panic(\"a\") for a in d)\nfor q in v:\n    k: int = q",
        ));
    });
    cases.finish();
}

#[test]
fn the_recorded_type_of_a_typed_comprehension_is_the_written_one() {
    let source = "fn f(d: list[int]):\n    v = [panic(\"a\") for a in d]\n    v.append(1)\n";
    accepts(source);
    let found = answer(source);
    assert!(found.messages.is_empty(), "{:?}", found.messages);
    types(
        "fn f(d: list[int]):\n    «v» = [panic(\"a\") for a in d]\n    v.append(1)\n",
        &["list[i64]"],
    );
}

const LIST_HELP: &str = "Add an element type annotation, such as list[int].";
const SET_HELP: &str = "Add an element type annotation, such as set[int].";
const GENERATOR_HELP: &str = "Replace the item expression with one that can produce a value.";
const KEY_HELP: &str = "Write the key type first, as in dict[str, int] for string keys.";
const VALUE_HELP: &str = "Write the value type second, as in dict[str, int] for integer values.";

/// Lines with one «mark», the message, the help.
const UNTYPED: [(&str, &str, &str); 14] = [
    (
        "_ = «[panic(\"a\") for a in d]»",
        "Cannot infer the element type of this list",
        LIST_HELP,
    ),
    (
        "«v» = [panic(\"a\") for a in d]",
        "Cannot infer the element type of v",
        LIST_HELP,
    ),
    (
        "_ = «{panic(\"a\") for a in d}»",
        "Cannot infer the element type of this set",
        SET_HELP,
    ),
    (
        "«v» = {panic(\"a\") for a in d}",
        "Cannot infer the element type of v",
        SET_HELP,
    ),
    (
        "_ = «(panic(\"a\") for a in d)»",
        "Cannot infer the element type of this generator",
        GENERATOR_HELP,
    ),
    (
        "«v» = (panic(\"a\") for a in d)",
        "Cannot infer the element type of v",
        GENERATOR_HELP,
    ),
    (
        "_ = «{panic(\"a\"): 1 for a in d}»",
        "Cannot infer the key type of this dictionary",
        KEY_HELP,
    ),
    (
        "«v» = {panic(\"a\"): 1 for a in d}",
        "Cannot infer the key type of v",
        KEY_HELP,
    ),
    (
        "_ = «{1: panic(\"a\") for a in d}»",
        "Cannot infer the value type of this dictionary",
        VALUE_HELP,
    ),
    (
        "«v» = {1: panic(\"a\") for a in d}",
        "Cannot infer the value type of v",
        VALUE_HELP,
    ),
    (
        "_ = «{panic(\"a\"): panic(\"b\") for a in d}»",
        "Cannot infer the key type of this dictionary",
        KEY_HELP,
    ),
    (
        "«v» = {panic(\"a\"): panic(\"b\") for a in d}",
        "Cannot infer the key type of v",
        KEY_HELP,
    ),
    (
        "_ = «[(a, panic(\"a\")) for a in d]»",
        "Cannot infer the element type of this list",
        LIST_HELP,
    ),
    (
        "«v» = [panic(\"a\") for a in d if a > 0]",
        "Cannot infer the element type of v",
        LIST_HELP,
    ),
];

#[test]
fn without_a_type_there_is_one_message() {
    let mut cases = Cases::default();
    for (lines, message, hint) in UNTYPED {
        let source = function(VOID, lines);
        cases.case(&source, || {
            let found = at(&source, &["M2007"]);
            assert_eq!(found[0].value["message"], message);
            assert_eq!(help(&found[0].value), [hint]);
        });
    }
    cases.finish();
}

#[test]
fn a_list_that_has_no_type_is_not_a_number() {
    let mut cases = Cases::default();
    let empty = function(VOID, "v = []\nk: int = v");
    let expected = answer(&empty);
    assert_eq!(expected.codes(), ["M2030"], "{empty}");
    let words: Vec<_> = expected.messages.iter().map(|m| m.2.clone()).collect();
    let list = function(VOID, "v = [panic(\"a\") for a in d]\nk: int = v");
    cases.case(&list, || {
        let found = answer(&list);
        assert_eq!(found.codes(), ["M2030"], "{:?}", found.messages);
        assert_eq!(found.messages[0].2, words[0]);
    });
    for lines in [
        "v = {panic(\"a\") for a in d}\nk: int = v",
        "v = {1: panic(\"a\") for a in d}\nk: int = v",
    ] {
        let source = function(VOID, lines);
        cases.case(&source, || {
            let found = answer(&source);
            assert_eq!(found.codes(), ["M2030"], "{:?}", found.messages);
        });
    }
    cases.finish();
}

#[test]
fn a_first_iterable_that_never_completes_stops_there() {
    let mut cases = Cases::default();
    for lines in [
        "_ = [a for a in panic(\"a\")]",
        "_ = [i for i in [panic(\"a\")]]",
        "_ = [panic(\"a\")]",
        "_ = [a for a in panic(\"a\")]\nreturn \"a\"",
        "_ = [panic(\"a\")]\n_ = u8(255) + u8(1)",
    ] {
        let source = function(H, lines);
        cases.case(&source, || {
            accepts(&source);
        });
    }
    cases.finish();
}
