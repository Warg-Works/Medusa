//! M26.4.1: a message about a default type says where it comes from (D-41).
//! @spec FR-3, FR-4, NFR-2
mod every;
mod findings;
mod semantics;
mod support;
use every::{Cases, help, words};
use findings::{at, report};
use semantics::Example;

const SINK: &str = "fn sink(a: i32):\n    pass\n";

/// One message at the «use» with a related place at the ‹literal›, which says that the
/// literal has its default type, and help to write another one.
fn default_type(cases: &mut Cases, marked: &str, code: &str, label: &str, written: &str) {
    cases.case(marked, || {
        let example = Example::new(marked);
        let literal = example.related[0].clone();
        let plain = marked.replace(['‹', '›'], "");
        let found = at(&plain, &[code]).pop().unwrap();
        let related = found.value["related"].as_array().unwrap();
        let place = related
            .iter()
            .find(|place| place["label"] == label)
            .unwrap_or_else(|| panic!("no place {label:?}: {related:?}"));
        assert_eq!(place["span"], example.span(&literal));
        let help = help(&found.value);
        assert!(help.iter().any(|line| line.contains(written)), "{help:?}");
    });
}

#[test]
fn the_literal_and_the_type_to_write_are_named() {
    let mut cases = Cases::default();
    default_type(
        &mut cases,
        "fn f() -> i32:\n    values = [‹1›, 2, 3]\n    return «values[0]»\n",
        "M2026",
        "1 has the default type int",
        "Write the type: values: list[i32] = ...",
    );
    default_type(
        &mut cases,
        "fn f() -> i32:\n    x = ‹5›\n    return «x»\n",
        "M2026",
        "5 has the default type int",
        "Write the type: x: i32 = ...",
    );
    default_type(
        &mut cases,
        "fn f() -> u8:\n    total = ‹0›\n    return «total»\n",
        "M2026",
        "0 has the default type int",
        "Write the type: total: u8 = ...",
    );
    default_type(
        &mut cases,
        &format!("{SINK}fn f():\n    for i in ‹0› to 3:\n        sink(«i»)\n"),
        "M2025",
        "0 has the default type int",
        "Write i32(0) to 3",
    );
    default_type(
        &mut cases,
        "fn f() -> f32:\n    x = ‹1.5›\n    return «x»\n",
        "M2026",
        "1.5 has the default type float",
        "Write the type: x: f32 = ...",
    );
    cases.finish();
}

#[test]
fn a_written_or_typed_value_gets_no_such_help() {
    let mut cases = Cases::default();
    for source in [
        "fn f() -> i32:\n    x: int = 5\n    return x\n",
        "fn f(a: int) -> i32:\n    values = [a, 2]\n    return values[0]\n",
        "fn f(n: int) -> i32:\n    x = n + 1\n    return x\n",
        "fn f() -> i32:\n    x = i64(5)\n    return x\n",
        "fn f() -> i32:\n    values: list[int] = [1, 2]\n    return values[0]\n",
        "fn f(a: int) -> i32:\n    x = a if a > 0 else 2\n    return x\n",
    ] {
        cases.case(source, || {
            let found = report(source, 1);
            assert_eq!(found[0].code(), "M2026");
            let said = words(&found[0].value);
            assert!(!said.contains("default type"), "{said}");
            let places = found[0].value["related"].to_string();
            assert!(!places.contains("default type"), "{places}");
            assert!(!said.contains("Write "), "{said}");
        });
    }
    let typed = format!("{SINK}fn f(n: i64):\n    for i in 0 to n:\n        sink(i)\n");
    cases.case(&typed, || {
        let found = report(&typed, 1);
        assert!(!found[0].words().contains("default type"));
    });
    cases.finish();
}
