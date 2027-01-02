//! M4.8.5: the receiver of a method and an indexed value are used behind their arguments and index.
//! Each arm that can be selected is used there, also an arm that has arms of its own.
//! @spec FR-11, FR-12, NFR-2
mod every;
mod ownership;
mod semantics;
mod support;

use every::Cases;
use ownership::{marked, passes, related, report, span};

const HEAD: &str = "record L:
    xs: list[str]
fn text_of(owned xs: list[str]) -> str:
    return \"z\"
fn place_of(owned xs: list[str]) -> int:
    return 0
fn close_record(owned p: L) -> str:
    return \"z\"
fn number_of(owned p: L) -> int:
    return 0
fn look(xs: list[str]) -> str:
    return \"z\"
fn size_of(xs: list[str]) -> int:
    return 0
fn f(c: bool, e: bool):
    a = [\"a\"]
    b = [\"b\"]
    d = [\"d\"]
    p = L([\"p\"])
    q = L([\"q\"])
";

/// The function with its locals and these lines.
fn program(lines: &str) -> String {
    let mut source = HEAD.to_owned();
    for line in lines.lines() {
        source.push_str(&format!("    {line}\n"));
    }
    source
}

/// The one M3101 of a line: it marks the «receiver or indexed value», or an arm inside it,
/// and names the ‹moved|argument› as the place of the move. Gives the message.
fn refused(line: &str) -> String {
    let line = marked(&program(line));
    assert_eq!(line.primary.len(), 1);
    let (used, moved) = (line.primary[0].clone(), line.named[0].1.clone());
    let (plain, values) = report(&line.source, 1);
    let value = &values[0];
    assert_eq!(value["code"], "M3101", "{plain}\nin\n{}", line.source);
    let found = span(&value["span"]);
    assert!(
        used.start <= found.start && found.end <= used.end,
        "{:?} is marked: {plain}\nin\n{}",
        &line.source[found],
        line.source
    );
    assert_eq!(
        related(value).first(),
        Some(&("moved".to_owned(), moved)),
        "{plain}\nin\n{}",
        line.source
    );
    value["message"].as_str().unwrap().to_owned()
}

/// The move runs on every path, so the message says so and names the variable.
fn gone(line: &str, name: &str) {
    assert_eq!(
        refused(line),
        format!("Cannot use {name} after it was moved"),
        "{line}"
    );
}

/// The same where the arm is a part of the moved record: the message names the record.
fn part_gone(line: &str, name: &str) {
    let message = refused(line);
    assert!(
        message.starts_with("Cannot use ")
            && message.contains("moved")
            && message.split([' ', '.']).any(|word| word == name),
        "{message} for {line}"
    );
}

#[test]
fn a_receiver_is_used_behind_its_arguments() {
    let mut cases = Cases::default();
    for (line, name) in [
        ("«(a if c else b)».append(text_of(move ‹moved|a›))", "a"),
        ("«(b if c else a)».append(text_of(move ‹moved|a›))", "a"),
        ("«(a if c else b)».append(text_of(move ‹moved|b›))", "b"),
        ("«((a if c else b))».append(text_of(move ‹moved|a›))", "a"),
        (
            "«(a if c else b)».insert(place_of(move ‹moved|a›), \"s\")",
            "a",
        ),
        ("«(a if c else b)».insert(0, text_of(move ‹moved|a›))", "a"),
        (
            "_ = «(a if c else b)».remove(place_of(move ‹moved|a›))",
            "a",
        ),
        ("«(a if c else b)».extend([text_of(move ‹moved|a›)])", "a"),
        ("«(a if True else b)».append(text_of(move ‹moved|a›))", "a"),
        ("«a».append(text_of(move ‹moved|a›))", "a"),
    ] {
        cases.case(line, || gone(line, name));
    }
    cases.case("a move on one path of the argument", || {
        let message = refused("«(a if c else b)».append(text_of(move ‹moved|a›) if e else \"s\")");
        assert_eq!(message, "Cannot use a because it may have been moved");
    });
    cases.case("a part of the arm that is selected", || {
        part_gone(
            "«(p if c else q).xs».append(close_record(move ‹moved|p›))",
            "p",
        );
        part_gone(
            "«(p if c else q).xs».append(close_record(move ‹moved|q›))",
            "q",
        );
    });
    cases.finish();
}

#[test]
fn an_indexed_value_is_read_behind_its_index() {
    let mut cases = Cases::default();
    for (line, name) in [
        ("print(«(a if c else b)»[place_of(move ‹moved|a›)])", "a"),
        ("print(«(b if c else a)»[place_of(move ‹moved|a›)])", "a"),
        ("print(«(a if c else b)»[place_of(move ‹moved|b›)])", "b"),
        (
            "x = «(a if c else b)»[place_of(move ‹moved|a›)].copy()",
            "a",
        ),
        ("print(«(a if True else b)»[place_of(move ‹moved|a›)])", "a"),
        ("print(«a»[place_of(move ‹moved|a›)])", "a"),
    ] {
        cases.case(line, || gone(line, name));
    }
    cases.finish();
}

#[test]
fn an_arm_with_arms_of_its_own_is_used_there_too() {
    let mut cases = Cases::default();
    for (line, name) in [
        (
            "«(a if c else (b if e else d))».append(text_of(move ‹moved|b›))",
            "b",
        ),
        (
            "«(a if c else (b if e else d))».append(text_of(move ‹moved|d›))",
            "d",
        ),
        (
            "print(«(a if c else (b if e else d))»[place_of(move ‹moved|d›)])",
            "d",
        ),
        (
            "«(a if c else (p if e else q).xs)».append(text_of(move ‹moved|a›))",
            "a",
        ),
    ] {
        cases.case(line, || gone(line, name));
    }
    for (line, name) in [
        (
            "«(a if c else (p if e else q).xs)».append(close_record(move ‹moved|p›))",
            "p",
        ),
        (
            "«(a if c else (p if e else q).xs)».append(close_record(move ‹moved|q›))",
            "q",
        ),
        (
            "«(p if c else (q if e else p)).xs».append(close_record(move ‹moved|q›))",
            "q",
        ),
        (
            "print(«(a if c else (p if e else q).xs)»[number_of(move ‹moved|q›)])",
            "q",
        ),
    ] {
        cases.case(line, || part_gone(line, name));
    }
    cases.finish();
}

#[test]
fn an_arm_that_is_never_selected_is_not_used() {
    let mut cases = Cases::default();
    for lines in [
        "(a if False else b).append(text_of(move a))\nprint(b)",
        "(b if True else a).append(text_of(move a))\nprint(b)",
        "print((a if False else b)[place_of(move a)])\nprint(b)",
        "(a if False else (b if False else d)).append(text_of(move a))\nprint(d)",
        "(a if c else (p if False else q).xs).append(close_record(move p))\nprint(a)\nprint(q.xs)",
    ] {
        cases.case(lines, || passes(&program(lines)));
    }
    cases.finish();
}

#[test]
fn an_argument_that_takes_no_selected_value_passes() {
    let mut cases = Cases::default();
    for lines in [
        "(a if c else b).append(look(a))\nprint(a)\nprint(b)",
        "(a if c else b).insert(size_of(b), \"s\")\nprint(a)\nprint(b)",
        "(a if c else b).append(text_of(move d))\nprint(a)\nprint(b)",
        "(a if c else b).append(text_of(a.copy()))\nprint(a)\nprint(b)",
        "print((a if c else b)[size_of(a)])\nprint(a)\nprint(b)",
        "print((a if c else b)[place_of(move d)])\nprint(a)\nprint(b)",
        "(a if c else (p if e else q).xs).append(text_of(move b))\nprint(a)\nprint(p.xs)\nprint(q.xs)",
        "print((a if c else (p if e else q).xs)[size_of(q.xs)])\nprint(a)\nprint(p.xs)\nprint(q.xs)",
    ] {
        cases.case(lines, || passes(&program(lines)));
    }
    cases.finish();
}
