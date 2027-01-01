//! `in`, `not in` and `is_empty` are checked against the type they look into.
//! @spec FR-3, FR-4, NFR-2
mod findings;
mod occurrences;
mod places;
mod semantics;
mod support;
use findings::at;
use occurrences::types;
use places::waits_for;
use semantics::accepts;

const PARAMETERS: &str = "fn f(xs: list[int], view: slice[int], fixed: array[int, 3], held: buffer[int], seen: set[int], raw: bytes, table: dict[str, int], small: list[u8], wide: list[f32], names: list[str], n: int, s: str):\n";

fn body(lines: &str) -> String {
    let mut source = String::from(PARAMETERS);
    for line in lines.lines() {
        source.push_str(&format!("    {line}\n"));
    }
    source
}

#[test]
fn every_container_takes_its_element() {
    for test in [
        "n in xs",
        "n in view",
        "n in fixed",
        "n in held",
        "n in seen",
        "65 in raw",
        "s in table",
        "\"a\" in names",
        "s not in names",
        "n not in xs",
        "0 <= n in xs",
    ] {
        accepts(&body(&format!("b: bool = {test}")));
    }
    at(&body("«t»: str = n in xs"), &["M2030"]);
}

#[test]
fn a_literal_takes_the_type_of_an_element() {
    types(&body("_ = «1» in small\n_ = «1.5» in wide"), &["u8", "f32"]);
    types(&body("_ = «7» not in raw"), &["u8"]);
}

#[test]
fn only_a_container_can_be_looked_into() {
    for test in [
        "1 «in» 2",
        "1 «not in» 2",
        "n «in» n",
        "n «in» True",
        "n «in» (1, 2)",
    ] {
        at(&body(&format!("_ = {test}")), &["M2014"]);
    }
    at(
        "record P:\n    x: int\nfn f(p: P):\n    _ = 1 «in» p\n",
        &["M2014"],
    );
}

#[test]
fn a_wrong_element_is_rejected_at_the_operator() {
    for test in [
        "\"a\" «in» xs",
        "\"a\" «not in» seen",
        "1 «in» table",
        "s «in» raw",
        "n «in» names",
        "xs «in» xs",
    ] {
        at(&body(&format!("_ = {test}")), &["M2014"]);
    }
    let found = at(&body("_ = \"a\" «in» xs"), &["M2014"]);
    for part in ["str", "list[i64]"] {
        assert!(found[0].words().contains(part), "{}", found[0].words());
    }
    at(&body("_ = 0 <= n «in» names"), &["M2014"]);
}

#[test]
fn an_open_list_is_checked_when_it_settles() {
    at(&body("x = []\n_ = \"a\" «in» x\nx.append(1)"), &["M2014"]);
    accepts(&body("x = []\n_ = n in x\nx.append(1)"));
}

#[test]
fn looking_into_a_text_or_a_range_waits_for_a_later_module() {
    waits_for("fn f(s: str):\n    _ = \"a\" in s\n", &["M8"]);
    waits_for("fn f(n: int):\n    _ = n in 0 to 10\n", &["M11"]);
    at("fn f():\n    _ = 1 «in» 2\n", &["M2014"]);
}

#[test]
fn a_later_type_is_left_to_its_module() {
    waits_for("fn f(t: tensor[f32, (4,)]):\n    _ = 1.0 in t\n", &["M12"]);
    waits_for("fn f(u: int | str):\n    _ = 1 in u\n", &["M6"]);
    waits_for("fn f[T](t: T):\n    _ = 1 in t\n", &["M7"]);
    waits_for("fn f(o: list[int]?):\n    _ = 1 in o\n", &["M6"]);
    at("fn f(o: int?):\n    _ = 1 «in» o\n", &["M2014"]);
}

#[test]
fn the_test_for_emptiness_takes_no_argument() {
    for source in [
        "fn f(x: list[int]):\n    b: bool = x.is_empty(«1»)\n",
        "fn f(x: set[int]):\n    b: bool = x.is_empty(«1»)\n",
        "fn f(x: dict[str, int]):\n    b: bool = x.is_empty(«1»)\n",
    ] {
        let found = at(source, &["M2024"]);
        assert!(found[0].words().contains("is_empty"), "{source}");
    }
    accepts(
        "fn f(x: list[int], y: set[int], z: dict[str, int]):\n    b: bool = x.is_empty() or y.is_empty() or z.is_empty()\n",
    );
}
