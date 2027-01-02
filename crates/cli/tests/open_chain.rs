//! M26.4.5: a known failure before an open operand is reported, once.
//! @spec FR-4, NFR-2
mod every;
mod findings;
mod semantics;
mod support;
use every::{Cases, answer, function};
use findings::at;
use semantics::accepts;

#[test]
fn the_failure_is_reported_when_evidence_comes_later() {
    let mut cases = Cases::default();
    for (marked, evidence, code) in [
        (
            "y = 9223372036854775807 «+» 1 + x[0]",
            "x.append(1)",
            "M2012",
        ),
        (
            "y = 9223372036854775807 «+» 1 + x[0] + 1",
            "x.append(1)",
            "M2012",
        ),
        (
            "y = 4611686018427387904 «*» 4 * x[0]",
            "x.append(1)",
            "M2012",
        ),
        ("y = 1 «//» 0 + x[0]", "x.append(1)", "M2015"),
        (
            "y = 9223372036854775807 «+» 1 + x[0]",
            "x.append(u8(1))",
            "M2012",
        ),
    ] {
        let source = function("", &format!("x = []\n{marked}\n{evidence}"));
        cases.case(marked, || {
            at(&source, &[code]);
        });
    }
    cases.finish();
}

#[test]
fn the_failure_is_reported_without_evidence_too() {
    let source = function("", "«x» = []\ny = 9223372036854775807 «+» 1 + x[0]");
    at(&source, &["M2007", "M2012"]);
}

#[test]
fn the_front_counts_in_its_final_type() {
    accepts(&function("", "x = []\ny = 200 + 100 + x[0]\nx.append(1)"));
    accepts(&function(
        "",
        "x = []\ny = 200 + 100 + x[0]\nx.append(u8(1))",
    ));
    let source = function("", "x = []\ny = 100 + 100 + x[0]\nx.append(u8(1))");
    accepts(&source);
}

#[test]
fn what_stands_behind_the_open_operand_is_not_decided() {
    let source = function(
        "",
        "x = []\ny = x[0] + 9223372036854775807 + 1\nx.append(1)",
    );
    assert_eq!(answer(&source).codes(), [""; 0]);
}
