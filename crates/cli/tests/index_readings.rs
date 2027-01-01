//! M26.7.2: what stands in the brackets is read by what stands before them.
//! @spec FR-1, FR-3, NFR-2
mod every;
mod semantics;
mod support;
use every::{Cases, answer, function, within};
use report::Source;
use semantics::FILE;

const HEAD: &str = "record G[T]:\n    x: int\ntrait T:\n    fn go() -> int\n";

/// The codes, the listed modules and the type at the parameter `p`.
fn read(source: &str) -> (Vec<&'static str>, Vec<&'static str>, Option<String>) {
    let found = answer(source);
    let modules = found.modules().into_iter().collect();
    let parsed = Source::new(FILE, source);
    let checked = check::check(&parsed, &syntax::parse(&parsed));
    let at = source.rfind("_ = p").map(|at| at + "_ = ".len());
    let ty = at.and_then(|at| checked.type_at(at as u32).map(str::to_owned));
    (found.codes(), modules, ty)
}

#[test]
fn an_access_in_parentheses_behind_a_generic_type_means_the_same() {
    let mut cases = Cases::default();
    for (grouped, plain) in [
        ("slice[write (int)]", "slice[write int]"),
        ("slice[write(int)]", "slice[write int]"),
        ("G[write (int)]", "G[write int]"),
        ("slice[write (int)?]", "slice[write int?]"),
        ("slice[write (int) | str]", "slice[write int | str]"),
        ("slice[write (dyn T)]", "slice[write dyn T]"),
        ("G[write(dyn T)?]", "G[write dyn T?]"),
    ] {
        let program = |ty: &str| format!("{HEAD}fn f(p: {ty}):\n    _ = p\n");
        let (one, other) = (program(grouped), program(plain));
        cases.case(grouped, || {
            assert_eq!(read(&one), read(&other), "{one}");
            assert!(!answer(&one).codes().contains(&"M2002"), "{one}");
        });
    }
    let alias = format!("{HEAD}alias A = G[write (int)]\n");
    cases.case(&alias, || assert_eq!(answer(&alias).codes(), [""; 0]));
    cases.finish();
}

const WRITE: &str = "fn write(a: list[int]) -> int = 0\nfn other(a: list[int]) -> int = 0\n";

#[test]
fn behind_a_value_write_is_a_call() {
    let mut cases = Cases::default();
    for argument in [
        "shared [1]",
        "weak [1]",
        "shared [1] if True else shared [2]",
    ] {
        let program = |name: &str| {
            format!(
                "{WRITE}{}",
                function("t: list[int]", &format!("x = t[{name}({argument})]"))
            )
        };
        let (call, like) = (program("write"), program("other"));
        cases.case(&call, || {
            let (first, second) = (answer(&call), answer(&like));
            assert_eq!(first.codes(), second.codes(), "{call}");
            assert_eq!(first.modules(), second.modules(), "{call}");
            assert!(!first.modules().contains("none"), "{call}");
        });
    }
    let source = format!(
        "{WRITE}{}",
        function("t: list[int]", "x: int = t[write([1])]")
    );
    cases.case(&source, || {
        assert_eq!(answer(&source).codes(), [""; 0], "{source}");
    });
    cases.finish();
}

#[test]
fn a_type_behind_a_value_is_no_value() {
    let mut cases = Cases::default();
    for marked in [
        "_ = t[«shared»]",
        "_ = t[«weak»]",
        "_ = t[«shared?»]",
        "_ = t[«shared | int»]",
        "_ = t[«shared[1]»]",
        "_ = t[«int»]",
        "_ = t[«weak[1]»]",
    ] {
        let source = function("t: list[int]", marked);
        cases.case(marked, || {
            let value = within(&source, &["M2035"]);
            let said = value["message"].as_str().unwrap();
            assert!(said.ends_with("is a type, not a value"), "{said}");
        });
    }
    cases.finish();
}
