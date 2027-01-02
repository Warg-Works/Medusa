//! M4.1.1: a method of a list, a slice or a text is checked and has its type.
//! @spec FR-3, NFR-2
mod semantics;
mod support;

use report::Source;
use semantics::{FILE, rejects};

const PARAMS: &str = "s: str, write xs: list[str], write ns: list[int], v: slice[int], w: slice[write int], write g: list[list[int]]";

/// The stage of types: an open list is still the same list after it moved.
fn checked(source: &str) -> check::Checked {
    let file = Source::new(FILE, source);
    let parsed = syntax::parse(&file);
    assert!(parsed.diagnostics.is_empty(), "invalid fixture: {source}");
    check::types(&file, &parsed)
}

fn codes(checked: &check::Checked) -> Vec<(&'static str, String)> {
    checked
        .diagnostics
        .iter()
        .map(|d| (d.code, d.message.clone()))
        .collect()
}

/// No message and nothing left to a later module. The whole check has no message either:
/// a method that only reads is allowed on a parameter without a word.
fn fine(source: &str) -> check::Checked {
    let file = Source::new(FILE, source);
    let whole = check::check(&file, &syntax::parse(&file));
    assert!(
        whole.diagnostics.is_empty(),
        "{:?} in\n{source}",
        codes(&whole)
    );
    let found = checked(source);
    assert!(
        found.diagnostics.is_empty(),
        "{:?} in\n{source}",
        codes(&found)
    );
    assert!(
        found.undecided().is_empty(),
        "{:?} in\n{source}",
        found.undecided()
    );
    found
}

fn function(lines: &str) -> String {
    let mut source = format!("fn f({PARAMS}):\n");
    for line in lines.lines() {
        source.push_str(&format!("    {line}\n"));
    }
    source
}

/// The type that a call gives to a new name.
fn gives(call: &str, ty: &str) {
    let source = function(&format!("x = {call}\n_ = x"));
    let found = fine(&source);
    let at = source.find("    x = ").unwrap() + 4;
    assert_eq!(found.type_at(at as u32), Some(ty), "{call}");
}

/// A call without a result has the type unit.
fn unit(call: &str) {
    let source = function(call);
    let found = fine(&source);
    assert!(
        found.operations().iter().any(|o| {
            &source[o.range.start as usize..o.range.end as usize] == call
                && o.ty.as_deref() == Some("unit")
        }),
        "no unit call {call}: {:?}",
        found.operations()
    );
}

#[test]
fn a_method_of_a_text_has_the_type_of_the_table() {
    for (call, ty) in [
        ("s.starts_with(\"a\")", "bool"),
        ("s.ends_with(\"a\")", "bool"),
        ("s.contains(\"a\")", "bool"),
        ("s.find(\"a\")", "i64?"),
        ("s.byte_slice(0, 1)", "result[str, ConversionError]"),
        ("s.split(\",\")", "list[str]"),
        ("s.lines()", "list[str]"),
        ("s.strip()", "str"),
        ("s.lower()", "str"),
        ("s.upper()", "str"),
        ("s.replace(\"a\", \"b\")", "str"),
        ("\", \".join(xs)", "str"),
        ("s.copy()", "str"),
        ("s.is_empty()", "bool"),
        // A text that is a literal or a result has the same methods.
        ("\"A\".lower()", "str"),
        ("s.strip().split(\" \")", "list[str]"),
        ("xs[0].upper()", "str"),
    ] {
        gives(call, ty);
    }
}

#[test]
fn a_method_of_a_list_or_a_slice_has_the_type_of_the_table() {
    for (call, ty) in [
        ("xs.pop()", "str?"),
        ("ns.pop()", "i64?"),
        ("xs.remove(0)", "str"),
        ("xs.replace(0, \"a\")", "str"),
        ("ns.replace(0, 1)", "i64"),
        ("ns.try_reserve(8)", "result[unit, AllocError]"),
        ("xs.copy()", "list[str]"),
        ("g.copy()", "list[list[i64]]"),
        ("xs.is_empty()", "bool"),
        ("g[0].pop()", "i64?"),
        ("v.copy()", "list[i64]"),
        ("v.stride()", "i64"),
        ("v.is_empty()", "bool"),
        ("w.copy()", "list[i64]"),
        ("w.stride()", "i64"),
        ("ns[0 to 1].copy()", "list[i64]"),
    ] {
        gives(call, ty);
    }
    for call in [
        "xs.append(\"a\")",
        "xs.insert(0, \"a\")",
        "xs.swap(0, 1)",
        "xs.extend([\"a\"])",
        "xs.clear()",
        "xs.reverse()",
        "xs.sort()",
        "ns.sort()",
        "ns.reserve(8)",
        "g[0].append(1)",
    ] {
        unit(call);
    }
}

