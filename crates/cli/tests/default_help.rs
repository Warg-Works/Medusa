//! M26.15.1: the help for a default type works.
//! @spec FR-3, FR-4, NFR-2
mod every;
mod findings;
mod semantics;
mod support;
use every::{Cases, help, words};
use findings::report;

const SINK: &str = "fn sink(a: u8):\n    pass\n";

/// One message, whose words say nothing of a default type and propose no type.
fn no_help(cases: &mut Cases, source: &str) {
    cases.case(source, || {
        let found = report(source, 1);
        let help = help(&found[0].value);
        assert!(
            !help.iter().any(|line| line.starts_with("Write ")),
            "{help:?}"
        );
    });
}

/// A related place for the literal that has its default type, and no help that fails.
fn related_only(cases: &mut Cases, source: &str) {
    cases.case(source, || {
        let found = report(source, 1);
        let help = help(&found[0].value);
        assert!(
            !help.iter().any(|line| line.starts_with("Write ")),
            "{help:?}"
        );
        let related = found[0].value["related"].as_array().unwrap();
        assert!(
            related
                .iter()
                .any(|place| place["label"].as_str().unwrap().contains("default type")),
            "{related:?}"
        );
    });
}

#[test]
fn another_literal_that_does_not_fit_takes_the_help_away() {
    let mut cases = Cases::default();
    for source in [
        "fn f() -> u8:\n    values = [1, 300]\n    return values[0]\n",
        "fn f() -> u8:\n    values = [1, -1]\n    return values[0]\n",
        "fn f() -> u8:\n    values = [1]\n    values.append(300)\n    return values[0]\n",
    ] {
        related_only(&mut cases, source);
    }
    for (bounds, params) in [("0 to 300", ""), ("-1 to 3", ""), ("0 to -1 step -1", "")] {
        let source = format!("{SINK}fn f({params}):\n    for i in {bounds}:\n        sink(i)\n");
        related_only(&mut cases, &source);
    }
    cases.finish();
}

/// A typed item or bound of another type gives the literal beside it that type.
#[test]
fn a_typed_item_or_bound_of_another_type_gets_no_help() {
    let mut cases = Cases::default();
    for source in [
        "fn f(n: i64) -> u8:\n    values = [1, n]\n    return values[0]\n".to_owned(),
        "fn f() -> u8:\n    values = [1, i64(2)]\n    return values[0]\n".to_owned(),
        format!("{SINK}fn f(n: i64):\n    for i in 0 to n:\n        sink(i)\n"),
        format!("{SINK}fn f():\n    for i in 0 to i64(3):\n        sink(i)\n"),
    ] {
        no_help(&mut cases, &source);
    }
    cases.finish();
}

#[test]
fn a_value_from_another_assignment_gets_neither() {
    let mut cases = Cases::default();
    for body in [
        "    x = 1\n    x = i64(1000)\n    return x\n",
        "    x = 1\n    if c:\n        x = i64(1000)\n    return x\n",
        "    x = 1\n    while c:\n        x = i64(1000)\n    return x\n",
        "    x = 1\n    for i in 0 to 3:\n        x = i64(1000)\n    return x\n",
        "    x = 1\n    x = n\n    return x\n",
        "    x = 1\n    x += n\n    return x\n",
    ] {
        let source = format!("fn f(c: bool, n: i64) -> u8:\n{body}");
        cases.case(&source, || {
            let found = report(&source, 1);
            assert_eq!(found[0].code(), "M2026", "{}", words(&found[0].value));
            let help = help(&found[0].value);
            assert!(
                !help.iter().any(|line| line.starts_with("Write ")),
                "{help:?}"
            );
            let related = found[0].value["related"].to_string();
            assert!(!related.contains("default type"), "{related}");
        });
    }
    cases.finish();
}

/// Where the help is given, the program is accepted after it is applied.
#[test]
fn the_help_that_is_given_repairs_the_program() {
    let mut cases = Cases::default();
    for (source, before, after) in [
        (
            "fn f() -> u8:\n    values = [1, 2]\n    return values[0]\n",
            "values = [1, 2]",
            "values: list[u8] = [1, 2]",
        ),
        (
            "fn sink(a: u8):\n    pass\nfn f():\n    for i in 0 to 255:\n        sink(i)\n",
            "0 to 255",
            "u8(0) to 255",
        ),
        (
            "fn f() -> u8:\n    x = 255\n    return x\n",
            "x = 255",
            "x: u8 = 255",
        ),
    ] {
        cases.case(source, || {
            let found = report(source, 1);
            let help = help(&found[0].value);
            assert!(
                help.iter().any(|line| line.starts_with("Write ")),
                "{help:?}"
            );
            let repaired = source.replace(before, after);
            semantics::accepts(&repaired);
        });
    }
    no_help(
        &mut cases,
        "fn f(n: int) -> u8:\n    x = n + 1\n    return x\n",
    );
    cases.finish();
}
