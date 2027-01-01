//! M26.2.3: every form has a type, a message or a module that types it later.
//! @spec FR-3, FR-54, NFR-2
mod every;
mod semantics;
mod support;
use every::{Cases, answer, function, help, within, words};
use report::Source;
use semantics::{Example, FILE};
use std::panic::{AssertUnwindSafe, catch_unwind};

const TABLE_HEAD: &str = r#"record R:
    x: int
record S:
    y: int
@operator("+")
fn radd(a: S, b: S) -> S = a
@operator("[]")
fn rget(a: S, i: int) -> int = i
type D = int
type Pos: int:
    where value > 0
type Nm: str:
    where True
enum E:
    A
trait Tr:
    fn go() -> int
trait Num2:
    fn zz() -> int
component C implements Tr:
    n: int
component It:
    n: int
    write fn next() -> int? = None
fn g(x: int) -> int = x
"#;

const TYPES: [&str; 35] = [
    "int?",
    "str?",
    "list[int]?",
    "int | str",
    "Pos",
    "Nm",
    "E",
    "R",
    "S",
    "D",
    "C",
    "It",
    "dyn Tr",
    "tensor[f32, (2,)]",
    "vec[f32, 4]",
    "matrix[f32, 2, 2]",
    "ptr[int]",
    "shared[int]",
    "weak[int]",
    "cell[int]",
    "atomic[int]",
    "mutex[int]",
    "T",
    "result[int, str]",
    "bool",
    "char",
    "unit",
    "str",
    "tuple[int, str]",
    "list[int]",
    "float",
    "fn(int) -> int",
    "option[int]",
    "set[int]",
    "dict[str, int]",
];

/// The uses of a value `v`.
const OPERATIONS: [&str; 33] = [
    "v + v",
    "v + 1",
    "1 + v",
    "v @ v",
    "v << 1",
    "-v",
    "~v",
    "not v",
    "v and c",
    "v == v",
    "v < v",
    "v == 1",
    "v is None",
    "1 if v else 2",
    "v(1)",
    "v[0]",
    "v.nope",
    "v.copy()",
    "f32(v)",
    "len(v)",
    "min(v, v)",
    "max(v)",
    "sum(v)",
    "v in [1]",
    "1 in v",
    "[q for q in v]",
    "[v, 1]",
    "g(v)",
    "v if c else 1",
    "byte_len(v)",
    "v ?? 1",
    "v.n",
    "v.append(1)",
];

#[test]
fn no_type_and_use_stops_check_or_goes_without_an_answer() {
    let mut failed = Vec::new();
    for ty in TYPES {
        for operation in OPERATIONS {
            let used = operation.replace('v', "v_");
            let used = used.replace("v_ary", "vary");
            let source =
                format!("{TABLE_HEAD}fn f[T: Num2](c: bool, v_: {ty}, zt: T):\n    _ = {used}\n");
            let parsed = Source::new(FILE, source.clone());
            let tree = syntax::parse(&parsed);
            assert!(tree.diagnostics.is_empty(), "invalid fixture: {source}");
            let outcome = catch_unwind(AssertUnwindSafe(|| {
                let checked = check::check(&parsed, &tree);
                checked
                    .undecided()
                    .iter()
                    .any(|place| place.module == "none")
            }));
            match outcome {
                Ok(false) => {}
                Ok(true) => failed.push(format!("{ty} :: {operation}: listed by \"none\"")),
                Err(_) => failed.push(format!("{ty} :: {operation}: check stopped")),
            }
        }
    }
    assert!(
        failed.is_empty(),
        "{} cells failed:\n{}",
        failed.len(),
        failed.join("\n")
    );
}

const FORM_HEAD: &str = r#"record R:
    a: int
record P:
    a: int
record Q inherit P:
    b: int
enum En:
    A
component K:
    n: int
record W[T]:
    v: T
    n: int
component G[T]:
    v: T
    fn get() -> int = 1
fn sink[T](v: T):
    pass
"#;

const PARAMS: &str = "c: bool, n: int, s: str, w: W[int], wg: G[int], e: En, r: result[int, str], t: tuple[int, str], st: set[int], dc: dict[str, int], d: list[int], ls: list[str], lb: list[bool], lr: list[R], lt: list[tuple[int, int]], ll: list[list[int]], sl: slice[str], ar: array[str, 2], rec: R, cmp: K, q: Q";

