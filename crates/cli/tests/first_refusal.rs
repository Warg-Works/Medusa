//! M4.12.2: the first step that refuses gives the message. From the changed or taken place
//! to its owner: a copied loop element, a key, a set element, a view that only reads, or the
//! parameter. Each help is followed.
//! @spec FR-11, FR-12, NFR-2
mod every;
mod ownership;
mod semantics;
mod support;

use every::Cases;
use ownership::{help, marked, passes, report, says, span};
use serde_json::Value;

const DECLARED: &str = "record V:
    x: float
record Q:
    p: V
record N:
    n: str
    rows: list[list[str]]
component C:
    name: str = \"a\"
    fn drop():
        pass
fn bump(write x: float):
    x += 1.0
fn head(xs: slice[list[int]]) -> slice[list[int]]:
    return head(xs)
fn load() -> list[list[str]]:
    return load()
fn items() -> list[N]:
    return items()
";

fn program(params: &str, lines: &str) -> String {
    let mut source = format!("{DECLARED}fn f({params}):\n");
    for line in lines.lines() {
        source.push_str(&format!("    {line}\n"));
    }
    source
}

fn labels(value: &Value) -> Vec<&str> {
    value["related"]
        .as_array()
        .unwrap()
        .iter()
        .map(|place| place["label"].as_str().unwrap())
        .collect()
}

/// One message of this code at the «marked» place, the same in text and JSON, without edits.
fn one(params: &str, lines: &str, code: &str) -> Value {
    let marked = marked(&program(params, lines));
    let (plain, mut values) = report(&marked.source, 1);
    let value = values.pop().unwrap();
    assert_eq!(value["code"], code, "{plain}\nin\n{}", marked.source);
    assert_eq!(
        span(&value["span"]),
        marked.primary[0],
        "{plain}\nin\n{}",
        marked.source
    );
    for help in value["help"].as_array().unwrap() {
        assert_eq!(help["edits"], serde_json::json!([]), "{plain}");
    }
    value
}

#[test]
fn a_copied_element_comes_before_the_parameter() {
    let mut cases = Cases::default();
    for (params, setup) in [
        ("points: list[V]", ""),
        ("read points: list[V]", ""),
        ("write points: list[V]", ""),
        ("owned points: list[V]", ""),
        ("", "points = [V(1.0)]\n"),
    ] {
        for (change, place) in [("bump(«p.x»)", "p.x"), ("«p.x» = 0.0", "p.x")] {
            cases.case(format!("{params} {setup}{change}"), || {
                let lines = format!("{setup}for p in points:\n    {change}");
                let value = one(params, &lines, "M3106");
                assert_eq!(
                    value["message"],
                    format!("Cannot change {place} on a copy of a loop element"),
                    "{value}"
                );
                assert!(labels(&value).contains(&"copied here"), "{value}");
                let helps = help(&value);
                if params.starts_with("points") || params.starts_with("read") {
                    // The list cannot be changed either: its parameter first, and nothing
                    // about an index yet.
                    let first = if params.starts_with("read") {
                        "Replace read points with write points"
                    } else {
                        "Use write points"
                    };
                    assert!(helps[0].starts_with(first), "{helps:?}");
                    assert!(
                        helps.iter().all(|line| !line.contains("points[")),
                        "{helps:?}"
                    );
                } else {
                    assert!(
                        helps.iter().any(|line| line.contains("points[i].x")),
                        "{helps:?}"
                    );
                }
            });
        }
    }
    cases.case("followed to the end", || {
        passes(&program(
            "write points: list[V]",
            "for i in 0 to len(points):\n    bump(points[i].x)\n    points[i].x = 0.0",
        ));
    });
    for params in ["qs: list[Q]", "write qs: list[Q]"] {
        cases.case(params, || {
            let value = one(params, "for q in qs:\n    «q.p.x» = 1.0", "M3106");
            assert_eq!(
                value["message"],
                "Cannot change q.p.x on a copy of a loop element"
            );
        });
    }
    cases.finish();
}

