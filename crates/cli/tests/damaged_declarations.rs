//! M26.5.1: one mistake in a declaration causes no message about its uses.
//! @spec FR-3, NFR-2
mod every;
mod findings;
mod semantics;
mod support;
use every::Cases;
use findings::report;

/// One message of the parser, and none at the uses.
fn only_the_syntax(cases: &mut Cases, source: &str) {
    cases.case(source, || {
        let found = report(source, 1);
        assert!(found[0].code().starts_with("M1"), "{}", found[0].words());
    });
}

#[test]
fn a_damaged_header_parameter_or_field() {
    let mut cases = Cases::default();
    for source in [
        "fn f():\n    for i in :\n        _ = i\n",
        "fn g(a: int, b) -> int = 1\nfn h() -> int = g(1, 2)\n",
        "record R:\n    a:\n    b: int\nfn h(r: R) -> int = r.a\n",
    ] {
        only_the_syntax(&mut cases, source);
    }
    cases.finish();
}

#[test]
fn a_name_that_a_constant_may_not_have() {
    let mut cases = Cases::default();
    for source in [
        "Bad = 3\nfn h() -> int = Bad\nfn k():\n    x: int = Bad + 1\n",
        "fn h():\n    Bad = 3\n    x: int = Bad + 1\n    _ = Bad\n",
    ] {
        cases.case(source, || {
            let found = report(source, 1);
            assert_eq!(found[0].code(), "M2005", "{}", found[0].words());
        });
    }
    cases.finish();
}

#[test]
fn a_line_with_a_wrong_dedent_declares_no_constant() {
    let source = "fn f():\n    if True:\n        pass\n   y = 1\n";
    let found = report(source, 1);
    assert_eq!(found[0].code(), "M1005", "{}", found[0].words());
}

#[test]
fn the_rest_of_the_file_is_still_checked() {
    let mut cases = Cases::default();
    for source in [
        "record R:\n    a:\n    b: Missing\nfn k():\n    s: str = 1\n",
        "fn f():\n    for i in :\n        _ = i\nfn k():\n    s: str = 1\n    _ = missing\n",
    ] {
        cases.case(source, || {
            let found = report(source, 3);
            assert!(found[0].code().starts_with("M1"), "{}", found[0].words());
            let codes: Vec<_> = found[1..].iter().map(|told| told.code()).collect();
            let expected: &[&str] = if source.starts_with("record") {
                &["M2002", "M2030"]
            } else {
                &["M2030", "M2002"]
            };
            assert_eq!(codes, expected);
        });
    }
    cases.finish();
}
