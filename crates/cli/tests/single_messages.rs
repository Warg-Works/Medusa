//! M27.3.2: one open value has one M2007.
//! @spec FR-3, NFR-2
mod every;
mod findings;
mod semantics;
mod support;
use every::{Cases, answer};
use findings::at;

const LIST: &str = "Cannot infer the element type of this list";

fn function(lines: &str) -> String {
    format!("fn f():\n    {}\n", lines.replace('\n', "\n    "))
}

/// One M2007 at each «marked» place, and no other message.
fn reports(forms: &[&str]) {
    let mut cases = Cases::default();
    for lines in forms {
        let source = function(lines);
        cases.case(&source, || {
            let marks = source.matches('«').count();
            let found = at(&source, &vec!["M2007"; marks]);
            for one in found {
                if one.at == "[]" {
                    assert_eq!(one.value["message"], LIST);
                }
            }
        });
    }
    cases.finish();
}

#[test]
fn the_innermost_empty_list_is_reported_alone() {
    reports(&[
        "_ = [(«[]», 1)]",
        "_ = [{1: «[]»}]",
        "_ = [[(«[]», 1)]]",
        "_ = {1: [(«[]», 1)]}",
        "print([(«[]», 1)])",
    ]);
}

#[test]
fn each_empty_list_is_reported_once() {
    reports(&["_ = [(«[]», «[]»)]", "_ = [(«[]», 1), («[]», 2)]"]);
}

#[test]
fn a_named_value_is_reported_at_its_name_alone() {
    reports(&[
        "«v» = ([], 1)\n_ = [v]",
        "«v» = ([], 1)\nx = [v]",
        "«v» = []\n_ = [q for q in v]",
    ]);
}

/// The values with an empty list.
const VALUES: [&str; 6] = [
    "[]",
    "[[]]",
    "([], 1)",
    "{1: []}",
    "[([], 1)]",
    "[a for a in []]",
];

/// Types that the parser refuses.
const DAMAGED: [&str; 5] = [
    "list[int:",
    "list[]",
    "list[int int]",
    "list[1 +]",
    "shared list[int]",
];

/// The places of a type `T` that holds a value `V`.
const PLACES: [&str; 5] = [
    "fn f() -> T:\n    return V\n",
    "fn f():\n    y: T = V\n",
    "record R:\n    a: T = V\n",
    "fn f(a: T = V):\n    pass\n",
    "fn f():\n    g = fn() -> T:\n        return V\n",
];

fn program(place: &str, ty: &str, value: &str) -> String {
    place.replace('T', ty).replace('V', value)
}

/// The codes of a program whose value holds nothing open.
fn own(place: &str, ty: &str) -> Vec<(&'static str, usize)> {
    messages(&program(place, ty, "1"))
}

/// Codes and starts. A place behind the value moves with its length, so only lines count.
fn messages(source: &str) -> Vec<(&'static str, usize)> {
    let mut found: Vec<_> = answer_with_syntax(source);
    found.sort();
    found
}

/// Unlike `answer`, this accepts the messages of the parser.
fn answer_with_syntax(text: &str) -> Vec<(&'static str, usize)> {
    let source = report::Source::new("main.dusa", text);
    let parsed = syntax::parse(&source);
    let checked = check::check(&source, &parsed);
    parsed
        .diagnostics
        .iter()
        .chain(&checked.diagnostics)
        .map(|d| {
            let start = d.span.as_ref().map_or(0, |span| span.start as usize);
            (d.code, text[..start].matches('\n').count() + 1)
        })
        .collect()
}

/// A damaged type gives the messages that it gives beside a value with nothing open.
fn damaged_in(place: &str) {
    let mut cases = Cases::default();
    for ty in DAMAGED {
        let expected = own(place, ty);
        for value in VALUES {
            let source = program(place, ty, value);
            cases.case(&source, || {
                assert!(
                    !expected.is_empty() && expected.iter().all(|(code, _)| code.starts_with("M1")),
                    "{expected:?}"
                );
                assert_eq!(messages(&source), expected);
            });
        }
    }
    cases.finish();
}

#[test]
fn a_damaged_result_is_reported_alone() {
    damaged_in(PLACES[0]);
    // A missing type behind the arrow.
    let place = "fn f() -> :\n    return V\n";
    let mut cases = Cases::default();
    for value in VALUES {
        let source = program(place, "", value);
        cases.case(&source, || {
            let found = messages(&source);
            assert_eq!(found, own(place, ""));
            assert!(
                found.iter().all(|(code, _)| code.starts_with("M1")),
                "{found:?}"
            );
        });
    }
    cases.finish();
}

#[test]
fn a_damaged_local_or_field_is_reported_alone() {
    damaged_in(PLACES[1]);
    damaged_in(PLACES[2]);
}

#[test]
fn a_damaged_parameter_or_closure_is_reported_alone() {
    damaged_in(PLACES[3]);
    damaged_in(PLACES[4]);
    let place = "fn f():\n    g = fn() -> :\n        return V\n";
    let mut cases = Cases::default();
    for value in VALUES {
        let source = program(place, "", value);
        cases.case(&source, || {
            let found = messages(&source);
            assert_eq!(found, own(place, ""));
            assert!(
                found.iter().all(|(code, _)| code.starts_with("M1")),
                "{found:?}"
            );
        });
    }
    cases.finish();
}

#[test]
fn a_module_where_a_type_is_due_is_reported_alone() {
    let mut cases = Cases::default();
    for place in PLACES {
        for value in VALUES {
            let source = program(place, "list[memory]", value);
            cases.case(&source, || {
                let found = answer(&source);
                assert_eq!(found.codes(), ["M2036"], "{:?}", found.messages);
            });
        }
    }
    cases.finish();
}

#[test]
fn the_damaged_result_of_an_empty_list_has_one_message_in_both_formats() {
    let source = "fn f() -> list[«memory»]:\n    return [([], 1)]\n";
    at(source, &["M2036"]);
}
