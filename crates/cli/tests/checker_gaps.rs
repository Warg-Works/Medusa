//! M26.17.1: a value that `check` cannot decide is reported as M9002, never passed.
//! @spec FR-3, NFR-2
//!
//! A gap cannot be written in a program, so the test build plants one:
//! `no-answer:x` takes the type from the value that `x` gets, and `no-message:x` marks it
//! failed without a message.
mod every;
mod semantics;
mod support;
use every::{Cases, answer};
use semantics::{Example, FILE, save};
use serde_json::{Value, json};
use support::{Folder, medusa, run_as, text};

const MESSAGE: &str = "Medusa could not check this value";
const CAUSE: &str = "This is a fault in Medusa, not in your program.";
const HELP: &str = "Report it with this line and your version of Medusa.";
const FAULTS: [&str; 2] = ["no-answer:x", "no-message:x"];

/// The value that `x` gets is marked. Later lines read `x` without a message of their own.
const VALUES: [&str; 14] = [
    "fn f():\n    x = «1»\n    _ = x\n",
    "fn f():\n    x = «1 + 2»\n    y = x + 1\n    _ = y\n",
    "fn f():\n    x: int = «1»\n    _ = x\n",
    "fn g() -> int:\n    return 1\nfn f():\n    x = «g()»\n    _ = x\n",
    "fn f(s: str):\n    x = «s»\n    _ = x\n",
    "fn f():\n    x = «[1, 2]»\n    x.append(3)\n    _ = len(x)\n",
    "fn f():\n    x = «\"a\"»\n    y: str = x\n    _ = y\n",
    "fn f(c: bool):\n    x = «1 if c else 2»\n    _ = x\n",
    "fn f():\n    x = «(1, \"a\")»\n    a, b = x\n    _ = a\n",
    "fn f(d: list[int]):\n    x = «d[0]»\n    _ = x * 2\n",
    "record R:\n    a: int\nfn f(r: R):\n    x = «r.a»\n    _ = x\n",
    "fn f(c: bool):\n    if c:\n        x = «1»\n        _ = x\n",
    "fn f():\n    for i in 0 to 3:\n        x = «i + 1»\n        _ = x\n",
    "fn f():\n    x = «-1.5»\n    _ = x\n",
];

/// Each message of `check` with this fault, in text and JSON, and the exit status.
fn reported(source: &str, fault: &str, exit: i32) -> (String, Vec<Value>) {
    let folder = Folder::new();
    save(&folder, source);
    let check = |args: &[&str]| {
        let out = run_as(&medusa(), &folder, args, Some(fault));
        let stderr = text(&out.stderr).to_owned();
        assert_eq!(out.status.code(), Some(exit), "{stderr}");
        assert!(out.stdout.is_empty(), "{stderr}");
        assert_eq!(folder.names("."), [FILE], "nothing is built from the file");
        stderr
    };
    let plain = check(&["check", FILE]);
    let json = check(&["check", FILE, "--json"]);
    let mut values: Vec<Value> = json
        .lines()
        .map(|line| serde_json::from_str(line).unwrap_or_else(|_| panic!("no JSON: {line}")))
        .collect();
    assert_eq!(
        values.pop().expect("a summary"),
        json!({"schema":1,"kind":"summary","errors":values.len(),"warnings":0,"exit":exit}),
        "{plain}"
    );
    assert_eq!(
        plain
            .lines()
            .filter(|line| line.starts_with("error["))
            .count(),
        values.len(),
        "{plain}"
    );
    (plain, values)
}

/// The M9002 at the «mark», with its words, and these other codes beside it.
fn gap(marked: &str, fault: &str, others: &[&str]) {
    let example = Example::new(marked);
    let (plain, values) = reported(&example.source, fault, 3);
    let (gaps, rest): (Vec<_>, Vec<_>) = values.iter().partition(|v| v["code"] == "M9002");
    assert_eq!(gaps.len(), 1, "{plain}");
    let mut found: Vec<_> = rest.iter().map(|v| v["code"].as_str().unwrap()).collect();
    found.sort();
    assert_eq!(found, others, "{plain}");
    let value = gaps[0];
    assert_eq!(value["severity"], "error", "{plain}");
    assert_eq!(value["message"], MESSAGE, "{plain}");
    assert_eq!(value["cause"], CAUSE, "{plain}");
    let help: Vec<_> = value["help"]
        .as_array()
        .unwrap()
        .iter()
        .map(|item| item["message"].as_str().unwrap())
        .collect();
    assert_eq!(help, [HELP], "{plain}");
    example.compare(&plain, value, "M9002", 0, &[]);
}

