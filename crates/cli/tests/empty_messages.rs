//! M26.14.4: each empty list has its own message, and only one.
//! @spec FR-3, NFR-2
mod every;
mod findings;
mod semantics;
mod support;
use every::{Cases, answer, function};
use findings::{at, report};

/// Uses of an empty list without a name that have no other way to type it.
const NAMELESS: [&str; 4] = [
    "_ = «[]»",
    "print(«[]»)",
    "if «[]» == []:\n    pass",
    "_ = {1: «[]»}",
];

/// An error of the same function that has nothing to do with the list.
const UNRELATED: [(&str, &str); 3] = [
    ("z: str = 1", "M2030"),
    ("_ = missing", "M2002"),
    ("if True:\n    return 1", "M2026"),
];

#[test]
fn an_unrelated_error_does_not_hide_the_message() {
    let mut cases = Cases::default();
    for form in NAMELESS {
        let form = form.replace(['«', '»'], "");
        let alone = function("", &form);
        cases.case(&alone, || {
            assert_eq!(answer(&alone).codes()[0], "M2007", "{alone}");
        });
        let without = answer(&alone).codes().len();
        for (line, code) in UNRELATED {
            for lines in [format!("{line}\n{form}"), format!("{form}\n{line}")] {
                let source = format!(
                    "fn f() -> str:\n{}    return \"a\"\n",
                    lines
                        .lines()
                        .map(|line| format!("    {line}\n"))
                        .collect::<String>()
                );
                let source = if code == "M2026" {
                    format!(
                        "fn f() -> str:\n{}",
                        function("", &lines).split_once('\n').unwrap().1
                    )
                } else {
                    source
                };
                cases.case(&source, || {
                    let codes = answer(&source).codes();
                    assert!(codes.contains(&code), "{codes:?}");
                    let empty = codes.iter().filter(|found| **found == "M2007").count();
                    assert_eq!(empty, without, "{codes:?}");
                });
            }
        }
        // A missing return is an error of the function, not of the list.
        let source = format!(
            "fn f() -> int:\n{}",
            function("", &form).split_once('\n').unwrap().1
        );
        cases.case(&source, || {
            let codes = answer(&source).codes();
            let empty = codes.iter().filter(|found| **found == "M2007").count();
            assert_eq!(empty, without, "{codes:?}");
            assert_eq!(codes.len(), without + 1, "{codes:?}");
        });
    }
    cases.finish();
}

#[test]
fn an_error_that_belongs_to_the_list_stands_alone() {
    let mut cases = Cases::default();
    for (lines, code) in [
        ("_ = [missing]", "M2002"),
        ("_ = [] + missing", "M2002"),
        ("_ = [[], missing]", "M2002"),
    ] {
        let source = function("", lines);
        cases.case(lines, || {
            assert_eq!(answer(&source).codes(), [code], "{source}");
        });
    }
    cases.finish();
}

/// One M2007 at each marked name, in this order.
fn named(cases: &mut Cases, marked: &str, names: &[&str]) {
    cases.case(marked, || {
        let codes = vec!["M2007"; names.len()];
        let found = at(marked, &codes);
        for (message, name) in found.iter().zip(names) {
            assert!(
                message.value["message"].as_str().unwrap().contains(name),
                "{} does not name {name}",
                message.value["message"]
            );
        }
    });
}

#[test]
fn one_value_has_one_message_at_its_name() {
    let mut cases = Cases::default();
    for value in [
        "([], [])",
        "[([], []), ([], [])]",
        "{1: [], 2: []}",
        "[[], []]",
        "([], 1, [])",
        "(([], []), [])",
    ] {
        named(&mut cases, &format!("fn f():\n    «x» = {value}\n"), &["x"]);
    }
    cases.finish();
}

#[test]
fn each_name_of_several_has_its_message() {
    let mut cases = Cases::default();
    named(
        &mut cases,
        "fn f():\n    «x», «y» = ([], [])\n",
        &["x", "y"],
    );
    named(
        &mut cases,
        "fn f():\n    («x», «y») = ([], [])\n",
        &["x", "y"],
    );
    named(&mut cases, "fn f():\n    «x», y = [], 1\n", &["x"]);
    cases.finish();
}

#[test]
fn without_a_name_each_empty_list_has_its_own_message() {
    let mut cases = Cases::default();
    for marked in [
        "_ = («[]», «[]»)",
        "print(«[]», «[]»)",
        "_ = {1: «[]», 2: «[]»}",
        "print((«[]», «[]»))",
        "if «[]» == []:\n    pass",
    ] {
        let source = function("", marked);
        cases.case(marked, || {
            let plain = source.replace(['«', '»'], "");
            let codes = answer(&plain).codes();
            let count = source.matches('«').count();
            if marked.starts_with("if ") {
                // `[] == []` is one comparison of two open lists.
                assert!(codes.iter().all(|code| *code == "M2007"), "{codes:?}");
                assert!(!codes.is_empty());
                return;
            }
            let found = report(&source, count);
            let places: Vec<_> = found
                .iter()
                .map(|message| {
                    assert_eq!(message.code(), "M2007");
                    message.value["span"]["start"]["offset"].as_u64().unwrap()
                })
                .collect();
            let mut different = places.clone();
            different.dedup();
            assert_eq!(different, places, "two messages at one place");
        });
    }
    cases.finish();
}
