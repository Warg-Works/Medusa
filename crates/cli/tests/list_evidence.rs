//! Every empty list takes its element type from all of its uses.
//! @spec FR-3, NFR-2
mod findings;
mod occurrences;
mod places;
mod semantics;
mod support;
use findings::{at, report};
use occurrences::types;
use places::{later, undecided};
use semantics::{Example, accepts};

const DECLARATIONS: &str = "record P:\n    xs: list[int]\n\nenum E:\n    A\n    B(xs: list[int])\n\nfn id[T](x: T) -> T = x\nfn g[T](a: list[T]) -> int = 1\nfn h(a: list[int]) -> int = 1\nfn h(a: str) -> int = 2\nfn less(a: int, b: int) -> bool = a < b\n";

fn body(lines: &str) -> String {
    let mut source = format!("{DECLARATIONS}fn f():\n");
    for line in lines.lines() {
        source.push_str(&format!("    {line}\n"));
    }
    source
}

#[test]
fn a_nested_empty_list_takes_evidence_from_its_element() {
    accepts(&body("x = [[]]\nx[0].append(1)"));
    accepts(&body("x = [[]]\nx.append([1])"));
    accepts("fn f() -> list[list[int]]:\n    x = [[]]\n    return x\n");
    types(
        &body("«x» = [[]]\nx[0].append(1)\n_ = «x»"),
        &["list[list[i64]]", "list[list[i64]]"],
    );
    types(
        &body("x = []\nx.append([])\nx[0].append(\"s\")\n_ = «x»"),
        &["list[list[str]]"],
    );
}

#[test]
fn each_empty_list_without_a_name_has_its_own_element() {
    for lines in [
        "a, b = [], []\na.append(1)\nb.append(\"s\")",
        "(a, b) = ([], 1)\na.append(2)",
        "(a, b) = ([], [])\na.append(2)\nb.append(\"s\")",
    ] {
        accepts(&body(lines));
    }
    types(
        &body("a, b = [], []\na.append(1)\nb.append(\"s\")\n_ = «a»\n_ = «b»"),
        &["list[i64]", "list[str]"],
    );
}

#[test]
fn a_later_conflict_is_reported() {
    for lines in [
        "x = [[]]\nx[0].append(1)\nx[0].append(«\"a\"»)",
        "a, b = [], []\na.append(1)\nb.append(1)\na.append(«\"x\"»)",
        "(a, b) = ([], 1)\na.append(1)\na.append(«\"x\"»)",
    ] {
        let found = at(&body(lines), &["M2008"]);
        assert!(!found[0].related.is_empty(), "{lines}");
    }
    let found = at(&body("x = []\nx.append([])\nx.append(«1»)"), &["M2008"]);
    assert!(!found[0].words().contains('?'), "{}", found[0].words());
}

/// `x` gets no message and is left to one of `modules`, as its later read shows.
fn undecided_list(lines: &str, modules: &[&str]) {
    let example = Example::new(&body(&format!("x = []\n{lines}\n_ = «x»")));
    let found = undecided(&example.source);
    assert!(
        found
            .iter()
            .any(|(range, module)| *range == example.primary[0] && modules.contains(module)),
        "x not left to {modules:?}: {found:?} in {}",
        example.source
    );
}

#[test]
fn an_undecided_use_is_no_missing_evidence() {
    undecided_list("x.append(id(3))", &["M7"]);
    undecided_list("x.extend(id([1]))", &["M7"]);
    undecided_list("x.insert(0, id(3))", &["M7"]);
    undecided_list("x.sort_by(less)", &["M10"]);
    undecided_list("_ = P(x)", &["M6"]);
    undecided_list("_ = g(x)", &["M7"]);
    undecided_list("_ = h(x)", &["M10"]);
    for lines in ["_ = P([])", "_ = Some([])", "_ = E.B([])"] {
        places::waits_for(&body(lines), &["M6"]);
    }
    places::waits_for(&body("_ = g([])"), &["M7"]);
    places::waits_for(&body("_ = h([])"), &["M10"]);
    later(&body("_ = «id([])»"), "M7");
}

#[test]
fn typed_evidence_wins_wherever_it_stands() {
    for lines in [
        "x = []\nx.append(id(3))\nx.append(\"a\")\n«n»: int = x[0]",
        "x = []\nx.append(\"a\")\nx.append(id(3))\n«n»: int = x[0]",
        "x = []\n_ = P(x)\nx.append(\"a\")\n«n»: int = x[0]",
        "x = []\nx.append(id(3))\nx.extend([\"a\"])\n«n»: int = x[0]",
        "x = []\nx.append(id(3))\nx.insert(0, \"a\")\n«n»: int = x[0]",
    ] {
        let found = at(&body(lines), &["M2030"]);
        assert!(found[0].words().contains("str"), "{}", found[0].words());
    }
}

#[test]
fn a_list_without_any_use_stays_without_a_type() {
    for lines in ["_ = []", "x = []", "x = []\n_ = len(x)"] {
        let found = report(&body(lines), 1);
        assert_eq!(found[0].code(), "M2007", "{lines}");
    }
}
