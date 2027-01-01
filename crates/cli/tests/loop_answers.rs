//! M26.17.3: what a loop gives, what it reads and a member of a function have an answer.
//! @spec FR-3, NFR-2
mod every;
mod semantics;
mod support;
use every::{Answer, Cases, answer, at_line, within, words};
use std::collections::BTreeSet;

const HEAD: &str = "enum E:\n    A\nfn gen[T](x: T) -> T = x\n";
const PARAMS: &str = "fn f(c: bool, o: int?):\n";

const VALUES: [&str; 8] = [
    "0 to 3",
    "{}",
    "None",
    "[None]",
    "E.A",
    "o.unwrap()",
    "gen(1)",
    "(1, gen(1))",
];

/// The result of a loop and of a conditional expression are read in these ways.
const USES: [&str; 4] = ["_ = v", "k: str = v", "_ = v + 1", "_ = v[0]"];

/// The codes and modules of a program. A clash of two paths and of two arms is one fault.
fn judged(found: &Answer) -> (BTreeSet<&'static str>, BTreeSet<&'static str>) {
    let codes = found
        .codes()
        .iter()
        .map(|code| if *code == "M2031" { "M2033" } else { code })
        .collect();
    (codes, found.modules())
}

fn same(cases: &mut Cases, looped: &str, chosen: &str) {
    for use_of in USES {
        let program = |lines: &str| format!("{HEAD}{PARAMS}{lines}    {use_of}\n");
        let (looped, chosen) = (program(looped), program(chosen));
        cases.case(&looped, || {
            let (looped, chosen) = (answer(&looped), answer(&chosen));
            assert!(!looped.modules().contains("none"), "{:?}", looped.undecided);
            assert_eq!(
                judged(&looped),
                judged(&chosen),
                "loop {:?}, conditional {:?}",
                looped.messages,
                chosen.messages
            );
        });
    }
}

/// A loop that has one `break` for each of these values.
fn loop_of(values: &[&str]) -> String {
    let mut source = String::from("    v = loop:\n");
    if let [first, second] = values {
        source.push_str(&format!(
            "        if c:\n            break {first}\n        break {second}\n"
        ));
    } else {
        source.push_str(&format!("        break {}\n", values[0]));
    }
    source
}

fn judged_alike(values: &[&str]) {
    let mut cases = Cases::default();
    for value in values {
        same(
            &mut cases,
            &loop_of(&[value]),
            &format!("    v = {value}\n"),
        );
        for (first, second) in [(value, value), (value, &"1"), (&"1", value)] {
            same(
                &mut cases,
                &loop_of(&[first, second]),
                &format!("    v = {first} if c else {second}\n"),
            );
        }
    }
    cases.finish();
}

#[test]
fn a_loop_gives_a_range_and_a_literal_like_a_conditional() {
    judged_alike(&VALUES[..4]);
}

#[test]
fn a_loop_gives_a_variant_a_method_and_a_generic_like_a_conditional() {
    judged_alike(&VALUES[4..]);
}

#[test]
fn a_loop_over_what_never_completes_is_never_reached() {
    let mut cases = Cases::default();
    let mut sources = Vec::new();
    for (pattern, used) in [("i", "i"), ("(i, j)", "i + j")] {
        for body in [
            format!("_ = {used}"),
            format!("_ = {used} + 1"),
            format!("k: str = {used}"),
            "_ = i.nope".to_owned(),
        ] {
            sources.push(format!(
                "fn f():\n    for {pattern} in panic(\"a\"):\n        {body}\n"
            ));
        }
        for form in [
            format!("[{used} for {pattern} in panic(\"a\")]"),
            format!("{{{used} for {pattern} in panic(\"a\")}}"),
            format!("{{{used}: 1 for {pattern} in panic(\"a\")}}"),
            format!("{{1: {used} for {pattern} in panic(\"a\")}}"),
            format!("[{used} for {pattern} in [panic(\"a\")]]"),
            format!("{{{used} for {pattern} in [panic(\"a\")]}}"),
            format!("{{1: {used} for {pattern} in [panic(\"a\")]}}"),
        ] {
            sources.push(format!("fn f():\n    _ = {form}\n"));
        }
    }
    for source in sources {
        cases.case(&source, || {
            let found = answer(&source);
            assert!(found.messages.is_empty(), "{:?}", found.messages);
            assert!(!found.modules().contains("none"), "{:?}", found.undecided);
        });
    }
    cases.finish();
}

/// The functions of the prelude (1.N2).
const PRELUDE: [&str; 50] = [
    "print",
    "assert",
    "debug_assert",
    "panic",
    "sum",
    "mean",
    "median",
    "min",
    "max",
    "variance",
    "std",
    "try_sum",
    "try_mean",
    "try_median",
    "try_min",
    "try_max",
    "try_variance",
    "try_std",
    "len",
    "byte_len",
    "numel",
    "map",
    "get",
    "parse",
    "chars",
    "bytes_of",
    "graphemes",
    "linspace",
    "broadcast_to",
    "fma",
    "ceil_div",
    "trunc_div",
    "rem",
    "is_close",
    "eq_elements",
    "drop",
    "box",
    "pin",
    "split_at_mut",
    "try_borrow_regions",
    "replace_fields",
    "project",
    "typeof",
    "sizeof",
    "alignof",
    "bitcast",
    "global_id",
    "barrier",
    "workgroup_array",
    // A local function answers the same question with its type.
    "h",
];

/// Each message by line and column of its start, and its words.
fn said(source: &str) -> Vec<(&'static str, (usize, usize), String)> {
    let found = answer(source);
    assert!(!found.modules().contains("none"), "{:?}", found.undecided);
    found
        .messages
        .into_iter()
        .map(|(code, range, words)| (code, at_line(source, range.start), words))
        .collect()
}

#[test]
fn a_call_of_a_member_of_a_function_says_what_the_member_says() {
    let mut cases = Cases::default();
    for name in PRELUDE {
        let program =
            |form: &str| format!("fn h():\n    pass\nfn f():\n    _ = {name}{form}\n    _ = 1\n");
        let alone = program(".nope");
        cases.case(&alone, || {
            let alone = said(&alone);
            assert_eq!(alone.len(), 1, "{alone:?}");
            // The Backlog holds that `std` is not yet a name without a call.
            if name != "std" {
                assert_eq!(alone[0].0, "M2009", "{alone:?}");
            }
        });
        for form in [
            ".nope()",
            ".nope(1)",
            ".nope().x",
            ".nope.x",
            ".nope[0]",
            ".nope()[0]",
            ".nope()()",
        ] {
            let source = program(form);
            cases.case(&source, || {
                assert_eq!(said(&source), said(&program(".nope")));
            });
        }
    }
    cases.finish();
}

#[test]
fn the_member_that_a_call_of_a_function_lacks_is_named() {
    let mut cases = Cases::default();
    for (name, lines) in [
        ("print", "print.«nope»()"),
        ("len", "n = len.«nope»()\nk: str = n"),
        ("sum", "_ = [sum.«nope»()]"),
    ] {
        let mut source = String::from("fn f():\n");
        for line in lines.lines() {
            source.push_str(&format!("    {line}\n"));
        }
        cases.case(&source, || {
            let value = within(&source, &["M2009"]);
            let text = words(&value);
            assert!(text.contains(name) && text.contains("nope"), "{text}");
        });
    }
    cases.finish();
}
