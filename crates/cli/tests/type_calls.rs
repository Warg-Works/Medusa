//! M26.12.2: a call of any type has an answer.
//! @spec FR-3, FR-54, NFR-2
mod every;
mod semantics;
mod support;
use every::{Cases, answer, function, help, left_to, within, words};
use std::panic::{AssertUnwindSafe, catch_unwind};

const HEAD: &str = "record R:
    x: int
record W[T]:
    v: T
    n: int
component C:
    n: int
component K[T]:
    v: T
enum E:
    A
trait T:
    fn go() -> int
alias A = int
alias V[X] = list[X]
type D = int
type P: int:
    where value > 0
";

fn program(lines: &str) -> String {
    format!(
        "{HEAD}{}",
        function("c: bool, d: list[int], w: W[int], x: int", lines)
    )
}

/// Every kind of type by name.
const KINDS: [&str; 38] = [
    "int",
    "bool",
    "str",
    "f32",
    "char",
    "unit",
    "list",
    "dict",
    "set",
    "tuple",
    "array",
    "slice",
    "buffer",
    "option",
    "result",
    "ptr",
    "shared",
    "weak",
    "cell",
    "atomic",
    "mutex",
    "rwlock",
    "vec",
    "matrix",
    "tensor",
    "R",
    "W",
    "C",
    "K",
    "E",
    "StatsError",
    "T",
    "Device",
    "Send",
    "Numeric",
    "A",
    "V",
    "D",
];

#[test]
fn no_call_of_a_type_stops_check_or_goes_without_a_module() {
    let mut failed = Vec::new();
    let mut refused = Cases::default();
    for name in KINDS.iter().chain(&["P"]) {
        for type_arguments in ["", "[int]"] {
            for call in ["", "()", "(1)"] {
                for member in ["", ".x"] {
                    let form = format!("{name}{type_arguments}{call}{member}");
                    // A name alone is no call, and M26.2.2 holds it.
                    if call.is_empty() && member.is_empty() {
                        continue;
                    }
                    // Appendix A: in a value these two are prefixes, and a dot begins no operand.
                    if matches!(form.as_str(), "shared.x" | "weak.x") {
                        let marked = program(&format!("_ = {name}«.»x"));
                        refused.case(&form, || {
                            within(&marked, &["M1012"]);
                        });
                        continue;
                    }
                    let source = program(&format!("_ = {form}"));
                    match catch_unwind(AssertUnwindSafe(|| answer(&source))) {
                        Ok(found) if found.modules().contains("none") => {
                            failed.push(format!("{form}: listed by \"none\""));
                        }
                        Ok(_) => {}
                        Err(_) => failed.push(format!("{form}: check stopped")),
                    }
                }
            }
        }
    }
    let source = "fn f[Q: Numeric](a: Q):\n    _ = Q(1)\n    _ = Q[int](1)\n    _ = Q.x\n";
    if catch_unwind(AssertUnwindSafe(|| answer(source))).is_err() {
        failed.push("a type parameter: check stopped".to_owned());
    }
    assert!(
        failed.is_empty(),
        "{} calls failed:\n{}",
        failed.len(),
        failed.join("\n")
    );
    refused.finish();
}

#[test]
fn a_constructor_of_a_later_type_waits_for_its_module_with_type_arguments_too() {
    let mut cases = Cases::default();
    for (name, arguments, module) in [
        ("cell", "[int]", "M11"),
        ("set", "[int]", "M11"),
        ("atomic", "[int]", "M14"),
        ("mutex", "[int]", "M14"),
        ("rwlock", "[int]", "M14"),
        ("ptr", "[int]", "M7"),
        ("vec", "[f32, 4]", "M12"),
        ("matrix", "[f32, 2, 2]", "M12"),
        ("tensor", "[f32, (2,)]", "M12"),
    ] {
        for value in ["", "1", "x"] {
            for form in [
                format!("{name}({value})"),
                format!("{name}{arguments}({value})"),
            ] {
                let source = program(&format!("_ = {form}"));
                cases.case(&form, || left_to(&source, module));
            }
        }
    }
    cases.finish();
}

/// One M2021 at the marked call, whose help holds this text.
fn no_constructor(cases: &mut Cases, marked: &str, advice: &str) {
    let source = program(marked);
    cases.case(marked, || {
        let value = within(&source, &["M2021"]);
        let said = help(&value);
        assert!(
            said.iter().any(|line| line.contains(advice)),
            "no {advice:?} in {said:?}"
        );
    });
}

#[test]
fn a_buffer_is_not_called() {
    let mut cases = Cases::default();
    for marked in [
        "_ = «buffer()»",
        "_ = «buffer(1)»",
        "_ = «buffer[int]()»",
        "_ = «buffer[int](1)»",
    ] {
        no_constructor(&mut cases, marked, "Use buffer[int].filled(count, value)");
    }
    for form in ["buffer[int].filled(3, 0)", "buffer[int].uninit(3)"] {
        let source = program(&format!("_ = {form}"));
        cases.case(form, || left_to(&source, "M11"));
    }
    cases.finish();
}