#[test]
fn a_view_that_only_reads_comes_before_what_lies_behind_it() {
    let mut cases = Cases::default();
    const STORE: &str = "Store the changed value in a new local variable.";
    for (params, setup) in [
        ("ss: list[slice[int]]", ""),
        ("write ss: list[slice[int]]", ""),
        ("a: slice[int]", "ss = [a]\n"),
    ] {
        cases.case(format!("{params} {setup}"), || {
            let lines = format!("{setup}for s in ss:\n    «s[0]» = 1");
            let value = one(params, &lines, "M3106");
            says(
                &value,
                "Cannot change s[0] through a view that only reads",
                "The type slice[int] only allows reads.",
                &[STORE],
            );
        });
    }
    cases.case("a result", || {
        let value = one("xs: slice[list[int]]", "«head(xs)[0]».append(1)", "M3106");
        says(
            &value,
            "Cannot change head(xs)[0] through a view that only reads",
            "The type slice[list[int]] only allows reads.",
            &[STORE],
        );
    });
    for word in ["", "read ", "write ", "owned ", "copy "] {
        cases.case(format!("{word}s: slice[int]"), || {
            let value = one(&format!("{word}s: slice[int]"), "«s[0]» = 1", "M3106");
            says(
                &value,
                "Cannot change parameter s",
                "The type slice[int] of s only allows reads.",
                &["Use s: slice[write int] to change the caller's values."],
            );
            assert_eq!(labels(&value), ["parameter"]);
        });
    }
    cases.case("through the loop variable", || {
        let value = one(
            "s: slice[list[int]]",
            "for r in s:\n    «r».append(1)",
            "M3106",
        );
        says(
            &value,
            "Cannot change s through r",
            "The type slice[list[int]] of s only allows reads.",
            &["Use s: slice[write list[int]] to change the caller's values."],
        );
        assert_eq!(labels(&value), ["parameter", "loop variable"]);
    });
    cases.case("the helps, followed", || {
        passes(&program("s: slice[write int]", "s[0] = 1"));
        passes(&program(
            "s: slice[write list[int]]",
            "for r in s:\n    r.append(1)",
        ));
        passes(&program(
            "xs: slice[list[int]]",
            "v = head(xs)[0].copy()\nv.append(1)",
        ));
    });
    cases.finish();
}

#[test]
fn a_change_through_a_slice_of_a_parameter_says_what_it_says_without_the_slice() {
    let mut cases = Cases::default();
    for params in ["xs: list[int]", "read xs: list[int]"] {
        cases.case(params, || {
            let direct = one(params, "«xs[0]» = 5", "M3106");
            let sliced = one(params, "«xs[0 to 2][0]» = 5", "M3106");
            assert_eq!(sliced["message"], "Cannot change parameter xs");
            for part in ["message", "cause", "help"] {
                assert_eq!(sliced[part], direct[part]);
            }
            assert_eq!(labels(&sliced), ["parameter"]);
        });
    }
    cases.finish();
}

#[test]
fn a_key_and_a_set_element_come_before_the_parameter() {
    let mut cases = Cases::default();
    for (params, lines, message, cause) in [
        (
            "d: dict[str, int]",
            "for k in d:\n    «k» = \"x\"",
            "Cannot change k",
            "Dictionary keys are read-only.",
        ),
        (
            "s: set[str]",
            "for e in s:\n    «e» = \"x\"",
            "Cannot change e",
            "Set elements are read-only.",
        ),
    ] {
        cases.case(params, || {
            let value = one(params, lines, "M3107");
            says(
                &value,
                message,
                cause,
                &["Store the changed value in a new local variable."],
            );
        });
    }
    cases.finish();
}

/// Every bracket of the text has its partner.
fn whole(text: &str) -> bool {
    let mut open = Vec::new();
    for character in text.chars() {
        match character {
            '(' | '[' => open.push(character),
            ')' if open.pop() != Some('(') => return false,
            ']' if open.pop() != Some('[') => return false,
            _ => {}
        }
    }
    open.is_empty()
}

