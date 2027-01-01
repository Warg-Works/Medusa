//! M26.12.1: a range is a value of M11, wherever it stands, and its bounds and step are checked.
//! @spec FR-3, FR-4, NFR-2
mod every;
mod semantics;
mod support;
use every::{Cases, answer, function, left_to};
use report::Source;
use semantics::FILE;

const HEAD: &str = "record R:\n    x: int\nfn g(a: str):\n    pass\n";
const PARAMS: &str = "c: bool, n: int, write d: list[int], write r: R, write m: dict[int, int]";

/// Every place where a value can stand, with `@` for the range. A range there is a value of M11.
const VALUES: [&str; 35] = [
    "z = @",
    "z: int = @",
    "z: str = @",
    "z: list[int] = @",
    "z = 1\nz = @",
    "g(@)",
    "g(a=@)",
    "_ = [@]",
    "_ = [1, @]",
    "_ = (1, @)",
    "_ = {@}",
    "_ = {@: 1}",
    "_ = {1: @}",
    "_ = (@) if c else 1",
    "_ = 1 if c else (@)",
    "_ = @ if c else panic(\"a\")",
    "z = match n:\n    case 0 => @\n    case _ => 1",
    "if @:\n    pass",
    "while @:\n    pass",
    "assert(@)",
    "_ = (@) + 1",
    "_ = 1 + (@)",
    "_ = -(@)",
    "_ = (@) == 1",
    "_ = (@) is None",
    "_ = (@).x",
    "_ = (@)[0]",
    "_ = (@)()",
    "d.append(@)",
    "r.x = @",
    "(a, b) = (1, @)",
    "a, b = 1, @",
    "_ = len(@)",
    "d[0] = @",
    "m[0] = @",
];

/// The range as it stands, and in parentheses.
const FORMS: [&str; 2] = ["0 to 3", "(0 to 3)"];

/// The value places of the file and of a declaration, outside of a body.
const OUTSIDE: [&str; 6] = [
    "M = @\n",
    "M: int = @\n",
    "fn k() -> str = @\n",
    "fn k() -> str:\n    return @\n",
    "fn k():\n    return @\n",
    "fn k(a: int = @):\n    pass\n",
];

#[test]
fn a_range_as_a_value_is_left_to_its_module() {
    let mut cases = Cases::default();
    for range in FORMS {
        for lines in VALUES {
            let lines = lines.replace('@', range);
            let source = format!("{HEAD}{}", function(PARAMS, &lines));
            cases.case(&lines, || left_to(&source, "M11"));
        }
        for outside in OUTSIDE {
            let source = format!("{HEAD}{}", outside.replace('@', range));
            cases.case(&source, || left_to(&source, "M11"));
        }
    }
    cases.finish();
}

#[test]
fn what_is_made_of_a_range_is_left_to_its_module_too() {
    let mut cases = Cases::default();
    for lines in [
        "z = 0 to 3\ns: str = z",
        "z = 0 to 3\n_ = z + 1",
        "xs = [0 to 3]\ns: str = xs[0]",
        "xs = [0 to 3]\nfor q in xs:\n    s: str = q",
        "t = (1, 0 to 3)\n(a, b) = t\ns: str = b",
        "m2 = {1: 0 to 3}\ns: str = m2[1]",
        "y = (0 to 3) if c else (0 to 4)\ns: str = y",
    ] {
        let source = format!("{HEAD}{}", function(PARAMS, lines));
        cases.case(lines, || left_to(&source, "M11"));
    }
    cases.finish();
}

/// The type at the use of `i` in a program without a message, and what it leaves open.
/// The use stands in front of `for` in a comprehension and last in a loop.
fn counter(source: &str) -> (Option<String>, usize) {
    let found = answer(source);
    assert!(
        found.messages.is_empty(),
        "{:?} in\n{source}",
        found.messages
    );
    let parsed = Source::new(FILE, source);
    let checked = check::check(&parsed, &syntax::parse(&parsed));
    let at = source
        .find("i for")
        .unwrap_or_else(|| source.rfind('i').unwrap());
    (
        checked.type_at(at as u32).map(str::to_owned),
        found.undecided.len(),
    )
}

