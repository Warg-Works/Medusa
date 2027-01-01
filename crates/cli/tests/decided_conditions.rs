//! M26.4.4: a condition is decided when one side decides it.
//! @spec FR-3, FR-4, NFR-2
mod every;
mod findings;
mod semantics;
mod support;
use every::{Cases, answer, function};
use findings::at;
use semantics::accepts;

const ID: &str = "fn id[T](x: T) -> T = x\n";
const PARAMS: &str = "flag: bool, n: int";

/// A known failure that only runs when the branch does.
const FAILS: &str = "_ = u8(255) + u8(1)";

/// Every place of a decided condition that is never taken.
fn dead_branches(left: &str) -> Vec<String> {
    vec![
        format!("if {left} and False:\n    {FAILS}"),
        format!("if False and {left}:\n    {FAILS}"),
        format!("if {left} or True:\n    pass\nelse:\n    {FAILS}"),
        format!("while {left} and False:\n    {FAILS}"),
        format!(
            "match n:\n    case 1 if {left} and False:\n        {FAILS}\n    case _:\n        pass"
        ),
        format!("k = (u8(255) + u8(1)) if {left} and False else u8(0)"),
        format!("k = u8(0) if {left} or True else (u8(255) + u8(1))"),
    ]
}

#[test]
fn the_dead_branch_reports_no_known_failure() {
    let mut cases = Cases::default();
    for lines in dead_branches("flag") {
        let source = function(PARAMS, &lines);
        cases.case(&lines, || accepts(&source));
    }
    let no_end = "fn f(c: bool) -> int:\n    if c or True:\n        return 1\n";
    cases.case(no_end, || accepts(no_end));
    cases.finish();
}

#[test]
fn an_undecided_or_open_left_side_is_decided_too() {
    let mut cases = Cases::default();
    for lines in dead_branches("id(True)") {
        let source = format!("{ID}{}", function(PARAMS, &lines));
        cases.case(&lines, || {
            assert_eq!(answer(&source).codes(), [""; 0], "{source}");
        });
    }
    for lines in dead_branches("x[0]") {
        let source = function(PARAMS, &format!("x = []\n{lines}\nx.append(True)"));
        cases.case(&lines, || {
            assert_eq!(answer(&source).codes(), [""; 0], "{source}");
        });
    }
    cases.finish();
}

#[test]
fn names_and_types_are_still_checked_in_the_dead_branch() {
    let mut cases = Cases::default();
    for (line, code) in [
        ("_ = missing", "M2002"),
        ("s: str = 1", "M2030"),
        ("_ = n + \"a\"", "M2014"),
    ] {
        for condition in ["flag and False", "flag or True"] {
            let branch = if condition.contains("and") {
                format!("if {condition}:\n    {line}")
            } else {
                format!("if {condition}:\n    pass\nelse:\n    {line}")
            };
            let source = function(PARAMS, &branch);
            cases.case(&branch, || {
                assert_eq!(answer(&source).codes(), [code], "{source}");
            });
        }
    }
    cases.finish();
}

#[test]
fn the_left_side_is_still_evaluated() {
    let mut cases = Cases::default();
    for marked in [
        "if u8(255) «+» u8(1) == 0 and False:\n    pass",
        "if u8(255) «+» u8(1) == 0 or True:\n    pass",
        "if 1 «//» 0 == 0 and False:\n    pass",
    ] {
        let source = function(PARAMS, marked);
        cases.case(marked, || {
            let code = if marked.contains("//") {
                "M2015"
            } else {
                "M2012"
            };
            at(&source, &[code]);
        });
    }
    cases.finish();
}

#[test]
fn a_condition_that_neither_side_decides_stays_reachable() {
    let source = function(
        PARAMS,
        &format!("if flag and True:\n    {FAILS}\nif flag or False:\n    {FAILS}"),
    );
    assert_eq!(answer(&source).codes(), ["M2012", "M2012"]);
}