/// What a form gives.
#[derive(Clone, Copy)]
enum Gives {
    /// No message, and a place of the form is left to this module.
    Later(&'static str),
    /// One message with this code at the form.
    Code(&'static str),
    /// No message and no module: its code is never reached.
    Never,
}

/// The program with the «form» as the value of a statement, as an item, as an arm and
/// as an argument.
fn variants(before: &str, form: &str, after: &str) -> Vec<String> {
    [
        "_ = @",
        "_ = [@]",
        "_ = @ if c else panic(\"a\")",
        "sink(@)",
    ]
    .iter()
    .map(|shape| {
        let line = shape.replace('@', &format!("«{form}»"));
        let lines = [before, &line, after]
            .iter()
            .filter(|part| !part.is_empty())
            .copied()
            .collect::<Vec<_>>()
            .join("\n");
        format!("{FORM_HEAD}{}", function(PARAMS, &lines))
    })
    .collect()
}

fn gives(marked: &str, expected: Gives) {
    let example = Example::new(marked);
    let mark = example.primary[0].clone();
    let found = answer(&example.source);
    let inside = |start: usize, end: usize| mark.start <= start && end <= mark.end;
    assert!(
        !found.modules().contains("none"),
        "listed by none: {:?}",
        found.undecided
    );
    match expected {
        Gives::Later(module) => {
            assert_eq!(found.codes(), [""; 0], "{:?}", found.messages);
            assert!(
                found
                    .undecided
                    .iter()
                    .any(|(range, name)| *name == module && inside(range.start, range.end)),
                "not left to {module}: {:?}",
                found.undecided
            );
        }
        Gives::Code(code) => {
            assert_eq!(found.codes(), [code], "{:?}", found.messages);
            let place = &found.messages[0].1;
            assert!(
                inside(place.start, place.end),
                "the message is outside of the form: {:?}",
                &example.source[place.clone()]
            );
        }
        Gives::Never => {
            assert_eq!(found.codes(), [""; 0], "{:?}", found.messages);
        }
    }
}

fn each(cases: &mut Cases, before: &str, after: &str, forms: &[(&str, Gives)]) {
    for (form, expected) in forms {
        for source in variants(before, form, after) {
            let line = source
                .lines()
                .filter(|line| line.contains('«'))
                .collect::<String>();
            cases.case(format!("{form}: {line}"), || gives(&source, *expected));
        }
    }
}

use Gives::{Code, Later, Never};

#[test]
fn a_part_of_a_generic_type_waits_for_generics() {
    let mut cases = Cases::default();
    each(
        &mut cases,
        "",
        "",
        &[
            ("w.v", Later("M7")),
            ("w.n", Later("M7")),
            ("w.v[0]", Later("M7")),
            ("wg.v", Later("M7")),
            ("wg.get()", Later("M7")),
        ],
    );
    for statement in ["w.v = 1", "w.v.append(1)"] {
        let source = format!("{FORM_HEAD}{}", function(PARAMS, &format!("«{statement}»")));
        cases.case(statement, || gives(&source, Later("M7")));
    }
    cases.finish();
}

#[test]
fn a_constructor_of_a_later_type_waits_for_its_module() {
    let mut cases = Cases::default();
    each(
        &mut cases,
        "",
        "",
        &[
            ("set()", Later("M11")),
            ("cell(1)", Later("M11")),
            ("atomic(1)", Later("M14")),
            ("mutex(1)", Later("M14")),
            ("rwlock(1)", Later("M14")),
            ("ptr(1)", Later("M7")),
            ("vec(1)", Later("M12")),
            ("matrix(1)", Later("M12")),
            ("tensor(1)", Later("M12")),
        ],
    );
    cases.finish();
}

#[test]
fn a_type_without_a_constructor_is_not_called() {
    let mut cases = Cases::default();
    each(
        &mut cases,
        "",
        "",
        &[
            ("list()", Code("M2021")),
            ("list[int]()", Code("M2021")),
            ("dict()", Code("M2021")),
            ("tuple(1)", Code("M2021")),
            ("bytes()", Code("M2021")),
            ("array[int, 3]()", Code("M2021")),
            ("slice(1)", Code("M2021")),
            ("option(1)", Code("M2021")),
            ("result(1)", Code("M2021")),
            ("unit()", Code("M2021")),
        ],
    );
    for (form, name, literal) in [
        ("list()", "list", "[]"),
        ("list[int]()", "list", "[]"),
        ("dict()", "dict", "{}"),
    ] {
        let source = format!("{FORM_HEAD}{}", function(PARAMS, &format!("_ = «{form}»")));
        cases.case(format!("the words for {form}"), || {
            let value = within(&source, &["M2021"]);
            let said = words(&value);
            assert!(said.contains(&format!("Cannot call {name}")), "{said}");
            assert!(said.contains("type without a constructor"), "{said}");
            assert!(
                help(&value)
                    .iter()
                    .any(|line| line.starts_with("Write ") && line.contains(literal)),
                "{said}"
            );
        });
    }
    let source = format!("{FORM_HEAD}{}", function(PARAMS, "_ = «list()»"));
    cases.case("the help for an empty list", || {
        let value = within(&source, &["M2021"]);
        assert_eq!(help(&value), ["Write [] for an empty list"]);
    });
    cases.finish();
}

#[test]
fn a_function_of_the_library_with_type_arguments() {
    let mut cases = Cases::default();
    each(
        &mut cases,
        "",
        "",
        &[
            ("parse[int](\"1\")", Later("M8")),
            ("bitcast[u32](1.0)", Later("M6")),
            ("project[P](q)", Later("M6")),
            ("sizeof[int]()", Code("M2024")),
            ("alignof[R]()", Code("M2024")),
        ],
    );
    cases.finish();
}

#[test]
fn a_reduction_of_items_without_a_number_or_an_order_is_refused() {
    let mut cases = Cases::default();
    each(
        &mut cases,
        "",
        "",
        &[
            ("sum(ls)", Code("M2025")),
            ("sum(lb)", Code("M2025")),
            ("sum(lr)", Code("M2025")),
            ("sum(lt)", Code("M2025")),
            ("sum(ll)", Code("M2025")),
            ("sum(sl)", Code("M2025")),
            ("sum(ar)", Code("M2025")),
            ("sum(x for x in ls)", Code("M2025")),
            ("min(lb)", Code("M2025")),
            ("max(lb)", Code("M2025")),
            ("min(lr)", Code("M2025")),
            ("max(lr)", Code("M2025")),
            ("sum(st)", Later("M8")),
            ("min(st)", Later("M8")),
            ("max(st)", Later("M8")),
            ("sum(t)", Code("M2025")),
            ("min(t)", Code("M2025")),
            ("sum(dc)", Code("M2025")),
            ("max(dc)", Code("M2025")),
        ],
    );
    cases.finish();
}

#[test]
fn a_member_an_index_and_a_loop_that_the_value_does_not_have() {
    let mut cases = Cases::default();
    each(
        &mut cases,
        "",
        "",
        &[
            ("e.nope", Code("M2009")),
            ("e.copy()", Later("M6")),
            ("rec.copy()", Later("M6")),
            ("cmp.copy()", Later("M6")),
            ("r[0]", Code("M2018")),
            ("[x for x in r]", Code("M2018")),
            ("[x for x in t]", Code("M2018")),
            ("d ?? d", Code("M2014")),
            ("n ?? n", Code("M2014")),
            ("n ?? 1", Code("M2014")),
            ("len[0]", Code("M2018")),
            ("len.x", Code("M2009")),
            ("checked.add", Later("M10")),
            ("str.join", Later("M10")),
            ("StatsError.Empty", Later("M6")),
            ("ArithmeticError.Overflow", Later("M6")),
            ("ConversionError.OutOfRange", Later("M6")),
            ("BorrowError.Overlap", Later("M6")),
            ("DeviceError.TargetUnavailable", Later("M6")),
        ],
    );
    for (statement, expected) in [
        ("for x in «r»:\n    pass", Code("M2018")),
        ("for x in «t»:\n    pass", Code("M2018")),
    ] {
        let source = format!("{FORM_HEAD}{}", function(PARAMS, statement));
        cases.case(statement, || gives(&source, expected));
    }
    cases.finish();
}

#[test]
fn a_name_of_what_never_completes_or_of_a_range() {
    let mut cases = Cases::default();
    for first in ["v = panic(\"a\")", "v = loop:\n    pass"] {
        each(
            &mut cases,
            first,
            "",
            &[("v", Never), ("v + 1", Never), ("v.nope", Never)],
        );
        let source = format!(
            "{FORM_HEAD}{}",
            function(PARAMS, &format!("{first}\n«s2»: str = v"))
        );
        cases.case(format!("{first}; s2: str = v"), || gives(&source, Never));
    }
    each(&mut cases, "v = 0 to 3", "", &[("v", Later("M11"))]);
    cases.finish();
}

#[test]
fn an_open_value_gets_the_same_answers() {
    let mut cases = Cases::default();
    for (evidence, form, expected) in [
        ("x.append(\"a\")", "sum(x)", Code("M2025")),
        ("x.append(R(1))", "min(x)", Code("M2025")),
        ("x.append({1})", "sum(x[0])", Later("M8")),
        ("x.append((1, 2))", "sum(x[0])", Code("M2025")),
        ("x.append(1)", "x[0] ?? x[0]", Code("M2014")),
        ("x.append(1)", "x[0] ?? 1", Code("M2014")),
        ("x.append(e)", "x[0].nope", Code("M2009")),
        ("x.append(e)", "x[0].copy()", Later("M6")),
        ("x.append(rec)", "x[0].copy()", Later("M6")),
        ("x.append(r)", "x[0][0]", Code("M2018")),
        ("x.append((1, 2))", "[y for y in x[0]]", Code("M2018")),
        ("x.append(w)", "x[0].v", Later("M7")),
        ("x.append(w)", "x[0].n", Later("M7")),
        ("x.append(1)", "x[0].x", Code("M2009")),
    ] {
        each(&mut cases, "x = []", evidence, &[(form, expected)]);
    }
    cases.finish();
}

#[test]
fn the_type_of_a_parameter_is_no_operation() {
    let text = "fn id[T](x: T) -> T = x\n";
    let source = Source::new(FILE, text);
    let checked = check::check(&source, &syntax::parse(&source));
    assert!(checked.diagnostics.is_empty());
    assert!(checked.undecided().is_empty());
    for operation in checked.operations() {
        let part = &text[operation.range.start as usize..operation.range.end as usize];
        assert!(
            operation.ty.is_some(),
            "no type for {} of {part:?}",
            operation.kind
        );
        assert_ne!(part, "T", "a type parameter as {}", operation.kind);
    }
}