#[test]
fn parentheses_change_nothing_in_a_loop_or_a_comprehension() {
    let mut cases = Cases::default();
    for source in [
        "fn f():\n    for i in (0 to 3):\n        _ = i\n",
        "fn f():\n    for i in ((0 to 3)):\n        _ = i\n",
        "fn f():\n    _ = [i for i in (0 to 3)]\n",
        "fn f():\n    _ = [i for i in ((0 to 3))]\n",
    ] {
        cases.case(source, || {
            assert_eq!(counter(source), (Some("i64".to_owned()), 0), "{source}");
        });
    }
    cases.finish();
}

#[test]
fn an_index_in_parentheses_is_the_same_slice() {
    let mut cases = Cases::default();
    for params in [
        "d: list[int]",
        "d: str",
        "d: array[int, 5]",
        "d: slice[int]",
        "d: tensor[f32, (5,)]",
    ] {
        for lines in ["y = d[@]\ns: bool = y", "_ = d[@]"] {
            let program = |range: &str| function(params, &lines.replace('@', range));
            let (plain, grouped) = (program("0 to 3"), program("(0 to 3)"));
            cases.case(format!("{params}: {lines}"), || {
                let (one, other) = (answer(&plain), answer(&grouped));
                assert_eq!(one.codes(), other.codes(), "{:?}", other.messages);
                assert_eq!(one.modules(), other.modules(), "{grouped}");
                assert!(!other.modules().contains("none"), "{grouped}");
            });
        }
    }
    cases.finish();
}

/// Bounds and step that a loop refuses, with its code.
const WRONG: [(&str, &str); 4] = [
    ("\"a\" to \"b\"", "M2018"),
    ("0 to 2.5", "M2018"),
    ("0 to 3 step 0", "M2018"),
    ("0 to missing", "M2002"),
];

/// Places where a wrong range gets its message, besides those of a loop.
const CHECKED: [&str; 14] = [
    "z = @",
    "z = (@)",
    "z: int = @",
    "g(@)",
    "_ = [@]",
    "_ = {1: @}",
    "if @:\n    pass",
    "assert(@)",
    "_ = (@) + 1",
    "d.append(@)",
    "r.x = @",
    "(a, b) = (1, @)",
    "for i in (@):\n    pass",
    "_ = [i for i in ((@))]",
];

#[test]
fn bounds_and_step_are_checked_in_all_places_as_in_a_loop() {
    let mut cases = Cases::default();
    for (range, code) in WRONG {
        let lines = format!("for i in {range}:\n    pass");
        let loop_of = format!("{HEAD}{}", function(PARAMS, &lines));
        cases.case(format!("the loop: {range}"), || {
            assert_eq!(answer(&loop_of).codes(), [code], "{loop_of}");
        });
        for lines in CHECKED {
            let lines = lines.replace('@', range);
            let source = format!("{HEAD}{}", function(PARAMS, &lines));
            cases.case(&lines, || {
                let found = answer(&source);
                assert_eq!(found.codes(), [code], "{:?}", found.messages);
                assert!(!found.modules().contains("none"));
            });
        }
        for outside in OUTSIDE {
            let source = format!("{HEAD}{}", outside.replace('@', range));
            cases.case(&source, || {
                assert_eq!(answer(&source).codes(), [code], "{source}");
            });
        }
    }
    cases.finish();
}

#[test]
fn the_place_of_the_message_is_the_bound_or_the_step() {
    let mut cases = Cases::default();
    for (marked, code) in [
        ("z = 0 to «2.5»", "M2018"),
        ("z = «0.5» to 3", "M2018"),
        ("z = 0 to 3 step «0»", "M2018"),
        ("g(0 to «\"a\"»)", "M2018"),
        ("_ = [0 to «missing»]", "M2002"),
    ] {
        let source = format!("{HEAD}{}", function(PARAMS, marked));
        cases.case(marked, || {
            every::within(&source, &[code]);
        });
    }
    cases.finish();
}

#[test]
fn an_open_bound_waits_for_its_evidence() {
    let mut cases = Cases::default();
    for lines in ["z = 0 to x[0]", "_ = [0 to x[0]]", "g(0 to x[0])"] {
        let right = format!(
            "{HEAD}{}",
            function("", &format!("x = []\n{lines}\nx.append(1)"))
        );
        cases.case(format!("{lines} with an int"), || left_to(&right, "M11"));
        let wrong = format!(
            "{HEAD}{}",
            function("", &format!("x = []\n{lines}\nx.append(2.5)"))
        );
        cases.case(format!("{lines} with a float"), || {
            assert_eq!(answer(&wrong).codes(), ["M2018"], "{wrong}");
        });
    }
    cases.finish();
}
