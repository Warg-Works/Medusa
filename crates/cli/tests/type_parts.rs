//! M26.1.1: types that mean the same are the same, however they are written.
//! @spec FR-3, NFR-2
mod every;
mod semantics;
mod support;
use every::{Cases, answer, at_line, function, left_to, within};
use semantics::{FILE, accepts};
use std::process::Command;
use support::{Folder, medusa, text};

/// Each message as its code, line and column, and words.
type Messages = Vec<(String, (usize, usize), String)>;

/// Each listed place as its line and column, and module.
type Places = Vec<((usize, usize), String)>;

/// The messages and listed places of a program, by line and column.
fn placed(source: &str) -> (Messages, Places) {
    let found = answer(source);
    let messages = found
        .messages
        .iter()
        .map(|(code, range, said)| (code.to_string(), at_line(source, range.start), said.clone()))
        .collect();
    let undecided = found
        .undecided
        .iter()
        .map(|(range, module)| (at_line(source, range.start), module.to_string()))
        .collect();
    (messages, undecided)
}

#[test]
fn an_option_of_a_union_takes_what_its_inner_type_takes() {
    let mut cases = Cases::default();
    for source in [
        function("u: int | str", "z: (int | str)? = u"),
        function("", "z: (int | str)? = 1"),
        function("", "z: (int | str)? = \"a\""),
        function("o: (int | str)?", "_ = o + 1"),
    ] {
        cases.case(&source, || left_to(&source, "M6"));
    }
    cases.finish();
}

/// One use of `x` with the parameter written as the alias and written out.
fn same_as_written(cases: &mut Cases, header: &str, alias: &str, written: &str, line: &str) {
    let program = |ty: &str| format!("{header}fn f(x: {ty}):\n    {line}\n");
    let (short, long) = (program(alias), program(written));
    cases.case(&short, || {
        assert_eq!(placed(&short), placed(&long), "{short}")
    });
}

#[test]
fn an_alias_of_a_union_stays_one_type_behind_an_option() {
    let mut cases = Cases::default();
    let header = "alias U = int | str\n";
    for line in [
        "b: bool = x",
        "z: str = x",
        "y: (int | str)? = x",
        "y: U? = x",
        "_ = x is None",
        "_ = x + 1",
    ] {
        same_as_written(&mut cases, header, "U?", "(int | str)?", line);
    }
    // The result type `int | str?` is another type than the parameter.
    let wrong = format!("{header}fn f(x: U?) -> int | str?:\n    return x\n");
    let written = format!("{header}fn f(x: (int | str)?) -> int | str?:\n    return x\n");
    cases.case(&wrong, || {
        let found = answer(&wrong);
        assert!(
            !found.messages.is_empty() || !found.undecided.is_empty(),
            "no message and no entry"
        );
        assert_eq!(placed(&wrong), placed(&written));
    });
    let right = format!("{header}fn f(x: (int | str)?) -> U?:\n    return x\n");
    cases.case(&right, || accepts(&right));
    cases.case("the spelling at x", || {
        let source = format!("{header}fn f(x: U?):\n    _ = x\n");
        let parsed = report::Source::new(FILE, source.clone());
        let checked = check::check(&parsed, &syntax::parse(&parsed));
        let at = source.rfind('x').unwrap();
        assert_eq!(checked.type_at(at as u32), Some("(i64 | str)?"));
    });
    cases.finish();
}

#[test]
fn an_alias_of_a_function_type_stays_one_type_in_a_union_and_behind_an_option() {
    let mut cases = Cases::default();
    let header = "alias F = fn(int) -> int\n";
    for line in ["b: bool = x", "_ = x is None", "_ = x(1)"] {
        same_as_written(&mut cases, header, "F?", "(fn(int) -> int)?", line);
        same_as_written(
            &mut cases,
            header,
            "F | str",
            "(fn(int) -> int) | str",
            line,
        );
    }
    // Read as `fn(int) -> int?`, the option would be a function that returns an option.
    let wrong = format!("{header}fn f(x: F?) -> fn(int) -> int?:\n    return x\n");
    let written = format!("{header}fn f(x: (fn(int) -> int)?) -> fn(int) -> int?:\n    return x\n");
    cases.case(&wrong, || assert_eq!(placed(&wrong), placed(&written)));
    cases.finish();
}

#[test]
fn parentheses_that_change_nothing_do_not_count() {
    let mut cases = Cases::default();
    for source in [
        function("x: (int), y: ((int | str))", "a: int = x\nb: int | str = y"),
        function("x: list[(int)]", "a: list[int] = x"),
        function("x: int | (str)", "a: (int) | str = x"),
        function("x: (int | str)?", "a: ((int | str))? = x"),
    ] {
        cases.case(&source, || accepts(&source));
    }
    cases.finish();
}