fn each_value(fault: &str) {
    let mut cases = Cases::default();
    for marked in VALUES {
        cases.case(marked, || gap(marked, fault, &[]));
    }
    cases.finish();
}

#[test]
fn a_value_without_a_type_is_a_gap() {
    each_value("no-answer:x");
}

#[test]
fn a_value_that_failed_without_a_message_is_a_gap() {
    each_value("no-message:x");
}

#[test]
fn an_error_in_another_function_does_not_hide_a_gap() {
    let mut cases = Cases::default();
    for fault in FAULTS {
        for (marked, other) in [
            (
                "fn g():\n    y: int = \"a\"\nfn f():\n    x = «1»\n    _ = x\n",
                "M2030",
            ),
            (
                "fn f():\n    x = «1»\n    _ = x\nfn g():\n    y: int = \"a\"\n",
                "M2030",
            ),
            (
                "fn f():\n    x = «1»\n    _ = x\nfn g():\n    _ = missing\n",
                "M2002",
            ),
        ] {
            cases.case(format!("{fault}\n{marked}"), || {
                gap(marked, fault, &[other]);
            });
        }
    }
    cases.finish();
}

#[test]
fn another_message_of_the_same_function_does_not_cover_a_failure_without_one() {
    let mut cases = Cases::default();
    for (marked, other) in [
        (
            "fn f():\n    y: int = \"a\"\n    x = «1»\n    _ = x\n",
            "M2030",
        ),
        (
            "fn f():\n    x = «1»\n    _ = x\n    y: int = \"a\"\n",
            "M2030",
        ),
    ] {
        cases.case(marked, || gap(marked, "no-message:x", &[other]));
    }
    cases.finish();
}

/// `left-open:x` leaves the type of the value that `x` gets open, with no message.
#[test]
fn a_value_that_stays_open_is_a_gap() {
    let mut cases = Cases::default();
    for marked in [VALUES[0], VALUES[2], VALUES[4]] {
        cases.case(marked, || gap(marked, "left-open:x", &[]));
    }
    cases.case("beside an error in another function", || {
        gap(
            "fn g():\n    y: int = \"a\"\nfn f():\n    x = «1»\n    _ = x\n",
            "left-open:x",
            &["M2030"],
        );
    });
    cases.finish();
}

#[test]
fn without_a_planted_fault_nothing_changes() {
    let mut cases = Cases::default();
    for marked in VALUES {
        let source = Example::new(marked).source;
        cases.case(format!("no fault\n{source}"), || {
            let found = answer(&source);
            assert_eq!(found.codes(), [""; 0], "{:?}", found.messages);
            assert!(!found.modules().contains("none"), "{:?}", found.undecided);
            // A fault for a name that the program does not have plants nothing.
            for fault in ["no-answer:zz", "no-message:zz"] {
                let (plain, values) = reported(&source, fault, 0);
                assert!(values.is_empty() && plain.is_empty(), "{plain}");
            }
        });
    }
    cases.finish();
}

#[test]
fn a_value_without_a_type_beside_an_error_or_in_a_damaged_file_is_no_gap() {
    let mut cases = Cases::default();
    for (source, codes) in [
        (
            "fn f():\n    y = missing\n    z = y\n    _ = z\n",
            &["M2002"][..],
        ),
        (
            "fn f():\n    y = 1 + \"a\"\n    z = y\n    _ = z\n",
            &["M2014"],
        ),
        (
            "fn f():\n    y: int = \"a\"\n    z = y\n    _ = z\n",
            &["M2030"],
        ),
        ("fn f():\n    y = []\n    z = y\n    _ = z\n", &["M2007"]),
    ] {
        cases.case(source, || {
            let (plain, values) = reported(source, "no-answer:zz", 1);
            let found: Vec<_> = values.iter().map(|v| v["code"].as_str().unwrap()).collect();
            assert_eq!(found, codes, "{plain}");
        });
    }
    for source in [
        "fn f():\n    y = (1 +\n    z = y\n",
        "record R:\n    a int\nfn f(r: R):\n    y = r.a\n    _ = y\n",
        "fn f():\n    y = [1,, 2]\n    z = y\n    _ = z\n",
    ] {
        cases.case(source, || {
            let (plain, values) = reported(source, "no-answer:zz", 1);
            let codes: Vec<_> = values.iter().map(|v| v["code"].as_str().unwrap()).collect();
            assert!(
                codes.iter().any(|code| code.starts_with("M1")) && !codes.contains(&"M9002"),
                "{plain}"
            );
        });
    }
    cases.finish();
}
