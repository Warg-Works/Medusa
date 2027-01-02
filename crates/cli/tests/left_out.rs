//! M4.2.3: a function that the ownership check cannot read is named, never passed in silence.
//! @spec FR-11, FR-12
mod semantics;
mod support;

use report::Source;
use semantics::{Example, FILE};
use std::ops::Range;

/// The functions left out of a program, each as the place that prevents its check and
/// the module of that place.
fn left(source: &str) -> Vec<(Range<usize>, &'static str)> {
    let file = Source::new(FILE, source);
    let parsed = syntax::parse(&file);
    assert!(parsed.diagnostics.is_empty(), "invalid fixture: {source}");
    let checked = check::check(&file, &parsed);
    let codes: Vec<_> = checked
        .diagnostics
        .iter()
        .map(|d| (d.code, d.message.clone()))
        .collect();
    assert!(codes.is_empty(), "{codes:?} in\n{source}");
    let mut found: Vec<_> = checked
        .left_out()
        .iter()
        .map(|place| {
            (
                place.range.start as usize..place.range.end as usize,
                place.module,
            )
        })
        .collect();
    found.sort_by_key(|(range, _)| range.start);
    found
}

/// One entry for each «mark», whose place lies in it. A mark may name its module with
/// `M6|…`, else any later module will do.
fn named(marked: &str) {
    let (mut modules, mut plain) = (Vec::new(), String::new());
    let mut rest = marked;
    while let Some(start) = rest.find('«') {
        let (before, after) = rest.split_at(start);
        plain.push_str(before);
        plain.push('«');
        let after = &after['«'.len_utf8()..];
        match after.split_once('|') {
            Some((module, tail)) if module.starts_with('M') && module.len() <= 3 => {
                modules.push(Some(module.to_owned()));
                rest = tail;
            }
            _ => {
                modules.push(None);
                rest = after;
            }
        }
    }
    plain.push_str(rest);
    let example = Example::new(&plain);
    let found = left(&example.source);
    assert_eq!(
        found.len(),
        example.primary.len(),
        "{found:?} in\n{}",
        example.source
    );
    for ((range, module), (mark, expected)) in
        found.iter().zip(example.primary.iter().zip(&modules))
    {
        assert!(
            range.start >= mark.start && range.end <= mark.end,
            "{:?} is outside {:?} in\n{}",
            &example.source[range.clone()],
            &example.source[mark.clone()],
            example.source
        );
        match expected {
            Some(expected) => assert_eq!(module, expected, "{}", example.source),
            None => assert!(
                module.starts_with('M') && *module != "M4",
                "{module} in\n{}",
                example.source
            ),
        }
    }
}

#[test]
fn a_value_that_a_later_module_types_leaves_the_function_out() {
    named("fn f():\n    x = «M6|None»\n");
    named("fn f():\n    d = «M11|{}»\n");
    named("fn f():\n    _ = «M12|linspace(0.0, 1.0, 5)»\n");
    named("fn f(write d: dict[str, int]):\n    «M11|d.clear()»\n");
}

#[test]
fn a_form_that_the_check_cannot_read_leaves_the_function_out() {
    // `defer` has types and is not undecided, and it runs elsewhere than it is written.
    named("fn f(owned y: list[int]):\n    «defer print(y)»\n    z = move y\n    _ = z\n");
    named("fn f(owned path: str):\n    «with path as handle:\n        pass\n»");
    named("fn f():\n    «unsafe:\n        pass\n»");
    named("fn f():\n    «parallel:\n        print(1)\n        print(2)\n»");
    named("fn f():\n    «parallel for i in 0 to 3:\n        pass\n»");
    named("fn f(x: list[int]):\n    «M29|r = borrow x»\n    _ = r\n");
}

#[test]
fn a_value_of_a_type_parameter_leaves_the_function_out() {
    let source = "fn f[T](x: T):\n    y = x\n    _ = y\n";
    let found = left(source);
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].1, "M7");
    let source = "fn f[T](write xs: list[T]):\n    x = xs.pop()\n    _ = x\n";
    assert_eq!(left(source).len(), 1);
}

#[test]
fn a_closure_that_changes_or_takes_what_it_captured_leaves_the_function_out() {
    named("fn f():\n    «M10|x = [1]\n    g = fn () -> unit:\n        x.append(1)\n»    g()\n");
    named("fn f():\n    «M10|s = \"a\"\n    g = fn () -> str:\n        return s\n»    _ = g()\n");
    // One that only reads is checked.
    for source in [
        "fn f():\n    x = [1]\n    g = fn () -> int:\n        return len(x)\n    _ = g()\n",
        "fn f(n: int):\n    g = fn (z: int) -> int:\n        return z + n\n    _ = g(1)\n",
        "fn f():\n    g = fn (write z: list[int]) -> unit:\n        z.append(1)\n    a = [1]\n    g(a)\n",
    ] {
        assert_eq!(left(source), [], "{source}");
    }
}

