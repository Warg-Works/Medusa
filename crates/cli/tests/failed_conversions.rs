//! M26.12.4: a conversion or another check that fails keeps the binding, also when it waited.
//! @spec FR-3, NFR-2
mod every;
mod semantics;
mod support;
use every::{Cases, answer, at_line, function};
use report::Source;
use semantics::FILE;

const HEAD: &str = "fn g(a: int) -> int = a\n";
const PARAMS: &str = "c: bool, d: list[int]";

/// A check that fails once the element type is known: the type, its evidence and the
/// expression over `x`.
const FAILING: [(&str, &str, &str); 7] = [
    ("str", "\"s\"", "u8(x[0])"),
    ("str", "\"s\"", "x[0] + 1"),
    ("str", "\"s\"", "g(x[0])"),
    ("str", "\"s\"", "d[x[0]]"),
    ("str", "\"s\"", "x[0].nope"),
    ("str", "\"s\"", "sum(x)"),
    ("int", "1", "len(x[0])"),
];

/// Where the result of that check goes, and which names the later lines read.
const STORES: [&str; 11] = [
    "m = @\n_ = m",
    "n = 1\nn = @\nk: str = n",
    "n: int = 1\nn = @\nk: str = n",
    "m: int = @\nk: str = m",
    "n = 1\nn, m = @, 2\nk: str = n",
    "n = 1\nn += @\nk: str = n",
    "n = 1\nif c:\n    n = @\nk: str = n",
    "n = 1\nwhile c:\n    n = @\nk: str = n",
    "n = 1\nif c:\n    n = @\nelse:\n    n = 2\nk: str = n",
    "n = 1\nif c:\n    n = 2\nelse:\n    n = @\nk: str = n",
    "n = 1\nfor i in 0 to 3:\n    n = @\n    j: str = n\nk: str = n",
];

/// Each message by line and column, and each operation but those of the line that declares
/// `x`, by line, column, length, kind and type.
type Seen = (
    Vec<(&'static str, (usize, usize))>,
    Vec<((usize, usize), u32, &'static str, Option<String>)>,
);

fn seen(source: &str, declaration: usize) -> Seen {
    let messages = answer(source)
        .messages
        .iter()
        .map(|(code, range, _)| (*code, at_line(source, range.start)))
        .collect();
    let parsed = Source::new(FILE, source);
    let operations = check::check(&parsed, &syntax::parse(&parsed))
        .operations()
        .into_iter()
        .map(|o| {
            (
                at_line(source, o.range.start as usize),
                o.range.end - o.range.start,
                o.kind,
                o.ty,
            )
        })
        .filter(|((line, _), ..)| *line != declaration)
        .collect();
    (messages, operations)
}

/// The same program with the element type from later evidence and written down.
fn forms(ty: &str, evidence: &str, lines: &str) -> (String, String, usize) {
    let program = |first: &str| {
        let lines = format!("{first}\n{lines}\nx.append({evidence})");
        format!("{HEAD}{}", function(PARAMS, &lines))
    };
    let declaration = HEAD.lines().count() + 2;
    (
        program("x = []"),
        program(&format!("x: list[{ty}] = []")),
        declaration,
    )
}

fn hold(cases: &mut Cases, lines: &str, ty: &str, evidence: &str) {
    let (open, written, declaration) = forms(ty, evidence, lines);
    cases.case(format!("{lines:?} with {ty}"), || {
        let expected = seen(&written, declaration);
        assert_eq!(seen(&open, declaration), expected, "{open}");
    });
}

#[test]
fn a_failed_conversion_that_waited_keeps_the_old_type() {
    let lines = "n = 1\nn = u8(x[0])\nk: str = n";
    let (open, written, declaration) = forms("str", "\"s\"", lines);
    let mut cases = Cases::default();
    for source in [&open, &written] {
        cases.case(source.clone(), || {
            let (messages, operations) = seen(source, declaration);
            let codes: Vec<_> = messages.iter().map(|(code, _)| *code).collect();
            assert_eq!(codes, ["M2013", "M2030"]);
            let assigned: Vec<_> = operations
                .iter()
                .filter(|(_, _, kind, _)| *kind == "assign")
                .map(|(.., ty)| ty.as_deref())
                .collect();
            assert_eq!(assigned, [Some("i64")], "{operations:?}");
        });
    }
    hold(&mut cases, lines, "str", "\"s\"");
    cases.finish();
}

#[test]
fn every_check_that_fails_after_waiting_keeps_the_binding() {
    let mut cases = Cases::default();
    for (ty, evidence, failing) in FAILING {
        for store in STORES {
            let lines = store.replace('@', failing);
            hold(&mut cases, &lines, ty, evidence);
        }
    }
    cases.finish();
}

#[test]
fn a_check_that_succeeds_after_waiting_still_changes_the_binding() {
    let mut cases = Cases::default();
    for lines in [
        "n = 1\nn = u8(x[0])\nk: str = n",
        "n = 1\nn = x[0] + 1\nk: str = n",
        "n = 1\nif c:\n    n = g(x[0])\nk: str = n",
    ] {
        hold(&mut cases, lines, "int", "1");
    }
    cases.finish();
}
