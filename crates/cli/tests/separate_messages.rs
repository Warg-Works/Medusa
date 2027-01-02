//! M27.4.5: a refused use hides no other mistake and brings no second message.
//! @spec FR-3, NFR-2
mod every;
mod findings;
mod semantics;
mod support;
use every::{Cases, answer, at_line};
use findings::report;
use report::Source;
use semantics::FILE;

const HEAD: &str = "fn gi(a: int) -> int = a
fn gl(a: list[int]) -> int = 0
";
const PARAMS: &str = "d: list[int], s: set[int], n: int, e: StatsError";

fn function(lines: &str) -> String {
    let mut source = format!("{HEAD}fn f({PARAMS}):\n");
    for line in lines.lines() {
        source.push_str(&format!("    {line}\n"));
    }
    source
}

/// The same lines with the type of `x` written.
fn written(lines: &str, ty: &str) -> String {
    let start = lines.lines().next().unwrap();
    let value = start.strip_prefix("x = ").expect("x comes first");
    lines.replacen(start, &format!("x: {ty} = {value}"), 1)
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
            for name in ["x", "y", "v"] {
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

/// The program answers as its written form. The written form has a message.
fn like_the_written(cases: &mut Cases, lines: &str) {
    cases.case(lines.replace('\n', "; "), || {
        let open = function(lines);
        let full = function(&written(lines, "list[int]"));
        let expected = said(&full);
        assert!(!expected.is_empty(), "the written form:\n{full}");
        assert_eq!(said(&open), expected, "written form:\n{full}");
        assert_eq!(recorded(&open), recorded(&full), "written form:\n{full}");
    });
}

/// The same messages as the written form. A program in which nothing gives the type
/// has no operations to compare.
fn says_as_written(cases: &mut Cases, lines: &str) {
    cases.case(lines.replace('\n', "; "), || {
        let full = function(&written(lines, "list[int]"));
        let expected = said(&full);
        assert_eq!(expected.len(), 1, "the written form:\n{full}");
        assert_eq!(said(&function(lines)), expected, "written form:\n{full}");
    });
}

// A failed argument.

const VALUES: [&str; 4] = ["x", "x[0 to 1]", "x.copy()", "[a for a in x]"];
const FAILED: [&str; 2] = ["y.append(missing)", "y.append(d.nope)"];

#[test]
fn a_failed_argument_hides_nothing_about_the_list() {
    let mut cases = Cases::default();
    for value in VALUES {
        for failed in FAILED {
            // Other mistakes about `x` and `y` stay.
            like_the_written(
                &mut cases,
                &format!("x = []\ny = {value}\n{failed}\nk: str = x\nx.append(1)\nj: str = y"),
            );
        }
    }
    cases.finish();
}

#[test]
fn a_failed_argument_alone_asks_for_no_type() {
    let mut cases = Cases::default();
    for value in VALUES {
        for failed in FAILED {
            // The failed line may have been the evidence, so nothing asks for a type.
            says_as_written(&mut cases, &format!("x = []\ny = {value}\n{failed}"));
        }
    }
    for lines in ["x = []\nx.append(missing)", "x = []\nx[0] = missing"] {
        says_as_written(&mut cases, lines);
    }
    cases.finish();
}

// A list where another item goes.

/// The one message at the marked place, related to the line with this number among the
/// lines of the function.
fn clash_at(marked: &str, line: usize) {
    let (before, rest) = marked.split_once('«').unwrap();
    let (wrong, after) = rest.split_once('»').unwrap();
    let source = function(&format!("{before}{wrong}{after}"));
    let mut found = report(&source, 1);
    let told = found.pop().unwrap();
    assert_eq!(told.code(), "M2008", "{}", told.value);
    assert_eq!(told.at, wrong, "{}", told.value);
    let marked_line = before.matches('\n').count();
    let at = told.value["span"]["start"]["line"].as_u64().unwrap() as usize;
    let first = HEAD.lines().count() + 1;
    assert_eq!(at, first + marked_line + 1, "{}", told.value);
    let related: Vec<_> = told.value["related"]
        .as_array()
        .unwrap()
        .iter()
        .map(|place| place["span"]["start"]["line"].as_u64().unwrap() as usize)
        .collect();
    assert!(related.contains(&(first + line)), "{}", told.value);
}

#[test]
fn a_list_and_then_a_number_give_one_message() {
    let mut cases = Cases::default();
    for value in ["x", "x.copy()", "[a for a in x]"] {
        for (lines, line) in [
            ("v.append([])\nx.append(«1»)", 3),
            // The two lists swapped.
            ("x.append([])\nv.append(«1»)", 3),
        ] {
            let marked = format!("x = []\nv = {value}\n{lines}");
            cases.case(marked.replace('\n', "; "), || clash_at(&marked, line));
        }
        // One level deeper.
        for (lines, line) in [
            ("v[0].append([])\nx[0].append(«1»)", 3),
            ("x[0].append([])\nv[0].append(«1»)", 3),
        ] {
            let marked = format!("x = [[]]\nv = {value}\n{lines}");
            cases.case(marked.replace('\n', "; "), || clash_at(&marked, line));
        }
    }
    cases.finish();
}

// A write of another type, after a use that gave the type.

const EARLIER: [(&str, usize); 5] = [
    ("x.append(1)\nx[0] = \"s\"", 2),
    ("y = x.copy()\ny.append(1)\nx[0] = \"s\"", 3),
    ("y = x.copy()\nx.append(1)\ny[0] = \"s\"", 3),
    ("k: int = x[0]\nx[0] = \"s\"", 2),
    ("_ = gl(x)\nx[0] = \"s\"", 2),
];

#[test]
fn a_wrong_write_names_the_first_evidence() {
    let mut cases = Cases::default();
    for (lines, line) in EARLIER {
        let lines = format!("x = []\n{lines}");
        cases.case(lines.replace('\n', "; "), || {
            let open = function(&lines);
            let full = function(&written(&lines, "list[int]"));
            let expected = said(&full);
            let codes: Vec<_> = expected.iter().map(|one| one.0).collect();
            assert_eq!(codes, ["M2030"], "the written form:\n{full}");
            assert_eq!(said(&open), expected, "written form:\n{full}");
            let told = report(&open, 1).pop().unwrap();
            let related: Vec<_> = told.value["related"]
                .as_array()
                .unwrap()
                .iter()
                .map(|place| place["span"]["start"]["line"].as_u64().unwrap() as usize)
                .collect();
            // `x = []` stands behind the head and the line of `f`.
            let first = HEAD.lines().count() + 2;
            assert_eq!(related, [first + line - 1], "{open}\n{}", told.value);
        });
    }
    cases.finish();
}

// A member that the type does not have.

const RECEIVERS: [(&str, &str); 5] = [
    ("e", "StatsError"),
    ("(i for i in d)", "generator[i64]"),
    ("s", "set[i64]"),
    ("n", "i64"),
    // A function value.
    ("gi", ""),
];

const ARGUMENTS: [&str; 4] = ["[]", "[[]]", "([], 1)", "[panic(\"a\") for i in d]"];

#[test]
fn a_missing_member_is_the_only_message_whatever_it_is_given() {
    let mut cases = Cases::default();
    for (receiver, ty) in RECEIVERS {
        // The words for the same member with an ordinary argument.
        let plain = function(&format!("_ = {receiver}.nope(1)"));
        for argument in ARGUMENTS {
            let source = function(&format!("_ = {receiver}.nope({argument})"));
            cases.case(&source, || {
                let expected = said(&plain);
                assert_eq!(expected.len(), 1, "{expected:?}\n{plain}");
                assert_eq!(expected[0].0, "M2009", "{plain}");
                assert!(expected[0].3.contains(ty), "{expected:?}");
                let found = answer(&source);
                assert_eq!(found.codes(), ["M2009"], "{:?}", found.messages);
                assert_eq!(&source[found.messages[0].1.clone()], "nope");
                assert_eq!(found.messages[0].2, expected[0].3);
            });
        }
    }
    cases.finish();
}
