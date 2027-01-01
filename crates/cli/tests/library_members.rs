//! M27.3.1: a wrong member of a generator or a `StatsError` is named.
//! @spec FR-3, NFR-2
mod every;
mod findings;
mod semantics;
mod support;
use every::{Cases, answer};
use findings::at;
use report::Source;
use semantics::FILE;

const GENERATOR: &str = "(i for i in d)";
const PARAMS: &str = "fn f(c: bool, n: int, d: list[int], e: StatsError):\n";

fn function(lines: &str) -> String {
    let mut source = PARAMS.to_owned();
    for line in lines.lines() {
        source.push_str(&format!("    {line}\n"));
    }
    source
}

/// Uses of a value `V` that have no such member. The mark is the member.
const MEMBERS: [&str; 7] = [
    "_ = V.«nope»",
    "_ = V.«copy»()",
    "_ = V.«next»()",
    "V.«append»(1)",
    "V.«x» = 1",
    "_ = V.«copy»",
    "_ = V.«x».y",
];

/// The ways to have such a value, as lines in front of the use and the value's text.
fn values(value: &str) -> Vec<(String, String)> {
    vec![
        (String::new(), value.to_owned()),
        (format!("v = {value}\n"), "v".to_owned()),
        (format!("v = {value} if c else {value}\n"), "v".to_owned()),
        (
            format!("v = match n:\n    case 1 => {value}\n    case _ => {value}\n"),
            "v".to_owned(),
        ),
    ]
}

/// The program of one use, if it has no syntax error.
fn parses(source: &str) -> bool {
    let plain: String = source.chars().filter(|c| !"«»".contains(*c)).collect();
    let text = Source::new(FILE, &plain);
    syntax::parse(&text).diagnostics.is_empty()
}

/// Every use of every form gets the code, named with the type. With `other`, a second
/// mistake in the same function is reported beside it.
fn named(value: &str, ty: &str, uses: &[&str], code: &str, other: bool) {
    let mut cases = Cases::default();
    let mut checked = 0;
    for (before, text) in values(value) {
        for use_of in uses {
            let mut lines = format!("{before}{}", use_of.replace('V', &text));
            if other {
                lines.push_str("\n«y»: int = \"a\"");
            }
            let source = function(&lines);
            if !parses(&source) {
                // Only a member of the value in brackets cannot be written.
                assert!(before.is_empty() && use_of.contains(" = 1"), "{source}");
                continue;
            }
            checked += 1;
            cases.case(&source, || {
                let codes: &[&str] = if other { &[code, "M2030"] } else { &[code] };
                let found = at(&source, codes);
                let words = found[0].words();
                assert!(words.contains(ty), "{ty} is not named: {words}");
            });
        }
    }
    assert!(checked >= 3 * uses.len(), "{checked}");
    cases.finish();
}

#[test]
fn a_member_of_a_generator_is_named() {
    named(GENERATOR, "generator[i64]", &MEMBERS, "M2009", false);
}

#[test]
fn a_member_of_an_error_is_named() {
    named("e", "StatsError", &MEMBERS, "M2009", false);
}

/// An index and a loop, as for a record.
const READS: [&str; 4] = [
    "_ = V[0]",
    "V[0] = 1",
    "_ = V[0 to 1]",
    "for q in V:\n    pass",
];

#[test]
fn an_error_is_neither_indexed_nor_iterated() {
    let mut cases = Cases::default();
    for (before, text) in values("e") {
        for use_of in READS {
            let source = function(&format!("{before}{}", use_of.replace('V', &text)));
            cases.case(&source, || {
                let found = answer(&source);
                assert_eq!(found.codes(), ["M2018"], "{:?}", found.messages);
                assert!(
                    found.messages[0].2.contains("StatsError"),
                    "{:?}",
                    found.messages
                );
            });
        }
    }
    cases.finish();
}

#[test]
fn an_index_of_an_error_has_the_same_place_in_both_formats() {
    let found = at(
        "fn f(e: StatsError):\n    for q in «e»:\n        pass\n",
        &["M2018"],
    );
    assert!(
        found[0].words().contains("StatsError"),
        "{}",
        found[0].words()
    );
}

#[test]
fn a_second_mistake_does_not_hide_a_member_of_a_generator() {
    named(GENERATOR, "generator[i64]", &MEMBERS, "M2009", true);
}

#[test]
fn a_second_mistake_does_not_hide_a_member_of_an_error() {
    named("e", "StatsError", &MEMBERS, "M2009", true);
}

