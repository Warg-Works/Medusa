//! Every check of an open element runs when its type settles.
//! @spec FR-3, FR-4, NFR-2
mod findings;
mod occurrences;
mod semantics;
mod support;
use findings::{Told, related, report};
use occurrences::types;
use semantics::{accepts, rejects};

const HELPERS: &str = "fn need_text(s: str):\n    pass\nfn need_int(n: int):\n    pass\n";

/// The code, message, cause and main text of each error.
fn said(found: &[Told]) -> Vec<(String, String, String, String)> {
    found
        .iter()
        .map(|told| {
            (
                told.code().to_owned(),
                told.value["message"].to_string(),
                told.value["cause"].to_string(),
                told.at.clone(),
            )
        })
        .collect()
}

fn program(first: &str, second: &str, third: &str, result: &str) -> String {
    let mut source = format!("{HELPERS}fn f(flag: bool, ys: list[int]){result}:\n");
    for part in [first, second, third] {
        for line in part.lines() {
            source.push_str(&format!("    {line}\n"));
        }
    }
    source
}

/// The same check of `x[0]` gives the same messages when the element type was
/// written, when evidence follows and when it stands before.
fn waits(element: &str, value: &str, usage: &str, result: &str, errors: usize) {
    let written = format!("x: list[{element}] = []");
    let evidence = format!("x.append({value})");
    let expected = said(&report(&program(&written, usage, "", result), errors));
    for source in [
        program("x = []", usage, &evidence, result),
        program("x = []", &evidence, usage, result),
    ] {
        assert_eq!(said(&report(&source, errors)), expected, "{source}");
    }
}

/// A place that takes one type gives it to `x`, so a number does not fit after it.
/// With the evidence in front, the place is wrong, as with a written type.
fn settles(usage: &str, marked: &str, result: &str) {
    let written = said(&report(&program("x: list[int] = []", usage, "", result), 1));
    let before = program("x = []", "x.append(1)", usage, result);
    assert_eq!(said(&report(&before, 1)), written, "{before}");
    related(&program("x = []", marked, "x.append(«1»)", result), "M2008");
}

#[test]
fn conditions_and_logic_wait() {
    waits("int", "1", "if x[0]:\n    pass", "", 1);
    waits(
        "int",
        "1",
        "if flag:\n    pass\nelif x[0]:\n    pass",
        "",
        1,
    );
    waits("int", "1", "while x[0]:\n    break", "", 1);
    waits(
        "int",
        "1",
        "match flag:\n    case _ if x[0]:\n        pass\n    case _:\n        pass",
        "",
        1,
    );
    waits("int", "1", "_ = 1 if x[0] else 2", "", 1);
    waits("int", "1", "_ = x[0] and flag", "", 1);
    waits("int", "1", "_ = flag or x[0]", "", 1);
    waits("int", "1", "_ = not x[0]", "", 1);
    waits("bool", "True", "_ = ~x[0]", "", 1);
    waits("bool", "True", "_ = -x[0]", "", 1);
}

#[test]
fn comparisons_conversions_indices_and_members_wait() {
    waits("int", "1", "_ = x[0] == \"a\"", "", 1);
    waits("bool", "True", "_ = u8(x[0])", "", 1);
    waits("bool", "True", "_ = ys[x[0]]", "", 1);
    waits("int", "1", "for i in x[0]:\n    pass", "", 1);
    waits("int", "1", "_ = x[0].nope", "", 1);
    waits("int", "1", "_ = byte_len(x[0])", "", 1);
}

#[test]
fn contracts_items_joins_and_breaks_wait() {
    settles("s: str = x[0]", "s: str = ‹x[0]›", "");
    settles(
        "if flag:\n    return x[0]\nreturn \"a\"",
        "if flag:\n    return ‹x[0]›\nreturn \"a\"",
        " -> str",
    );
    waits("int", "1", "_ = [\"a\", x[0]]", "", 1);
    waits("int", "1", "_ = x[0] if flag else \"a\"", "", 1);
    waits(
        "int",
        "1",
        "v = loop:\n    if flag:\n        break \"a\"\n    break x[0]",
        "",
        1,
    );
    // One path keeps the open type, the other converts it.
    waits("int", "1", "y = x[0]\nif flag:\n    y = f64(y)", "", 1);
}

#[test]
fn a_value_that_depends_on_an_open_one_is_open_too() {
    waits("int", "1", "y = ~x[0]\nneed_text(y)", "", 1);
    // The value has failed, so nothing after it is told again.
    waits("int", "1", "y = x[0].name\nneed_text(y)", "", 1);
    waits("int", "1", "for i in x[0]:\n    need_text(i)", "", 1);
    waits(
        "int",
        "1",
        "y = x[0]\nz = ~y\nif z:\n    pass\nneed_text(z)",
        "",
        2,
    );
    // A conversion has its target type at once.
    waits("int", "1", "z = u8(x[0])\nneed_text(z)", "", 1);
}

#[test]
fn without_evidence_only_the_missing_type_is_reported() {
    for usage in [
        "if x[0]:\n        pass",
        "_ = x[0].nope",
        "y = ~x[0]\n    need_text(y)",
    ] {
        rejects(
            &format!("{HELPERS}fn f():\n    «x» = []\n    {usage}\n"),
            "M2007",
            &["x"],
        );
    }
}

#[test]
fn a_place_that_takes_one_type_is_enough_evidence() {
    let source = program("«x» = []", "s: str = x[0]", "", "");
    accepts(&source.replace(['«', '»'], ""));
    types(&source, &["list[str]"]);
}

#[test]
fn code_that_does_not_run_still_reports_types() {
    settles(
        "if False:\n    need_text(x[0])",
        "if False:\n    need_text(‹x[0]›)",
        "",
    );
}

#[test]
fn many_waiting_checks_are_all_run() {
    let waiting = "if x[0]:\n    pass\n".repeat(3000);
    accepts(&program("x = []", &waiting, "x.append(True)", ""));
    let found = report(&program("x = []", &waiting, "x.append(1)", ""), 3000);
    assert!(found.iter().all(|told| told.code() == "M2032"));
}
