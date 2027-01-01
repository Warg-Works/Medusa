//! M26.18.1: a generic record, enum or component is refused where a plain one is.
//! @spec FR-3, NFR-2
mod every;
mod semantics;
mod support;
use every::{Cases, answer, at_line, left_to};
use semantics::{FILE, observe, save};
use support::Folder;

const HEAD: &str = "record R:
    x: int
record W[T]:
    x: T
enum E:
    A
enum Opt[T]:
    Got(x: T)
    Empty
component C:
    n: int
component K[T]:
    v: T
record Q:
    y: int
enum F:
    B
record H:
    y: int
record Y[T]:
    y: T
type D = int
type Pos: int:
    where value > 0
fn gi(a: int) -> int = a
fn gs(a: str) -> str = a
fn gt(a: tuple[int, str]):
    pass
fn gf(a: fn(int) -> int):
    pass
fn gq(a: Q):
    pass
fn gl(a: list[int]):
    pass
";

/// The plain type and the generic one that has to be refused like it.
const PAIRS: [(&str, &str); 3] = [("R", "W[int]"), ("E", "Opt[int]"), ("C", "K[int]")];

const PARAMS: &str =
    "c: bool, n: int, s: str, t: tuple[int, str], h: fn(int) -> int, q: Q, xs: list[int], hh: H";

/// `int` and `i64` are one type, and a message may print either.
fn plain_words(words: &str) -> String {
    words.replace("i64", "int")
}