#[test]
fn a_second_mistake_does_not_hide_an_index_of_an_error() {
    let mut cases = Cases::default();
    for use_of in READS {
        let lines = use_of.replace('V', "e");
        let source = function(&format!("{lines}\ny: int = \"a\""));
        cases.case(&source, || {
            let found = answer(&source);
            assert_eq!(found.codes(), ["M2018", "M2030"], "{:?}", found.messages);
        });
    }
    cases.finish();
}

#[test]
fn an_item_that_is_a_generator_is_named() {
    let found = at(&function("_ = [(i for i in d)][0].«nope»"), &["M2009"]);
    assert!(
        found[0].words().contains("generator[i64]"),
        "{}",
        found[0].words()
    );
}

/// Matching on its variants stays with M6, so no message may appear for it yet.
#[test]
fn a_match_on_an_error_gets_no_message() {
    let lines = "match e:\n    case StatsError.Empty:\n        pass\n    case _:\n        pass";
    let found = answer(&function(lines));
    assert!(found.messages.is_empty(), "{:?}", found.messages);
}

const HEADER: &str = "record R:
    x: int
record W[T]:
    x: T
enum En:
    A
    B(v: int)
component K:
    v: int
    fn go() -> int = 1
trait Tr:
    fn go() -> int
type Id = u8
type Pc: int:
    where 0 <= value <= 100
fn g(a: int) -> int = a
";

const TYPES: [&str; 56] = [
    "int",
    "u8",
    "f32",
    "f16",
    "bool",
    "char",
    "str",
    "bytes",
    "unit",
    "list[int]",
    "set[int]",
    "dict[str, int]",
    "tuple[int, str]",
    "array[int, 3]",
    "slice[int]",
    "buffer[int]",
    "uninit_buffer[int]",
    "ptr[int]",
    "shared[int]",
    "weak[int]",
    "cell[int]",
    "atomic[int]",
    "mutex[int]",
    "rwlock[int]",
    "tensor[f32, (2,)]",
    "vec[f32, 3]",
    "matrix[f32, 2, 2]",
    "result[int, str]",
    "int?",
    "int | str",
    "R",
    "W[int]",
    "En",
    "K",
    "dyn Tr",
    "Id",
    "Pc",
    "fn(int) -> int",
    "StatsError",
    "ref[int]",
    "ParseError",
    "Ordering",
    "OverflowError",
    "AllocError",
    "IoError",
    "Error",
    "duration",
    "task[int]",
    "channel[int]",
    "range[int]",
    "generator[int]",
    "stream[int]",
    "device",
    "any",
    "type",
    "memory",
];

const VALUES: [&str; 56] = [
    "(i for i in d)",
    "(0 to 3)",
    "g",
    "len",
    "panic",
    "fn(a: int): a",
    "[i for i in d]",
    "{i for i in d}",
    "{i: 1 for i in d}",
    "b\"a\"",
    "'a'",
    "1.5",
    "None",
    "Some(1)",
    "Ok(1)",
    "En.A",
    "R(1)",
    "\"a\"",
    "d[0 to 1]",
    "(1, 2)",
    "()",
    "spawn g(1)",
    "borrow d",
    "shared R(1)",
    "copy d",
    "print(1)",
    "min",
    "memory",
    "checked",
    "(i for i in d) if c else (i for i in d)",
    "StatsError.Empty",
    "std",
    "f",
    "(a: int) => a",
    "(a) => a",
    "move d",
    "d.copy()",
    "d[0]",
    "-1",
    "not c",
    "d == d",
    "[]",
    "[[]]",
    "([], 1)",
    "{1: []}",
    "W(1)",
    "K(1)",
    "R",
    "W[int]",
    "[(i for i in d)]",
    "((i for i in d), 1)",
    "[i for i in d][0]",
    "sum(i for i in d)",
    "(g, 1)",
    "[g]",
    "(1, 2)[0]",
];

