//! M27.4.3: a use that allows other types settles nothing (D-46).
//! @spec FR-3, FR-4, NFR-2
mod every;
mod semantics;
mod support;
use every::{Cases, answer, at_line};
use report::Source;
use semantics::FILE;

const HEAD: &str = "fn gi(a: int) -> int = a
type Pc: int:
    where value > 0
trait Tr:
    fn t() -> int
record K:
    v: int
fn gopt(a: int?):
    pass
fn gunion(a: int | str):
    pass
fn gpc(a: Pc):
    pass
fn gdyn(a: dyn Tr):
    pass
";

/// The lines of a function with an `int` and a list to take evidence from.
fn function(lines: &str, result: &str) -> String {
    let mut source = format!("{HEAD}fn f(d: list[int], c: bool, n: int){result}:\n");
    for line in lines.lines() {
        source.push_str(&format!("    {line}\n"));
    }
    source
}

/// A message without the name of the list: code, line, characters to the end of the
/// line, which a written type in front does not change, and words.
type Said = (&'static str, usize, usize, String);

fn said(source: &str) -> Vec<Said> {
    let found = answer(source);
    assert!(!found.modules().contains("none"), "{:?}", found.undecided);
    let mut said: Vec<_> = found
        .messages
        .into_iter()
        .map(|(code, range, mut words)| {
            for name in ["x", "y"] {
                words = words.replace(&format!(" of {name} has"), " has");
            }
            let line = at_line(source, range.start).0;
            let rest = source[range.start..].split('\n').next().unwrap();
            (code, line, rest.chars().count(), words)
        })
        .collect();
    said.sort();
    said
}

/// Line, kind and type of each operation.
fn recorded(text: &str) -> Vec<(usize, &'static str, Option<String>)> {
    let source = Source::new(FILE, text);
    let parsed = syntax::parse(&source);
    let mut found: Vec<_> = check::check(&source, &parsed)
        .operations()
        .into_iter()
        .map(|o| (at_line(text, o.range.start as usize).0, o.kind, o.ty))
        .collect();
    found.sort();
    found
}

/// The ways to read an item of `x`: the loop, an item of a copy, and the item of a
/// comprehension that passes items on.
#[derive(Clone, Copy)]
enum Reader {
    Loop,
    Copy,
    Comprehension,
}

const READERS: [Reader; 3] = [Reader::Loop, Reader::Copy, Reader::Comprehension];

impl Reader {
    /// `lines` with the item in place of `§`.
    fn read(self, lines: &str) -> String {
        let indented = |item: &str| {
            lines
                .replace('§', item)
                .lines()
                .map(|line| format!("    {line}"))
                .collect::<Vec<_>>()
                .join("\n")
        };
        match self {
            Reader::Loop => format!("for a in x:\n{}", indented("a")),
            Reader::Copy => format!("y = x.copy()\n{}", lines.replace('§', "y[0]")),
            Reader::Comprehension => {
                format!("y = [a for a in x]\nfor a in y:\n{}", indented("a"))
            }
        }
    }
}

/// Lines in which other types than the one of the item are right too. `§` is the item
/// and `¤` the other side.
const USES: [&str; 20] = [
    "_ = § == ¤",
    "_ = ¤ == §",
    "_ = § != ¤",
    "_ = § < ¤",
    "_ = § <= ¤",
    "_ = § > ¤",
    "_ = § >= ¤",
    "_ = § + ¤",
    "_ = ¤ + §",
    "_ = § - ¤",
    "_ = § * ¤",
    "_ = § if c else ¤",
    "_ = ¤ if c else §",
    "match n:\n    case 1:\n        _ = match n:\n            case 2 => §\n            case _ => ¤\n    case _:\n        pass",
    "match n:\n    case 1:\n        _ = match n:\n            case 2 => ¤\n            case _ => §\n    case _:\n        pass",
    "_ = [§, ¤]",
    "_ = [¤, §]",
    "_ = {§, ¤}",
    "_ = {1: §, 2: ¤}",
    "_ = {1: ¤, 2: §}",
];

/// Evidence at the end, and the item type that it gives.
const LATER: [(&str, &str); 2] = [("1.5", "float"), ("u8(1)", "u8")];

/// Each use, read in each way, answers as with a written type.
fn like_the_written(other: &str) {
    let mut cases = Cases::default();
    for line in USES {
        for reader in READERS {
            for (evidence, ty) in LATER {
                let used = reader.read(&line.replace('¤', other));
                let lines = format!("x = []\n{used}\nx.append({evidence})");
                let open = function(&lines, "");
                let full = function(
                    &lines.replacen("x = []", &format!("x: list[{ty}] = []"), 1),
                    "",
                );
                cases.case(lines.replace('\n', "; "), || {
                    assert_eq!(said(&open), said(&full), "written form:\n{full}");
                    assert_eq!(recorded(&open), recorded(&full), "{full}");
                });
            }
        }
    }
    cases.finish();
}

/// Without other evidence, the one message asks for the type at `x`.
fn asks_for_the_type(cases: &mut Cases, source: &str) {
    cases.case(source, || {
        let found = answer(source);
        assert_eq!(found.codes(), ["M2007"], "{:?}", found.messages);
        let range = found.messages[0].1.clone();
        assert_eq!(&source[range.clone()], "x", "{source}");
        assert_eq!(found.messages[0].2, "Cannot infer the element type of x");
    });
}

fn without_evidence(other: &str) {
    let mut cases = Cases::default();
    for line in USES {
        for reader in READERS {
            let used = reader.read(&line.replace('¤', other));
            let source = function(&format!("x = []\n{used}"), "");
            asks_for_the_type(&mut cases, &source);
        }
    }
    cases.finish();
}

#[test]
fn an_item_beside_an_untyped_number_takes_the_later_type() {
    like_the_written("1");
}

#[test]
fn an_item_beside_a_typed_number_takes_the_later_type() {
    like_the_written("n");
}

#[test]
fn an_item_beside_an_untyped_number_alone_asks_for_the_type() {
    without_evidence("1");
}

#[test]
fn an_item_beside_a_typed_number_alone_asks_for_the_type() {
    without_evidence("n");
}

// A wider place takes other types than the one of the item.

/// A place that holds the item with other types beside it.
struct Wider {
    ty: &'static str,
    /// A value that the place takes before the item.
    start: &'static str,
    function: &'static str,
    /// A later item that the place takes, and its type.
    later: (&'static str, &'static str),
}

const WIDER: [Wider; 4] = [
    Wider {
        ty: "int?",
        start: "None",
        function: "gopt",
        later: ("1", "int"),
    },
    Wider {
        ty: "int | str",
        start: "1",
        function: "gunion",
        later: ("1", "int"),
    },
    Wider {
        ty: "Pc",
        start: "1",
        function: "gpc",
        later: ("1", "int"),
    },
    Wider {
        ty: "dyn Tr",
        start: "K(1)",
        function: "gdyn",
        later: ("K(1)", "K"),
    },
];

/// Lines in front, the use of the item, the result type of `f` and the last line.
type Place = (String, String, String, String);

impl Wider {
    fn places(&self) -> [Place; 4] {
        let Wider {
            ty,
            start,
            function,
            ..
        } = self;
        let none = String::new;
        [
            (none(), format!("k: {ty} = §"), none(), none()),
            (format!("k: {ty} = {start}"), "k = §".into(), none(), none()),
            (none(), format!("{function}(§)"), none(), none()),
            (
                none(),
                // Behind an `if`, so that the later item is still reached.
                "if c:\n    return §".into(),
                format!(" -> {ty}"),
                format!("return {start}"),
            ),
        ]
    }
}

/// The program of one place and reader, with `last` behind the reader.
fn wider(declared: &str, place: &Place, reader: Reader, last: &str) -> String {
    let (front, used, result, end) = place;
    let mut lines = vec![declared.to_owned()];
    lines.extend([
        front.clone(),
        reader.read(used),
        last.to_owned(),
        end.clone(),
    ]);
    lines.retain(|line| !line.is_empty());
    function(&lines.join("\n"), result)
}

#[test]
fn a_wider_place_keeps_the_answer_of_the_written_form() {
    let mut cases = Cases::default();
    for place in WIDER {
        let (item, ty) = place.later;
        for lines in place.places() {
            for reader in READERS {
                let last = format!("x.append({item})");
                let open = wider("x = []", &lines, reader, &last);
                let full = wider(&format!("x: list[{ty}] = []"), &lines, reader, &last);
                cases.case(&open, || {
                    assert_eq!(said(&full), [], "the written form:\n{full}");
                    assert_eq!(said(&open), []);
                    assert_eq!(recorded(&open), recorded(&full), "{full}");
                });
            }
        }
    }
    cases.finish();
}

#[test]
fn a_wider_place_alone_asks_for_the_type() {
    let mut cases = Cases::default();
    for place in WIDER {
        for lines in place.places() {
            for reader in READERS {
                let source = wider("x = []", &lines, reader, "");
                asks_for_the_type(&mut cases, &source);
            }
        }
    }
    cases.finish();
}

// A place that takes exactly one type still counts. These pass before the repairs.

/// The program passes with the type that the line gives, and a later item of another
/// type is refused as in the written form.
fn counts(cases: &mut Cases, ty: &str, lines: &str) {
    for reader in READERS {
        let build = |declared: &str, last: &str| {
            let mut all = format!("{declared}\n{}", reader.read(lines));
            all.push_str(&format!("\n{last}"));
            function(&all, "")
        };
        let written = format!("x: list[{ty}] = []");
        let open = build("x = []", "");
        cases.case(&open, || {
            assert_eq!(said(&build(&written, "")), []);
            assert_eq!(said(&open), []);
            assert_eq!(recorded(&open), recorded(&build(&written, "")));
            let refused = said(&build(&written, "w: str = x"));
            assert_eq!(refused.len(), 1, "{refused:?}");
            assert_eq!(said(&build("x = []", "w: str = x")), refused);
        });
        cases.case(format!("{open}then a wrong item"), || {
            let full = said(&build(&written, "x.append(\"a\")"));
            assert_eq!(full.len(), 1, "{full:?}");
            assert_eq!(said(&build("x = []", "x.append(\"a\")")), full);
        });
    }
}

#[test]
fn a_place_of_one_type_settles_the_list() {
    let mut cases = Cases::default();
    for lines in ["k: int = §", "_ = gi(§)", "d.append(§)", "d[0] = §"] {
        counts(&mut cases, "int", lines);
    }
    cases.finish();
}

#[test]
fn an_item_that_is_a_list_is_settled_as_an_operand_too() {
    let mut cases = Cases::default();
    for lines in ["_ = § == d", "k: list[int]? = §"] {
        counts(&mut cases, "list[int]", lines);
    }
    cases.finish();
}
