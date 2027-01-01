//! M26.2.2: the name of a type or a module is no value, and a function or constant is no type.
//! @spec FR-3, NFR-2
mod every;
mod findings;
mod semantics;
mod support;
use every::{Cases, answer, function, help, within};
use findings::at;
use semantics::{accepts, rejects};
use std::path::Path;

const HEAD: &str = "record R:\n    x: int\nenum E:\n    A\ntype D = int\ntype P: int:\n    where value > 0\ncomponent C:\n    n: int\ntrait T:\n    fn go() -> int\nalias A = int\nfn g(x: int):\n    pass\n";

fn program(lines: &str) -> String {
    format!(
        "{HEAD}{}",
        function("c: bool, n: int, o: int?, d: list[int]", lines)
    )
}

/// One M2035 that names the marked type.
fn no_value(cases: &mut Cases, marked: &str, name: &str, kind: &str) {
    cases.case(marked, || {
        let value = rejects(marked, "M2035", &[]);
        assert_eq!(value["message"], format!("{name} is a {kind}, not a value"));
    });
}

#[test]
fn a_type_of_every_kind_is_no_value() {
    let mut cases = Cases::default();
    for name in ["R", "E", "D", "P", "C", "T", "A", "int", "str", "list"] {
        no_value(&mut cases, &program(&format!("h = «{name}»")), name, "type");
    }
    cases.finish();
}

#[test]
fn wherever_a_value_is_needed() {
    let mut cases = Cases::default();
    for lines in [
        "g(«R»)",
        "d[0] = «R»",
        "_ = [«R»]",
        "_ = «R» if c else 1",
        "_ = 1 if c else «R»",
        "y = match n:\n    case 0 => «R»\n    case _ => 1",
        "if «R»:\n    pass",
        "while «R»:\n    pass",
        "for q in «R»:\n    pass",
        "match «R»:\n    case _:\n        pass",
        "_ = «R» == 1",
        "_ = «R» + 1",
        "_ = -«R»",
        "_ = not «R»",
        "_ = «R»[0]",
        "_ = {«R»: 1}",
        "_ = («R»)",
        "(a, b) = («R», 1)",
        "n2: int = «R»",
        "assert(«R»)",
        "_ = o is «R»",
        "x = []\nx.append(«R»)",
    ] {
        no_value(&mut cases, &program(lines), "R", "type");
    }
    no_value(&mut cases, &program("_ = len(«int»)"), "int", "type");
    for source in [
        "fn f() -> int:\n    return «int»\n",
        "fn f():\n    return «int»\n",
    ] {
        no_value(&mut cases, source, "int", "type");
    }
    cases.finish();
}

#[test]
fn with_parentheses_arguments_or_a_suffix_there_is_one_message() {
    let mut cases = Cases::default();
    for lines in [
        "h = «list»[int]",
        "h = «R» | int",
        "h = «int»?",
        "h = («int»)",
    ] {
        let marked = program(lines);
        cases.case(lines, || {
            let example = semantics::Example::new(&marked);
            let found = answer(&example.source);
            assert_eq!(found.codes(), ["M2035"]);
            let (_, place, said) = &found.messages[0];
            assert_eq!(place.start, example.primary[0].start, "{said}");
            assert!(said.ends_with("is a type, not a value"), "{said}");
        });
    }
    cases.finish();
}

#[test]
fn the_help_says_how_to_make_a_value() {
    for (name, expected) in [
        ("R", "Call it to make one, such as R("),
        ("E", "Name a variant, such as E.A"),
    ] {
        let value = rejects(&program(&format!("h = «{name}»")), "M2035", &[]);
        assert!(
            help(&value).iter().any(|line| line.contains(expected)),
            "{value}"
        );
    }
}

