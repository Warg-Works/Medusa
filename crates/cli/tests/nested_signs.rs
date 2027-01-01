//! M26.4.3: signs around a literal pass its wanted type on.
//! @spec FR-4, NFR-2
mod every;
mod occurrences;
mod semantics;
mod support;
use every::{Cases, within};
use occurrences::types;
use semantics::{FILE, accepts};
use std::process::Command;
use support::{Folder, medusa, text};

#[test]
fn nested_signs_take_the_wanted_type() {
    let mut cases = Cases::default();
    for source in [
        "fn f() -> u8 = +(+(1))\n",
        "fn f() -> u8 = +(+(255))\n",
        "fn f() -> i8 = -(-127)\n",
        "fn f() -> i8 = -(-(-128))\n",
        "fn f():\n    x: u8 = +(+(1))\n    y: i8 = - - - - 1\n",
        "fn g(a: u8):\n    pass\nfn f():\n    g(+(+(1)))\n",
    ] {
        cases.case(source, || accepts(source));
    }
    cases.case("the type at the literal", || {
        types("fn f() -> u8 = +(+(«1»))\n", &["u8"]);
    });
    cases.finish();
}

#[test]
fn a_negation_that_does_not_fit_fails_at_the_outer_sign() {
    within("fn f() -> i8 = «-»(-128)\n", &["M2012"]);
}

#[test]
fn without_a_wanted_type_they_are_int() {
    types(
        "fn f():\n    «x» = +(+(1))\n    «y» = -(-128)\n",
        &["i64", "i64"],
    );
}

#[test]
fn many_signs_in_a_row_finish() {
    // A hundred signs pass: an even number gives the literal, an odd one its negation.
    accepts(&format!("fn f() -> i8 = {}1\n", "- ".repeat(100)));
    accepts(&format!("fn f() -> i8 = {}1\n", "- ".repeat(101)));
    // Ten thousand are over the nesting limit, which is a message and no crash.
    let folder = Folder::new();
    let source = format!("fn f() -> i8 = {}1\n", "- ".repeat(10_000));
    std::fs::write(folder.path().join(FILE), source).unwrap();
    let output = Command::new(medusa())
        .args(["check", FILE])
        .current_dir(folder.path())
        .output()
        .unwrap();
    let errors = text(&output.stderr);
    assert_eq!(output.status.code(), Some(1), "{errors}");
    assert!(errors.starts_with("error[M1013]"), "{errors}");
}
