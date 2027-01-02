//! Accepted code without a type is named, so that no later pass guesses.
//! @spec FR-3
mod findings;
mod semantics;
mod support;
use report::Source;
use semantics::{Example, FILE};

/// Each undecided place of an accepted program, as its text and module.
fn undecided(text: &str) -> Vec<(std::ops::Range<usize>, &'static str)> {
    let source = Source::new(FILE, text);
    let parsed = syntax::parse(&source);
    assert!(parsed.diagnostics.is_empty(), "{text}");
    // These programs are about types: ownership has tests of its own.
    let checked = check::types(&source, &parsed);
    let codes: Vec<_> = checked.diagnostics.iter().map(|d| d.code).collect();
    assert!(codes.is_empty(), "{codes:?} in {text}");
    // The whole check goes on from the same list.
    let whole = check::check(&source, &parsed);
    assert_eq!(whole.undecided(), checked.undecided(), "{text}");
    checked
        .undecided()
        .iter()
        .map(|place| {
            (
                place.range.start as usize..place.range.end as usize,
                place.module,
            )
        })
        .collect()
}

fn nothing(source: &str) {
    assert_eq!(undecided(source), [], "{source}");
}

/// An example of the documentation or of the compiler passes the whole check.
fn example(text: &str) {
    nothing(text);
    let source = Source::new(FILE, text);
    let checked = check::check(&source, &syntax::parse(&source));
    let codes: Vec<_> = checked.diagnostics.iter().map(|d| d.code).collect();
    assert!(codes.is_empty(), "{codes:?} in {text}");
}

#[test]
fn the_examples_leave_nothing_open() {
    // The program of README.md, with the constant renamed so that it passes.
    let readme = include_str!("../../../README.md");
    let program = readme
        .split("```text\n")
        .nth(1)
        .unwrap()
        .split("```")
        .next()
        .unwrap()
        .replace("ROOM=20.0", "room=20.0")
        .replace("ROOM=area", "room=area");
    example(&program);
    example(include_str!("../../plan/src/thin.dusa"));
}

#[test]
fn every_form_of_this_module_has_its_type() {
    for source in [
        "record Walk:\n    step: int\ntype Id = u8\nalias Size = usize\nLIMIT: u8 = 200\nfn f(w: Walk, n: Size, t: tuple[int, str], d: dict[str, int]) -> int:\n    a = w.step\n    b = n\n    c = t[1]\n    e = d[\"a\"]\n    g = Id(LIMIT)\n    h = u8(g)\n    i = -h + 1 * 2 // 3\n    j = 1.5 if a > 0 else 2\n    k = not a == 1 and True\n    m: array[u8, 2] = [1, 2]\n    o = m[to 1]\n    return a\n",
        "fn twice(n: int) -> int = n * 2\nfn make() -> fn(int) -> int = twice\nfn f(xs: list[int], s: str):\n    total = 0\n    for i in 0 to 10:\n        total += i\n    for (a, b) in [(1, s)]:\n        print(a, b)\n    v = loop:\n        if total > 3:\n            break total\n        break 0\n    y = make()(v)\n    z = [twice(x) for x in xs if x > 0]\n    z.append(len(z))\n    p, q = y, s\n    match p:\n        case 0:\n            pass\n        case n:\n            print(n)\n    w = fn() -> int:\n        return y\n    e = []\n    e.append(q)\n    print(max(1, p), byte_len(s), e[0] + s)\n",
    ] {
        nothing(source);
    }
}

#[test]
fn a_bare_empty_list_does_not_hide_a_conflict() {
    for source in ["fn f():\n    _ = [[], 1]\n", "fn f():\n    _ = [[[]], 1]\n"] {
        let found = findings::report(source, 1);
        assert_eq!(found[0].code(), "M2008", "{source}");
    }
}

/// The marked form is the one place that a later module types.
fn later(marked: &str, modules: &[&str]) {
    let example = Example::new(marked);
    let found = undecided(&example.source);
    assert_eq!(found.len(), 1, "{found:?} in {marked}");
    assert_eq!(found[0].0, example.primary[0], "{marked}");
    assert!(modules.contains(&found[0].1), "{} in {marked}", found[0].1);
}

#[test]
fn a_method_of_a_record_waits_for_aggregates() {
    later(
        "component C:\n    n: int\n    fn size() -> int:\n        return 1\nfn f(c: C):\n    «c.size()»\n",
        &["M6"],
    );
}

#[test]
fn a_generic_call_waits_for_generics() {
    later("fn id[T](x: T) -> T = x\nfn f():\n    «id(3)»\n", &["M7"]);
}

#[test]
fn a_form_of_the_library_waits_until_it_has_its_type() {
    nothing("fn f(text: str):\n    text.split(\",\")\n");
    later("fn f(d: dict[str, int]):\n    «d.keys()»\n", &["M11"]);
    later("fn f(xs: list[float]):\n    «mean(xs)»\n", &["M8"]);
}

#[test]
fn an_overloaded_call_waits_for_overloads() {
    later(
        "fn g(x: int) -> int = x\nfn g(x: str) -> str = x\nfn f():\n    «g(1)»\n",
        &["M10"],
    );
}

#[test]
fn a_tensor_waits_for_tensors() {
    later("fn f():\n    «tensor.zeros[f32]((2,))»\n", &["M12"]);
}
