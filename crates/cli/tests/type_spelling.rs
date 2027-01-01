//! One type has one spelling, whatever commas and parentheses the source has.
//! @spec FR-3, NFR-2
mod findings;
mod occurrences;
mod semantics;
mod support;
use occurrences::types;
use semantics::{FILE, accepts, observe, rejects, save};
use support::{Folder, run, text};

#[test]
fn commas_and_parentheses_do_not_make_another_type() {
    for (given, result) in [
        ("list[int,]", "list[int]"),
        ("list[(int)]", "list[int]"),
        ("list[int]", "list[(int),]"),
        ("list[list[(int),]]", "list[list[int]]"),
        ("tuple[(int), str,]", "tuple[int, str]"),
        ("array[(int), 3,]", "array[int, 3]"),
        ("dict[(str), int,]", "dict[str, int]"),
        ("set[(int),]", "set[int]"),
        ("list[(int)?]", "list[int?]"),
        ("fn((int)) -> (int)", "fn(int) -> int"),
        ("fn(int) -> list[int,]", "fn(int) -> list[int]"),
        ("tuple[int,]", "tuple[int]"),
    ] {
        accepts(&format!("fn f(x: {given}) -> {result} = x\n"));
    }
    accepts("alias Row = list[(int),]\nfn f(x: Row) -> list[int] = x\n");
    accepts("fn f(x: list[int,]):\n    y: list[int] = x\n");
}

#[test]
fn the_spelling_of_a_type_is_the_canonical_one() {
    types(
        "fn f(a: list[int,], b: list[(int)], c: list[int]):\n    x = «a»\n    y = «b»\n    z = «c»\n",
        &["list[i64]", "list[i64]", "list[i64]"],
    );
}

#[test]
fn a_tuple_of_one_stays_a_tuple() {
    rejects("fn f(x: tuple[int,]) -> ‹int› = «x»\n", "M2026", &["tuple"]);
    accepts("fn f(x: tuple[int,]) -> tuple[int] = x\n");
}

#[test]
fn a_layout_change_does_not_change_the_result() {
    let folder = Folder::new();
    save(
        &folder,
        "fn take(xs: list[int,]) -> list[(int)]=xs\nfn first(xs:tuple[int,str,])->tuple[int,str] = xs\n",
    );
    observe(&folder, &["check", FILE], 0, 0);
    let formatted = run(&folder, &["fmt", FILE]);
    assert!(formatted.status.success(), "{}", text(&formatted.stderr));
    observe(&folder, &["check", FILE], 0, 0);
}

#[test]
fn calling_a_foreign_function_parameter_reports_only_the_later_release() {
    let found = findings::report(
        "fn f(cb: extern \"C\" fn(i32) -> i32, x: i32) -> i32 = cb(x)\n",
        1,
    );
    assert_eq!(found[0].code(), "M8005");
}