const USES: [&str; 54] = [
    "_ = v.nope",
    "_ = v.copy()",
    "_ = v.next()",
    "_ = v.nope()",
    "v.append(1)",
    "v.x = 1",
    "_ = v[0]",
    "v[0] = 1",
    "_ = v[0 to 1]",
    "for q in v:\n    _ = q",
    "_ = v()",
    "_ = v(1)",
    "_ = v + 1",
    "_ = v == v",
    "_ = v < v",
    "_ = -v",
    "_ = not v",
    "_ = 1 in v",
    "_ = v in d",
    "if v:\n    pass",
    "a, b = v",
    "_ = len(v)",
    "_ = sum(v)",
    "_ = max(v)",
    "_ = min(v, v)",
    "_ = str(v)",
    "_ = u8(v)",
    "_ = [v, 1]",
    "_ = {v}",
    "_ = {v: 1}",
    "k: int = v",
    "k: str = v",
    "_ = g(v)",
    "_ = v if c else 1",
    "_ = d[v]",
    "_ = v is None",
    "_ = v ?? 1",
    "match v:\n    case 1:\n        pass",
    "v += 1",
    "_ = v.x.y",
    "_ = 0 to v",
    "print(v)",
    "_ = (v, 1)",
    "_ = v.copy",
    "return v",
    "_ = v is v",
    "assert(v)",
    "_ = v.x()",
    "_ = v[0][0]",
    "_ = v[0].nope",
    "v.x.y = 1",
    "_ = v?",
    "del v",
    "drop(v)",
];

/// The use with the value's text in place of the name `v`.
fn in_place(lines: &str, value: &str) -> String {
    let word = |c: Option<char>| c.is_some_and(|c| c.is_alphanumeric() || c == '_');
    let mut out = String::new();
    let mut before = None;
    let mut chars = lines.chars().peekable();
    while let Some(c) = chars.next() {
        if c == 'v' && !word(before) && !word(chars.peek().copied()) {
            out.push_str(&format!("({value})"));
        } else {
            out.push(c);
        }
        before = Some(c);
    }
    out
}

fn table_program(param: &str, first: &str, lines: &str) -> String {
    let mut source = format!("{HEADER}fn f({param}c: bool, d: list[int]):\n");
    for line in first.lines().chain(lines.lines()) {
        source.push_str(&format!("    {line}\n"));
    }
    source
}

/// The codes of a program, if it has no syntax error.
fn codes(source: &str) -> Option<Vec<&'static str>> {
    let text = Source::new(FILE, source);
    let parsed = syntax::parse(&text);
    parsed.diagnostics.is_empty().then(|| {
        check::check(&text, &parsed)
            .diagnostics
            .iter()
            .map(|d| d.code)
            .collect()
    })
}

/// Each row's programs run, and the row names every use that ends in M9002.
fn no_gap(rows: Vec<(String, Vec<String>)>, at_least: usize) {
    let header = answer(&format!("{HEADER}fn z() -> int = 1\n"));
    assert!(
        header.messages.is_empty(),
        "the header: {:?}",
        header.messages
    );
    let mut cases = Cases::default();
    let mut checked = 0;
    for (name, programs) in rows {
        let found: Vec<_> = programs
            .iter()
            .filter_map(|source| codes(source).map(|codes| (source, codes)))
            .collect();
        checked += found.len();
        cases.case(&name, || {
            let faults: Vec<_> = found
                .iter()
                .filter(|(_, codes)| codes.contains(&"M9002"))
                .map(|(source, _)| source.lines().last().unwrap().trim())
                .collect();
            assert!(faults.is_empty(), "{} gaps: {faults:?}", faults.len());
        });
    }
    assert!(checked >= at_least, "only {checked} programs parse");
    cases.finish();
}

#[test]
fn a_value_of_each_type_that_can_be_written_has_no_gap() {
    let rows = TYPES
        .iter()
        .map(|ty| {
            let programs = USES
                .iter()
                .map(|lines| table_program(&format!("v: {ty}, "), "", lines))
                .collect();
            ((*ty).to_owned(), programs)
        })
        .collect();
    no_gap(rows, 2500);
}

#[test]
fn a_value_of_each_form_has_no_gap_under_a_name() {
    let rows = VALUES
        .iter()
        .map(|value| {
            let programs = USES
                .iter()
                .map(|lines| table_program("", &format!("v = {value}"), lines))
                .collect();
            ((*value).to_owned(), programs)
        })
        .collect();
    no_gap(rows, 2500);
}

#[test]
fn a_value_of_each_form_has_no_gap_in_its_place() {
    let rows = VALUES
        .iter()
        .map(|value| {
            let programs = USES
                .iter()
                .map(|lines| table_program("", "", &in_place(lines, value)))
                .collect();
            ((*value).to_owned(), programs)
        })
        .collect();
    no_gap(rows, 2000);
}