#[test]
fn a_method_of_a_component_leaves_the_method_out() {
    named(
        "component C:\n    v: int = 0\n    public fn get() -> int:\n        return «M6|self.v»\n",
    );
    named("component C:\n    v: int = 0\n    public write fn put():\n        «M6|self.v» = 1\n");
}

#[test]
fn only_the_first_place_of_a_function_is_named() {
    named("fn f(x: list[int]):\n    «defer print(1)»\n    unsafe:\n        pass\n    _ = None\n");
    named("fn f():\n    _ = «M6|None»\n    defer print(1)\n");
}

#[test]
fn a_function_with_nothing_unread_is_not_named() {
    for source in [
        "fn f():\n    pass\n",
        "fn f(n: int) -> int:\n    x = [n]\n    for a in x:\n        print(a)\n    return n\n",
        "record R:\n    a: int\nfn f(r: R) -> int:\n    return r.a\n",
    ] {
        assert_eq!(left(source), [], "{source}");
    }
    named("fn f():\n    pass\nfn g():\n    «defer print(1)»\nfn h():\n    pass\n");
}

const SINK: &str = "fn sink(x: list[int]):\n    «defer print(x)»\n";

#[test]
fn handing_an_owner_to_such_a_function_leaves_the_caller_out_too() {
    named(&format!("{SINK}fn top():\n    a = [1]\n    sink(«a»)\n"));
    named(&format!("{SINK}fn top():\n    a = [1]\n    sink(x=«a»)\n"));
    // On and on, until nothing changes.
    named(&format!(
        "fn top():\n    a = [1]\n    mid(«a»)\nfn mid(y: list[int]):\n    sink(«y»)\n{SINK}"
    ));
    named(
        "fn one(x: list[int], n: int):\n    if n > 0:\n        two(«x», n - 1)\nfn two(x: list[int], n: int):\n    «defer print(n)»\n    one(x, n)\n",
    );
}

#[test]
fn a_parameter_with_a_written_access_or_a_value_that_is_not_lent_says_enough() {
    for (param, argument) in [
        ("read x: list[int]", "a"),
        ("write x: list[int]", "a"),
        ("owned x: list[int]", "move a"),
    ] {
        named(&format!(
            "fn sink({param}):\n    «defer print(x)»\nfn top():\n    a = [1]\n    sink({argument})\n"
        ));
    }
    // A fresh value has no owner who could miss it, and a number is copied.
    named(&format!("{SINK}fn top():\n    sink([1])\n"));
    named("fn sink(x: int):\n    «defer print(x)»\nfn top():\n    n = 1\n    sink(n)\n");
}

#[test]
fn handing_an_owner_to_a_function_with_an_error_leaves_the_caller_out() {
    let source = "fn bad(x: list[int]):\n    y: str = 1\nfn top():\n    a = [1]\n    bad(a)\n";
    let file = Source::new(FILE, source);
    let parsed = syntax::parse(&file);
    let checked = check::check(&file, &parsed);
    assert_eq!(checked.diagnostics.len(), 1);
    // The function with the error has its message and is not in the list.
    let places: Vec<_> = checked
        .left_out()
        .iter()
        .map(|place| &source[place.range.start as usize..place.range.end as usize])
        .collect();
    assert_eq!(places, ["a"]);
}

#[test]
fn a_function_with_an_error_is_not_in_the_list() {
    let source = "fn f():\n    x: int = \"a\"\n    defer print(x)\nfn g():\n    defer print(1)\n";
    let file = Source::new(FILE, source);
    let parsed = syntax::parse(&file);
    let checked = check::check(&file, &parsed);
    assert_eq!(checked.diagnostics.len(), 1);
    assert_eq!(checked.left_out().len(), 1);
    let start = checked.left_out()[0].range.start as usize;
    assert!(start > source.find("fn g").unwrap());
}

#[test]
fn the_stage_of_types_gives_the_messages_of_names_and_types() {
    for source in [
        "fn f():\n    x: int = \"a\"\n",
        "fn f():\n    _ = y\n",
        "fn f():\n    a = [1]\n    b = a\n    _ = b\n",
    ] {
        let file = Source::new(FILE, source);
        let parsed = syntax::parse(&file);
        let codes = |checked: check::Checked| -> Vec<_> {
            checked.diagnostics.iter().map(|d| d.code).collect()
        };
        assert_eq!(
            codes(check::types(&file, &parsed)),
            codes(check::check(&file, &parsed)),
            "{source}"
        );
    }
}