#[test]
fn unions_with_other_members_or_another_order_are_left_to_aggregates() {
    let mut cases = Cases::default();
    for source in [
        function("u: int | str", "z: str | int = u"),
        function("u: int | str", "z: int | str | bool = u"),
        format!(
            "fn g(a: str | int):\n    pass\n{}",
            function("u: int | str", "g(u)")
        ),
        "fn f(u: int | str) -> str | int:\n    return u\n".into(),
    ] {
        cases.case(&source, || left_to(&source, "M6"));
    }
    cases.finish();
}

#[test]
fn a_generic_alias_with_arguments_waits_for_generics_wherever_it_meets_another_type() {
    let head =
        "alias Vec[T] = list[T]\nfn g(p: list[int]):\n    pass\nfn h(p: Vec[int]):\n    pass\n";
    let mut cases = Cases::default();
    for lines in [
        "x: list[int] = a",
        "y: Vec[int] = d",
        "y: Vec[int] = [1]",
        "g(a)",
        "h(d)",
        "_ = [a, d]",
        "_ = a == d",
        "_ = d if c else a",
    ] {
        let source = format!(
            "{head}{}",
            function("c: bool, a: Vec[int], d: list[int]", lines)
        );
        cases.case(lines, || left_to(&source, "M7"));
    }
    for source in [
        "alias Vec[T] = list[T]\nfn f(a: Vec[int]) -> list[int]:\n    return a\n",
        "alias Vec[T] = list[T]\nfn f(d: list[int]) -> Vec[int]:\n    return d\n",
    ] {
        cases.case(source, || left_to(source, "M7"));
    }
    cases.finish();
}

#[test]
fn two_options_are_compared_by_what_they_hold() {
    let small = "type Small: int:\n    where value < 10\n";
    left_to(&format!("{small}fn f(x: Small?):\n    y: int? = x\n"), "M6");
    within(
        &format!("{small}fn f(x: Small?):\n    «y»: str? = x\n"),
        &["M2030"],
    );
}

#[test]
fn a_component_without_the_trait_is_refused_for_a_dyn_parameter() {
    within(
        "trait T:\n    fn go() -> int\ncomponent C:\n    n: int\nfn g(t: dyn T):\n    pass\nfn f(c: C):\n    g(«c»)\n",
        &["M2025"],
    );
}

#[test]
fn a_binary_operator_of_a_file_does_not_give_the_unary_one() {
    within(
        "record R:\n    x: int\n@operator(\"-\")\nfn sub(a: R, b: R) -> R = a\nfn f(v: R):\n    _ = «-v»\n",
        &["M2014"],
    );
}

#[test]
fn the_parts_of_a_large_alias_keep_their_type() {
    let mut header = String::from("alias A0 = int\n");
    for level in 1..=7 {
        let below = level - 1;
        header.push_str(&format!("alias A{level} = tuple[A{below}, A{below}]\n"));
    }
    header.push_str("fn g(p: A6, q: A6):\n    pass\n");
    let mut cases = Cases::default();
    // Written out, A6 has under 1,024 bytes and A7 has more.
    for (whole, part) in [("A6", "A5"), ("A7", "A6")] {
        let read = |lines: &str| {
            let params = format!("x: {whole}");
            format!(
                "{header}{}",
                function(&params, &format!("a, b = x\n{lines}"))
            )
        };
        let right = format!("first: {part} = a\nsecond: {part} = b");
        let right = if part == "A6" {
            format!("{right}\ng(a, b)")
        } else {
            right
        };
        let right = read(&right);
        cases.case(format!("the parts of {whole} are {part}"), || {
            let found = answer(&right);
            assert!(
                found.messages.is_empty() && found.undecided.is_empty(),
                "{:?} {:?}",
                found.messages,
                found.undecided
            );
        });
        for name in ["a", "b"] {
            // A part of unknown type would fit here too.
            let wrong = read(&format!("«wrong: int = {name}»"));
            cases.case(format!("{name} of {whole} is no int"), || {
                within(&wrong, &["M2030"]);
            });
        }
    }
    cases.finish();
}

#[test]
fn doubling_aliases_used_many_times_need_little_memory() {
    let mut source = String::from("alias A0 = int\n");
    for level in 1..=18 {
        let below = level - 1;
        source.push_str(&format!("alias A{level} = tuple[A{below}, A{below}]\n"));
    }
    for name in 0..2000 {
        source.push_str(&format!("fn f{name}(p: A18):\n    pass\n"));
    }
    let folder = Folder::new();
    std::fs::write(folder.path().join(FILE), &source).unwrap();
    // 1 GB of memory, in kilobytes as the shell counts it.
    let output = Command::new("sh")
        .args([
            "-c",
            "ulimit -v 1048576; exec timeout 120 \"$0\" check \"$1\"",
        ])
        .arg(medusa())
        .arg(FILE)
        .current_dir(folder.path())
        .output()
        .unwrap();
    let errors = text(&output.stderr);
    let start: String = errors.chars().take(400).collect();
    assert_eq!(output.status.code(), Some(0), "{start}");
}