#[test]
fn bool_and_str_are_types_without_a_constructor() {
    let mut cases = Cases::default();
    for (form, name) in [
        ("bool()", "bool"),
        ("bool(1)", "bool"),
        ("str()", "str"),
        ("str(1)", "str"),
        ("list()", "list"),
        ("list(1)", "list"),
        ("dict()", "dict"),
        ("tuple(1)", "tuple"),
        ("option(1)", "option"),
        ("result(1)", "result"),
        ("unit()", "unit"),
        ("slice(1)", "slice"),
    ] {
        let source = program(&format!("_ = «{form}»"));
        cases.case(form, || {
            let value = within(&source, &["M2021"]);
            assert_eq!(
                value["message"],
                format!("Cannot call {name} because it is a type without a constructor")
            );
        });
    }
    // One message, also with a member behind the call.
    for marked in ["_ = «bool(1)».x", "_ = «str(1)».x"] {
        let source = program(marked);
        cases.case(marked, || {
            within(&source, &["M2021"]);
        });
    }
    cases.finish();
}

#[test]
fn an_enum_and_an_error_type_name_a_variant() {
    let mut cases = Cases::default();
    for marked in [
        "_ = «E()»",
        "_ = «E(1)»",
        "_ = «E[int](1)»",
        "_ = «E[int]()»",
        "_ = «E(1)».x",
    ] {
        no_constructor(&mut cases, marked, "Name a variant, such as E.A");
    }
    for marked in [
        "_ = «StatsError()»",
        "_ = «StatsError(1)»",
        "_ = «StatsError[int](1)»",
    ] {
        no_constructor(&mut cases, marked, "Name a variant, such as StatsError.");
    }
    cases.finish();
}

#[test]
fn a_trait_is_not_called() {
    let mut cases = Cases::default();
    for name in ["T", "Device", "Send", "Numeric"] {
        for call in ["()", "(1)"] {
            let marked = format!("_ = «{name}{call}»");
            let advice = format!("Call a type that implements {name}.");
            no_constructor(&mut cases, &marked, &advice);
        }
    }
    cases.finish();
}

#[test]
fn a_generic_type_waits_for_generics_in_every_call() {
    let mut cases = Cases::default();
    for form in [
        "W[int](1)",
        "W[int]()",
        "W(1)",
        "W()",
        "K[int](1)",
        "K(1)",
        "V(1)",
        "V[int]()",
        "V[int](1)",
        "V.x",
        "V[int].x",
        "R[int](1)",
        "D[int](1)",
        "int[int](1)",
        "bool[int](1)",
        "str[int](1)",
    ] {
        let source = program(&format!("_ = {form}"));
        cases.case(form, || left_to(&source, "M7"));
    }
    cases.finish();
}

#[test]
fn the_arguments_of_these_calls_are_still_checked() {
    let mut cases = Cases::default();
    for form in [
        "W[int](missing)",
        "W(missing)",
        "K[int](missing)",
        "V(missing)",
        "V[int](missing)",
        "R[int](missing)",
        "D[int](missing)",
        "int[int](missing)",
        "cell[int](missing)",
        "set[int](missing)",
        "atomic[int](missing)",
        "ptr[int](missing)",
    ] {
        let source = program(&format!("_ = {form}"));
        cases.case(form, || {
            let found = answer(&source);
            assert_eq!(found.codes(), ["M2002"], "{:?}", found.messages);
        });
    }
    for form in [
        "buffer(missing)",
        "bool(missing)",
        "E(missing)",
        "StatsError(missing)",
        "T(missing)",
        "Device(missing)",
    ] {
        let source = program(&format!("_ = {form}"));
        cases.case(form, || {
            let found = answer(&source);
            assert!(found.codes().contains(&"M2002"), "{:?}", found.messages);
        });
    }
    cases.finish();
}

#[test]
fn the_functions_of_the_memory_module() {
    let mut cases = Cases::default();
    let overlaps = program("_ = memory.overlaps(d, d)");
    cases.case("memory.overlaps(d, d)", || left_to(&overlaps, "M11"));
    let value = program("h = memory.overlaps");
    cases.case("memory.overlaps", || left_to(&value, "M10"));
    for marked in [
        "_ = memory.«copy»",
        "_ = memory.«copy»(1)",
        "_ = memory.«copy»(d, d)",
        "_ = memory.«nope»",
        "_ = memory.«nope»()",
    ] {
        let source = program(marked);
        cases.case(marked, || {
            let value = within(&source, &["M2009"]);
            let said = words(&value);
            assert!(said.contains("copy") || said.contains("nope"), "{said}");
        });
    }
    cases.finish();
}

#[test]
fn an_access_to_a_generic_record_waits_for_generics() {
    let mut cases = Cases::default();
    for lines in [
        "_ = w[0]",
        "_ = w[0 to 1]",
        "w2 = W[int](1)\nw2[0] = 1",
        "for q in w:\n    pass",
        "_ = [q for q in w]",
    ] {
        let source = program(lines);
        cases.case(lines, || left_to(&source, "M7"));
    }
    let write = format!("{HEAD}{}", function("write w: W[int]", "w[0] = 1"));
    cases.case("w[0] = 1", || left_to(&write, "M7"));
    cases.finish();
}