#[test]
fn a_module_and_a_policy_are_no_values() {
    let mut cases = Cases::default();
    for name in ["checked", "wrapping", "saturating", "memory"] {
        no_value(
            &mut cases,
            &program(&format!("h = «{name}»")),
            name,
            "module",
        );
        no_value(
            &mut cases,
            &program(&format!("g(«{name}»)")),
            name,
            "module",
        );
    }
    no_value(
        &mut cases,
        "import std.math\nfn f():\n    h = «math»\n",
        "math",
        "module",
    );
    cases.finish();
}

#[test]
fn nothing_that_uses_the_result_reports_it_again() {
    let mut cases = Cases::default();
    for lines in [
        "_ = h.x",
        "_ = h(1)",
        "_ = h[0]",
        "_ = h + 1",
        "s: str = h",
        "g(h)",
        "if h:\n    pass",
        "for q in h:\n    pass",
        "h = 1",
    ] {
        let marked = program(&format!("h = «R»\n{lines}"));
        cases.case(lines, || {
            rejects(&marked, "M2035", &[]);
        });
    }
    cases.finish();
}

#[test]
fn where_a_type_may_stand_there_is_no_message() {
    let mut cases = Cases::default();
    for lines in [
        "_ = R(1)",
        "_ = E.A",
        "_ = int.max",
        "_ = sizeof(int)",
        "_ = alignof(R)",
        "_ = tensor.zeros[f32]((2,))",
        "x: list[int] = []",
        "y: R = R(1)",
        "int = 1\n_ = int",
        "checked = 1\n_ = checked",
    ] {
        let source = program(lines);
        cases.case(lines, || {
            assert_eq!(answer(&source).codes(), [""; 0], "{source}");
        });
    }
    let shadowed = "fn f(str: int):\n    _ = str + 1\n";
    cases.case(shadowed, || accepts(shadowed));
    let dimension = "N = 3\nfn f(a: array[int, N]):\n    pass\n";
    cases.case(dimension, || accepts(dimension));
    cases.finish();
}

/// One M2036 at the marked name, with the declaration on line 1 as the related place.
fn no_type(cases: &mut Cases, marked: &str, said: &str) {
    cases.case(marked, || {
        let found = at(marked, &["M2036"]);
        let value = &found[0].value;
        assert_eq!(value["message"], said);
        let related = value["related"].as_array().unwrap();
        assert_eq!(related.len(), 1, "{value}");
        assert_eq!(related[0]["label"], "Declared here");
        assert_eq!(related[0]["span"]["start"]["line"], 1, "{value}");
    });
}

#[test]
fn a_function_or_a_constant_is_no_type() {
    let mut cases = Cases::default();
    let function = "fn f(a: int):\n    pass\n";
    let constant = "N = 3\n";
    for (head, name, kind) in [(function, "f", "function"), (constant, "N", "constant")] {
        let said = format!("{name} is a {kind}, not a type");
        for marked in [
            format!("{head}fn h(y: «{name}»):\n    pass\n"),
            format!("{head}fn h(y: list[«{name}»]):\n    pass\n"),
            format!("{head}alias B = «{name}»\n"),
        ] {
            no_type(&mut cases, &marked, &said);
        }
    }
    cases.finish();
}

#[test]
fn the_new_codes_are_in_the_catalog() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../report/codes.toml");
    let catalog = std::fs::read_to_string(path).unwrap();
    for (code, ending) in [("M2035", "not a value\""), ("M2036", "not a type\"")] {
        let entry = catalog
            .split(&format!("[{code}]\n"))
            .nth(1)
            .unwrap_or_else(|| panic!("{code} is not listed"));
        let entry = entry.split("\n[").next().unwrap();
        assert!(entry.contains("meaning = \""), "{entry}");
        assert!(
            entry
                .lines()
                .any(|line| line.starts_with("example = \"") && line.ends_with(ending)),
            "{entry}"
        );
    }
}

#[test]
fn the_message_for_a_module_is_the_same_as_text_and_json() {
    within(&program("h = «checked»"), &["M2035"]);
}