#[test]
fn a_parameter_of_a_method_has_the_name_of_the_table() {
    for call in [
        "_ = s.starts_with(part=\"a\")",
        "_ = s.ends_with(part=\"a\")",
        "_ = s.contains(part=\"a\")",
        "_ = s.find(part=\"a\")",
        "_ = s.byte_slice(start=0, stop=1)",
        "_ = s.byte_slice(stop=1, start=0)",
        "_ = s.split(separator=\",\")",
        "_ = s.replace(old=\"a\", new=\"b\")",
        "_ = \",\".join(parts=xs)",
        "xs.append(x=\"a\")",
        "xs.insert(index=0, x=\"a\")",
        "_ = xs.remove(index=0)",
        "_ = xs.replace(index=0, x=\"a\")",
        "xs.swap(i=0, j=1)",
        "xs.extend(other=[\"a\"])",
        "ns.reserve(count=1)",
        "_ = ns.try_reserve(count=1)",
    ] {
        fine(&function(call));
    }
}

/// One message: its code, words and help, and the text that it marks.
type Said = (&'static str, String, Option<String>, Vec<String>, String);

fn said(source: &str) -> Vec<Said> {
    checked(source)
        .diagnostics
        .iter()
        .map(|d| {
            let span = d.span.as_ref().unwrap();
            (
                d.code,
                d.message.clone(),
                d.cause.clone(),
                d.help.iter().map(|help| format!("{help:?}")).collect(),
                source[span.start as usize..span.end as usize].to_owned(),
            )
        })
        .collect()
}

#[test]
fn a_wrong_argument_gives_the_message_of_an_ordinary_call() {
    // The receiver, and a function with the name and the parameters of the method.
    for (receiver, declared, wrong) in [
        (
            "ns",
            "fn swap(i: int, j: int):",
            &["0", "0, 1, 2", "0, k=1", "0, \"a\"", "i=0, i=1", "\"a\", 1"][..],
        ),
        (
            "s",
            "fn starts_with(part: str):",
            &["", "\"a\", \"b\"", "prefix=\"a\"", "1"],
        ),
        ("s", "fn ends_with(part: str):", &["", "1"]),
        ("s", "fn contains(part: str):", &["", "1"]),
        ("s", "fn find(part: str):", &["", "1"]),
        ("s", "fn split(separator: str):", &["", "1", "by=\",\""]),
        (
            "s",
            "fn byte_slice(start: int, stop: int):",
            &["0", "\"a\", 1", "0, \"a\""],
        ),
        (
            "s",
            "fn replace(old: str, new: str):",
            &["\"a\"", "1, \"a\"", "\"a\", 1"],
        ),
        (
            "s",
            "fn join(parts: list[str]):",
            &["", "1", "values=[\"a\"]"],
        ),
        ("ns", "fn remove(index: int):", &["", "True", "0, 1"]),
        ("ns", "fn reserve(count: int):", &["", "\"a\""]),
        ("ns", "fn try_reserve(count: int):", &["", "\"a\""]),
        ("ns", "fn pop():", &["1"]),
        ("ns", "fn sort():", &["1"]),
        ("ns", "fn clear():", &["1"]),
        ("ns", "fn reverse():", &["1"]),
        ("ns", "fn copy():", &["1"]),
        ("ns", "fn is_empty():", &["1"]),
        ("s", "fn strip():", &["1"]),
        ("s", "fn lower():", &["1"]),
        ("s", "fn upper():", &["1"]),
        ("s", "fn lines():", &["1"]),
        ("v", "fn stride():", &["1"]),
    ] {
        let name = declared[3..].split('(').next().unwrap();
        for arguments in wrong {
            let method = function(&format!("_ = {receiver}.{name}({arguments})"));
            let ordinary = format!(
                "{declared}\n    pass\n{}",
                function(&format!("_ = {name}({arguments})"))
            );
            let expected = said(&ordinary);
            assert_eq!(expected.len(), 1, "{ordinary}\n{expected:?}");
            assert!(
                ["M2024", "M2025"].contains(&expected[0].0),
                "{ordinary}\n{expected:?}"
            );
            let found = said(&method);
            assert_eq!(found.len(), 1, "{method}\n{found:?}");
            assert_eq!(found[0].0, expected[0].0, "{method}\n{found:?}");
            assert_eq!(found[0].1, expected[0].1, "{method}\n{found:?}");
        }
    }
}

#[test]
fn a_wrong_item_for_a_method_is_one_message_at_the_item() {
    for call in [
        "xs.insert(0, «1»)",
        "_ = xs.replace(0, «1»)",
        "xs.extend([«1»])",
        "xs.append(«1»)",
    ] {
        let source = function(call);
        let found = said(&source.replace(['«', '»'], ""));
        assert_eq!(found.len(), 1, "{call}: {found:?}");
        assert!(
            ["M2008", "M2025"].contains(&found[0].0),
            "{call}: {found:?}"
        );
        assert_eq!(found[0].4, "1", "{call}: {found:?}");
    }
}

#[test]
fn a_name_that_is_not_in_the_table_is_no_member() {
    for (params, marked, name) in [
        ("s: str", "s.«sort»()", "sort"),
        ("s: str", "s.«append»(\"a\")", "append"),
        ("s: str", "_ = s.«stride»()", "stride"),
        ("s: str", "_ = s.«size»()", "size"),
        ("write ns: list[int]", "_ = ns.«split»(\",\")", "split"),
        ("write ns: list[int]", "ns.«push»(1)", "push"),
        ("write ns: list[int]", "_ = ns.«stride»()", "stride"),
        ("write w: slice[write int]", "w.«append»(1)", "append"),
        ("write w: slice[write int]", "w.«reverse»()", "reverse"),
        ("v: slice[int]", "_ = v.«pop»()", "pop"),
        ("n: int", "_ = n.«lower»()", "lower"),
        ("n: int", "_ = n.«copy_of»()", "copy_of"),
    ] {
        rejects(
            &format!("fn f({params}):\n    {marked}\n"),
            "M2009",
            &[name],
        );
    }
}

#[test]
fn sort_needs_elements_with_an_order() {
    for element in ["int", "str", "float", "char", "u8", "f32"] {
        fine(&format!(
            "fn f(write xs: list[{element}]):\n    xs.sort()\n"
        ));
    }
    for element in ["bool", "list[int]", "R", "list[str]", "dict[str, int]"] {
        let source =
            format!("record R:\n    a: int\nfn f(write xs: list[{element}]):\n    xs.sort()\n");
        let found = checked(&source);
        assert_eq!(
            found.diagnostics.len(),
            1,
            "{:?} in\n{source}",
            codes(&found)
        );
        let diagnostic = &found.diagnostics[0];
        assert!(diagnostic.code.starts_with("M2"), "{}", diagnostic.code);
        let span = diagnostic.span.as_ref().unwrap();
        let call = source.find("xs.sort()").unwrap();
        assert!(
            span.start as usize >= call && span.end as usize <= call + "xs.sort()".len(),
            "{span:?} in\n{source}"
        );
    }
}

#[test]
fn what_a_later_module_decides_waits_for_it() {
    for (source, module) in [
        ("fn f[T](write xs: list[T]):\n    xs.sort()\n", "M7"),
        (
            "fn less(a: int, b: int) -> bool = a < b\nfn f(write ns: list[int]):\n    ns.sort_by(less)\n",
            "M10",
        ),
        ("fn f(d: dict[str, int]):\n    _ = d.keys()\n", "M11"),
        ("fn f(write d: dict[str, int]):\n    d.clear()\n", "M11"),
        ("fn f(write s: set[int]):\n    _ = s.add(1)\n", "M11"),
    ] {
        let found = checked(source);
        assert!(
            found.diagnostics.is_empty(),
            "{:?} in\n{source}",
            codes(&found)
        );
        assert!(
            found.undecided().iter().any(|place| place.module == module),
            "not left to {module}: {:?} in\n{source}",
            found.undecided()
        );
    }
}

/// Code, line and length to the end of the line of each message, and line, kind and type
/// of each operation.
type Answer = (
    Vec<(&'static str, usize, usize)>,
    Vec<(usize, &'static str, Option<String>)>,
);

fn answer(source: &str) -> Answer {
    let found = checked(source);
    assert!(
        found.undecided().is_empty(),
        "{:?} in\n{source}",
        found.undecided()
    );
    let line = |offset: u32| source[..offset as usize].matches('\n').count() + 1;
    let mut messages: Vec<_> = found
        .diagnostics
        .iter()
        .map(|d| {
            let start = d.span.as_ref().unwrap().start;
            let rest = source[start as usize..].split('\n').next().unwrap();
            (d.code, line(start), rest.len())
        })
        .collect();
    messages.sort();
    let mut operations: Vec<_> = found
        .operations()
        .into_iter()
        .map(|o| (line(o.range.start), o.kind, o.ty))
        .collect();
    operations.sort();
    (messages, operations)
}

#[test]
fn a_method_gives_an_open_list_its_type_as_the_written_form_has_it() {
    // The lines, the name that is written, its type and the codes of the written form.
    for (lines, name, ty, expected) in [
        (
            "x = []\nx.insert(0, 1)\ny = x[0]\ny += 1",
            "x",
            "list[int]",
            &[][..],
        ),
        (
            "x = []\nx.extend([1])\ny = x[0]\ny += 1",
            "x",
            "list[int]",
            &[],
        ),
        ("x = []\ny = x.replace(0, 1)\ny += 1", "x", "list[int]", &[]),
        (
            "x = []\ny = x.remove(0)\nx.append(1)\ny += 1",
            "x",
            "list[int]",
            &[],
        ),
        (
            "x = []\ny = x.remove(0)\nz: int = y\n_ = z",
            "x",
            "list[int]",
            &[],
        ),
        (
            "x = []\ny = x.pop()\nx.append(1)\n_ = y",
            "x",
            "list[int]",
            &[],
        ),
        ("x = []\nx.sort()\nx.append(1)", "x", "list[int]", &[]),
        ("x = []\nx.clear()\nx.append(\"a\")", "x", "list[str]", &[]),
        (
            "x = []\nx.swap(0, 1)\nx.reverse()\nx.insert(0, \"a\")",
            "x",
            "list[str]",
            &[],
        ),
        (
            "rows = [[]]\nrows[0].insert(0, 1)\ny = rows[0][0]\ny += 1",
            "rows",
            "list[list[int]]",
            &[],
        ),
        (
            "t = ([], 1)\nt[0].extend([\"a\"])\ny = t[0][0]\n_ = y + \"b\"",
            "t",
            "tuple[list[str], int]",
            &[],
        ),
        (
            "x = [[]]\n_ = x[0].replace(0, \"a\")",
            "x",
            "list[list[str]]",
            &[],
        ),
        (
            "z = []\nxs.extend(z)\nz.append(\"a\")",
            "z",
            "list[str]",
            &[],
        ),
        (
            "x = []\nx.insert(0, 1)\nx.append(\"a\")",
            "x",
            "list[int]",
            &["M2008"],
        ),
        (
            "x = []\nx.extend([1])\nx.insert(0, \"a\")",
            "x",
            "list[int]",
            &["M2008"],
        ),
    ] {
        let open = function(lines);
        let written =
            function(&lines.replacen(&format!("{name} = "), &format!("{name}: {ty} = "), 1));
        let expected_codes: Vec<_> = answer(&written).0.iter().map(|m| m.0).collect();
        // The written form may name M2025 where an item is a wrong argument.
        if expected.is_empty() {
            assert!(
                expected_codes.is_empty(),
                "{expected_codes:?} in\n{written}"
            );
        } else {
            assert_eq!(expected_codes.len(), 1, "{expected_codes:?} in\n{written}");
        }
        let (messages, operations) = answer(&open);
        let (full_messages, full_operations) = answer(&written);
        assert_eq!(messages, full_messages, "written:\n{written}open:\n{open}");
        if expected.is_empty() {
            assert_eq!(
                operations, full_operations,
                "written:\n{written}open:\n{open}"
            );
        }
    }
}

#[test]
fn a_method_that_takes_and_gives_no_item_decides_nothing() {
    for method in [
        "x.sort()",
        "_ = x.pop()",
        "x.clear()",
        "x.reverse()",
        "x.swap(0, 1)",
        "x.reserve(1)",
        "_ = x.is_empty()",
    ] {
        rejects(
            &format!("fn f():\n    «x» = []\n    {method}\n"),
            "M2007",
            &[],
        );
    }
}
