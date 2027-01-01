//! A conversion takes only the kinds of source that its target can take.
//! @spec FR-3, FR-4, NFR-2
mod findings;
mod semantics;
mod support;
use findings::at;
use semantics::accepts;

const DECLARED: &str = "record R:\n    v: int\ntype Id = u8\ntype Other = u8\ntype Name = str\n";

/// Each conversion of `x` of the source type is rejected at the target's name.
fn rejected(source: &str, targets: &[&str]) {
    let mut program = format!("{DECLARED}fn f(x: {source}):\n");
    for target in targets {
        program.push_str(&format!("    _ = «{target}»(x)\n"));
    }
    at(&program, &vec!["M2013"; targets.len()]);
}

fn accepted(source: &str, conversions: &[&str]) {
    let mut program = format!("{DECLARED}fn f(x: {source}):\n");
    for conversion in conversions {
        program.push_str(&format!("    _ = {conversion}\n"));
    }
    accepts(&program);
}

#[test]
fn a_number_comes_from_a_number_or_for_an_integer_from_a_char() {
    accepted("i64", &["i8(x)", "u128(x)", "f32(x)", "f64(x)"]);
    accepted("f32", &["int(x, mode=round)", "f64(x)"]);
    accepted("char", &["u32(x)", "u8(x)", "int(x)", "i128(x)"]);
    rejected("char", &["f32", "f64"]);
    for source in ["list[int]", "bool", "str", "R", "unit"] {
        rejected(source, &["i8", "u8", "i64", "f64"]);
    }
}

#[test]
fn a_char_comes_from_an_integer_or_a_text() {
    accepted("i64", &["char(x)", "char.try_from(x)"]);
    accepted("str", &["char(x)", "char.try_from(x)"]);
    accepts("fn f():\n    a = char(65)\n    b = char(\"b\")\n    c: int = int('a')\n");
    for source in ["f64", "bool", "list[int]", "R", "unit"] {
        rejected(source, &["char"]);
    }
}

#[test]
fn a_distinct_type_takes_what_its_base_takes_and_gives_only_its_base() {
    accepted("i64", &["Id(x)"]);
    accepted("u8", &["Id(x)", "Other(x)"]);
    accepted("Id", &["u8(x)"]);
    rejected("bool", &["Id"]);
    rejected("str", &["Id"]);
    rejected("list[int]", &["Id", "Name"]);
    rejected("Id", &["u64", "f64", "Other", "char"]);
}

#[test]
fn a_mode_and_try_from_change_nothing() {
    for source in ["list[int]", "bool", "str", "unit"] {
        at(
            &format!("fn f(x: {source}):\n    _ = «i8»(x, mode=round)\n    _ = «u8».try_from(x)\n"),
            &["M2013", "M2013"],
        );
    }
}

#[test]
fn a_number_is_not_made_a_boolean_or_a_text() {
    for target in ["bool", "str"] {
        let found = findings::report(&format!("fn f():\n    _ = {target}(1)\n"), 1);
        assert_eq!(found[0].at, target);
        assert!(
            ["M2013", "M2021"].contains(&found[0].code()),
            "{}",
            found[0].words()
        );
    }
}

#[test]
fn known_values_are_checked_against_the_base() {
    for value in ["«Id»(256)", "«Id»(-1)", "«char»(55296)", "«char»(1114112)"] {
        at(
            &format!("type Id = u8\nfn f():\n    _ = {value}\n"),
            &["M2013"],
        );
    }
    for value in ["«char»(\"ab\")", "«char»(\"\")", "«u8»(\"€\")"] {
        at(&format!("fn f():\n    _ = {value}\n"), &["M2013"]);
    }
    accepts("type Id = u8\nfn f():\n    a = Id(255)\n    b = char(55295)\n    c = char(1114111)\n");
    accepts("fn f():\n    _ = u8(158) + u8(u32('a'))\n");
    // 'a' is 97.
    at("fn f():\n    _ = u8(159) «+» u8(u32('a'))\n", &["M2012"]);
}

#[test]
fn a_rejected_conversion_leaves_the_target_type_and_no_value() {
    at(
        "fn g(a: u8):\n    pass\nfn f():\n    x = «u8»(True)\n    g(x)\n    y = x + u8(255)\n    z: u8 = y\n",
        &["M2013"],
    );
    at(
        "type Id = u8\nfn g(a: Id):\n    pass\nfn f(xs: list[int]):\n    x = «Id»(xs)\n    g(x)\n",
        &["M2013"],
    );
}