/// Each message by line, column and words, with the generic type named as the plain one.
type Said = Vec<(&'static str, (usize, usize), String)>;

fn said(source: &str, generic: &str, plain: &str) -> Said {
    let folder = Folder::new();
    save(&folder, source);
    let found = answer(source);
    assert!(!found.modules().contains("none"), "{:?}", found.undecided);
    if found.messages.is_empty() {
        return Vec::new();
    }
    let (_, values) = observe(&folder, &["check", FILE], found.messages.len(), 0);
    let mut said: Said = values
        .iter()
        .zip(&found.messages)
        .map(|(value, (code, range, _))| {
            let mut words = value["message"].as_str().unwrap().to_owned();
            words.push('\n');
            words.push_str(value["cause"].as_str().unwrap_or_default());
            for item in value["help"].as_array().unwrap() {
                words.push('\n');
                words.push_str(item["message"].as_str().unwrap());
            }
            (
                *code,
                at_line(source, range.start),
                plain_words(&words).replace(&plain_words(generic), plain),
            )
        })
        .collect();
    said.sort();
    said
}

/// Each use of `v` gives the same messages for the generic type as for the plain one.
fn alike(uses: &[&str], result: &str) {
    let mut cases = Cases::default();
    for (plain, generic) in PAIRS {
        for lines in uses {
            let program = |ty: &str| {
                let mut source = format!("{HEAD}fn f(v: {ty}, {PARAMS}){result}:\n");
                for line in lines.lines() {
                    source.push_str(&format!("    {line}\n"));
                }
                source
            };
            let name = format!("{generic} as {plain}: {lines}");
            cases.case(&name, || {
                let expected = said(&program(plain), generic, plain);
                let found = said(&program(generic), generic, plain);
                assert_eq!(found, expected, "{}", program(generic));
            });
        }
    }
    cases.finish();
}

#[test]
fn for_a_number_a_text_a_tuple_a_function_or_another_record() {
    let mut uses = Vec::new();
    for (ty, value, take) in [
        ("int", "n", "gi"),
        ("str", "s", "gs"),
        ("tuple[int, str]", "t", "gt"),
        ("fn(int) -> int", "h", "gf"),
        ("Q", "q", "gq"),
    ] {
        uses.extend([
            format!("x: {ty} = v"),
            format!("x = {value}\nx = v"),
            format!("{take}(v)"),
            format!("xs_ = [{value}, v]"),
            format!("xs_ = [v, {value}]"),
            format!("xs_: list[{ty}] = [v]"),
            format!("xs_: list[{ty}] = []\nxs_.append(v)"),
            format!("d: dict[str, {ty}] = {{}}\nd[\"a\"] = v"),
            format!("x = v if c else {value}"),
            format!("x = {value} if c else v"),
            format!("x: {ty} = v if c else {value}"),
            format!("x = match n:\n    case 1 => v\n    case _ => {value}"),
            format!("_ = v == {value}"),
            format!("_ = {value} == v"),
            format!("_ = v != {value}"),
        ]);
    }
    let uses: Vec<_> = uses.iter().map(String::as_str).collect();
    alike(&uses, "");
}

#[test]
fn as_a_result_of_another_type() {
    for result in ["int", "str", "tuple[int, str]", "fn(int) -> int", "Q", "F"] {
        alike(&["return v"], &format!(" -> {result}"));
    }
}

#[test]
fn as_a_condition_an_argument_of_the_library_and_in_a_conversion() {
    alike(
        &[
            "if v:\n    pass",
            "while v:\n    pass",
            "if c:\n    pass\nelif v:\n    pass",
            "_ = 1 if v else 2",
            "_ = [1 for i in [1] if v]",
            "_ = v and c",
            "_ = c and v",
            "_ = v or c",
            "_ = c or v",
            "_ = not v",
            "assert(v)",
            "panic(v)",
            "_ = int(v)",
            "_ = f32(v)",
            "_ = str(v)",
            "_ = D(v)",
            "_ = Pos(v)",
            "_ = Pos.try_from(v)",
            "_ = int.try_from(v)",
            "_ = len(v)",
            "_ = sum(v)",
            "_ = sum([v])",
            "_ = min(v)",
            "_ = max(v)",
            "_ = min(v, v)",
            "_ = max(v, 1)",
            "_ = min(1, v)",
            "_ = byte_len(v)",
            "_ = checked.add(v, 1)",
            "_ = checked.add(1, v)",
            "print(v, sep=v)",
        ],
        "",
    );
}

#[test]
fn as_an_operand_of_every_operator() {
    let mut uses = Vec::new();
    for operator in [
        "+", "-", "*", "/", "//", "%", "@", "**", "&", "|", "^", "<<", ">>", "<", ">", "<=", ">=",
        "==", "!=", "is", "is not", "in", "not in", "??",
    ] {
        for (left, right) in [("v", "v"), ("v", "n"), ("n", "v")] {
            uses.push(format!("_ = {left} {operator} {right}"));
        }
    }
    for operator in ["-", "+", "~"] {
        uses.push(format!("_ = {operator}v"));
    }
    for operator in [
        "+", "-", "*", "/", "//", "%", "@", "**", "&", "|", "^", "<<", ">>",
    ] {
        uses.push(format!("x = n\nx {operator}= v"));
        uses.push(format!("x = v\nx {operator}= 1"));
        uses.push(format!("hh.y {operator}= v"));
    }
    let uses: Vec<_> = uses.iter().map(String::as_str).collect();
    alike(&uses, "");
}

#[test]
fn as_a_field_a_default_a_bound_and_an_index() {
    alike(
        &[
            "hh.y = v",
            "xs[0] = v",
            "xs.append(v)",
            "_ = xs[v]",
            "_ = 0 to v",
            "_ = v to 3",
            "_ = 0 to 3 step v",
            "y: Y[int] = v",
            "x = [v, v]\nk: int = x",
            "_ = [x for x in [v] if x]",
            "_ = {v: 1}",
            "_ = (v, 1) == (v, 1)",
        ],
        "",
    );
    let mut cases = Cases::default();
    for (plain, generic) in PAIRS {
        // The default has a line of its own, so the length of the type does not move it.
        let program =
            |ty: &str| format!("{HEAD}fn f(\n    v: {ty},\n    a: int = v,\n):\n    pass\n");
        cases.case(generic, || {
            assert_eq!(
                said(&program(generic), generic, plain),
                said(&program(plain), generic, plain)
            );
        });
    }
    cases.finish();
}

#[test]
fn what_a_later_module_decides_stays_left_to_it() {
    const GENERIC: &str = "record Base:
    n: int
record W[T] inherit Base:
    v: T
    fn get() -> int = 1
trait Tr:
    fn go() -> int
component K[T] implements Tr:
    v: T
    fn go() -> int = 1
@operator(\"+\")
fn wadd(a: W[int], b: W[int]) -> W[int] = a
";
    const ARGS: &str = "w: W[int], k: K[int], ws: W[str], c: bool";
    let mut cases = Cases::default();
    for (module, uses) in [
        (
            "M7",
            &[
                "_ = w.v",
                "_ = w.get()",
                "_ = w[0]",
                "_ = w[0 to 1]",
                "w.v = 1",
                "for i in w:\n    pass",
                "_ = w()",
                "y: W[str] = w",
                "y: W[int] = ws",
                "_ = [w, ws]",
                "_ = w == ws",
            ][..],
        ),
        ("M10", &["_ = w + w", "d: dyn Tr = k"]),
        (
            "M6",
            &[
                "b: Base = w",
                "x: W[int]? = w",
                "_ = w is None",
                "_ = w == None",
                "_ = w if c else None",
                "_ = [w, None]",
            ],
        ),
    ] {
        for lines in uses {
            let mut source = format!("{GENERIC}fn f({ARGS}):\n");
            for line in lines.lines() {
                source.push_str(&format!("    {line}\n"));
            }
            cases.case(format!("{module}: {lines}"), || left_to(&source, module));
        }
    }
    let alias = "record W[T]:\n    v: T\nalias A[T] = W[T]\nfn f(a: A[int]):\n    k: int = a\n";
    cases.case("a generic alias", || left_to(alias, "M7"));
    cases.finish();
}