#[test]
fn a_message_names_the_root_and_quotes_whole_expressions() {
    let mut cases = Cases::default();
    for (params, lines, message) in [
        (
            "",
            "rows = [[\"a\"]]\nfor row in rows[0 to 1]:\n    b = «row»",
            "Cannot move row out of rows",
        ),
        (
            "",
            "rows = [[\"a\"]]\nfor row in (rows)[0 to 1]:\n    b = «row»",
            "Cannot move row out of rows",
        ),
        (
            "",
            "rows = [[\"a\"]]\nfor row in rows[0 to 1][0 to 1]:\n    b = «row»",
            "Cannot move row out of rows",
        ),
        (
            "rows: list[list[str]]",
            "for row in rows[0 to 1]:\n    b = «row»",
            "Cannot move row out of rows",
        ),
        (
            "",
            "rows = [[\"a\"]]\nb = «rows[0 to 1][0]»",
            "Cannot move rows[0 to 1][0] out of rows",
        ),
        (
            "",
            "for row in load()[0 to 1]:\n    b = «row»",
            "Cannot move row out of load()[0 to 1]",
        ),
    ] {
        cases.case(lines, || {
            let value = one(params, lines, "M3107");
            assert_eq!(value["message"], message, "{value}");
        });
    }
    let whole_text = "xs = [N(\"a\", [[\"b\"]])]\ny = (xs[0]).n";
    cases.case(whole_text, || {
        let source = program("", whole_text);
        let (plain, values) = report(&source, 1);
        assert_eq!(values[0]["code"], "M3107", "{plain}\nin\n{source}");
        assert_eq!(
            values[0]["message"], "Cannot move (xs[0]).n out of xs",
            "{plain}"
        );
    });
    for lines in [
        "xs = [N(\"a\", [[\"b\"]])]\ny = ((xs[0])).n",
        "xs = [N(\"a\", [[\"b\"]])]\ny = ((xs[0]).n)",
        "y = (items()[0]).n",
        "y = ((items())[0].n)",
        "xs = [N(\"a\", [[\"b\"]])]\ny = ((xs[0 to 1])[0]).n",
        "c = C()\ny = (c).name",
        "c = C()\ny = ((c).name)",
    ] {
        cases.case(lines, || {
            let source = program("", lines);
            let (plain, values) = report(&source, 1);
            let value = &values[0];
            assert_eq!(value["code"], "M3107", "{plain}\nin\n{source}");
            let message = value["message"].as_str().unwrap();
            assert!(whole(message), "{message} in\n{source}");
            for line in help(value) {
                assert!(whole(&line), "{line} in\n{source}");
            }
        });
    }
    cases.finish();
}

const COPY: &str = "Use x.copy() for an independent copy.";

#[test]
fn a_loop_over_two_collections_offers_both_or_the_copy() {
    let mut cases = Cases::default();
    const LOCALS: &str = "a = [\"a\"]\nb = [\"b\"]\n";
    cases.case("both can be given", || {
        let value = one(
            "c: bool",
            &format!("{LOCALS}for x in a if c else b:\n    y = «x»"),
            "M3107",
        );
        assert_eq!(value["message"], "Cannot move x out of a");
        assert_eq!(
            help(&value),
            [
                COPY,
                "Use for x in move a if c else move b to take each x. You cannot use a or b afterward.",
            ]
        );
        passes(&program(
            "c: bool",
            &format!("{LOCALS}for x in a if c else b:\n    y = x.copy()\nprint(a)\nprint(b)"),
        ));
        passes(&program(
            "c: bool",
            &format!("{LOCALS}for x in move a if c else move b:\n    y = x"),
        ));
        // "You cannot use a or b afterward."
        for name in ["a", "b"] {
            one(
                "c: bool",
                &format!("{LOCALS}for x in move a if c else move b:\n    y = x\nprint(«{name}»)"),
                "M3101",
            );
        }
    });
    for (params, setup) in [
        ("c: bool, read b: list[str]", "a = [\"a\"]\n"),
        ("c: bool, b: list[str]", "a = [\"a\"]\n"),
        (
            "c: bool",
            "a = [\"a\"]\nm = [[\"b\"]]\nb = m[0].copy()\nv = m[0 to 1]\n",
        ),
        ("c: bool, write b: list[str]", "a = [\"a\"]\n"),
    ] {
        cases.case(format!("only the copy: {params} {setup}"), || {
            let other = if setup.contains("v = m") { "m[0]" } else { "b" };
            let lines = format!("{setup}for x in a if c else {other}:\n    y = «x»");
            let value = one(params, &lines, "M3107");
            assert_eq!(help(&value), [COPY]);
            passes(&program(
                params,
                &format!("{setup}for x in a if c else {other}:\n    y = x.copy()"),
            ));
        });
    }
    cases.finish();
}

#[test]
fn a_part_behind_a_destructor_in_an_arm_has_the_words_of_the_part() {
    let mut cases = Cases::default();
    const TWO: &str = "i = C()\nj = C()\n";
    cases.case("each arm", || {
        let plain = one("", "i = C()\ny = «i.name»", "M3107");
        assert_eq!(plain["message"], "Cannot move i.name out of i");
        let source = program("c: bool", &format!("{TWO}y = (i if c else j).name"));
        let (text, values) = report(&source, 2);
        for (value, name) in values.iter().zip(["i", "j"]) {
            assert_eq!(value["code"], "M3107", "{text}\nin\n{source}");
            assert_eq!(
                value["message"],
                format!("Cannot move {name}.name out of {name}"),
                "{text}"
            );
            assert_eq!(value["cause"], plain["cause"], "{text}");
            let expected: Vec<_> = help(&plain)
                .iter()
                .map(|line| {
                    line.replace("i.name", &format!("{name}.name"))
                        .replace(" in i,", &format!(" in {name},"))
                })
                .collect();
            assert_eq!(help(value), expected, "{text}");
        }
    });
    cases.finish();
}
