//! Members, calls, indices, loops and conversions of later types wait for their module.
//! @spec FR-3, FR-54, NFR-2
mod findings;
mod places;
mod semantics;
mod support;
use findings::at;
use places::{later, waits_for};

/// A function with these parameters and this one line, after the declarations.
fn program(declarations: &str, parameters: &str, line: &str) -> String {
    let mut source = format!("{declarations}fn f{parameters}:\n");
    for part in line.lines() {
        source.push_str(&format!("    {part}\n"));
    }
    source
}

/// Each expression gets no message and is left to `module`.
fn values(declarations: &str, parameters: &str, expressions: &[&str], module: &str) {
    for expression in expressions {
        let line = format!("_ = «{expression}»");
        later(&program(declarations, parameters, &line), module);
    }
}

/// Each line gets no message, and something in it is left to `module`.
fn lines(declarations: &str, parameters: &str, lines: &[&str], module: &str) {
    for line in lines {
        waits_for(&program(declarations, parameters, line), &[module]);
    }
}

/// Each marked line stays rejected with this code.
fn refused(declarations: &str, parameters: &str, code: &str, lines: &[&str]) {
    for line in lines {
        at(&program(declarations, parameters, line), &[code]);
    }
}

const SERVER: &str = "trait Database:\n    write fn connect()\n\ntrait Network:\n    write fn connect()\n\ncomponent Server implements Database, Network:\n    use Database.connect\n\n    Database:\n        fn connect():\n            print(\"Database connected\")\n\n    Network:\n        fn connect():\n            print(\"Network connected\")\n\n";

#[test]
fn a_method_named_through_its_trait_waits_for_traits() {
    lines(
        SERVER,
        "(server: Server)",
        &["server.Network.connect()", "server.Database.connect()"],
        "M10",
    );
    refused(
        SERVER,
        "(server: Server)",
        "M2009",
        &["server.«Nowhere».connect()"],
    );
}

#[test]
fn type_parameters_wait_for_generics() {
    let parameters = "[T](a: T)";
    values(
        "",
        parameters,
        &[
            "a.size", "a.size()", "a[0]", "a()", "len(a)", "f32(a)", "int(a)",
        ],
        "M7",
    );
    lines(
        "",
        parameters,
        &["a.close()", "for x in a:\n    print(x)"],
        "M7",
    );
    lines("", parameters, &["x, y = a"], "M7");
}

#[test]
fn a_refinement_is_used_as_its_base() {
    let name = "type Name: str:\n    where len(value) >= 3\n";
    lines(
        name,
        "(name: Name)",
        &["_ = len(name)", "_ = name.lower()"],
        "M6",
    );
    refused(name, "(name: Name)", "M2009", &["name.«nope»()"]);
    refused(name, "(name: Name)", "M2018", &["_ = «name»[0]"]);
    refused(name, "(name: Name)", "M2034", &["x, y = «name»"]);
}

#[test]
fn a_union_waits_for_aggregates() {
    let parameters = "(u: list[int] | str)";
    values("", parameters, &["u[0]", "len(u)", "u.size"], "M6");
    lines("", parameters, &["for x in u:\n    print(x)"], "M6");
}

#[test]
fn an_option_is_used_as_its_inner_type() {
    values("", "(o: list[int]?)", &["o[0]", "len(o)"], "M6");
    lines("", "(o: list[int]?)", &["for x in o:\n    print(x)"], "M6");
    lines("", "(o: tuple[int, str]?)", &["a, b = o"], "M6");
    refused("", "(o: int?)", "M2018", &["_ = «o»[0]"]);
    refused("", "(o: int?)", "M2018", &["for x in «o»:\n    pass"]);
    refused("", "(o: int?)", "M2009", &["o.«nope»"]);
    refused("", "(o: int?)", "M2034", &["a, b = «o»"]);
}

#[test]
fn tensors_wait_for_their_module() {
    let parameters = "(t: tensor[f32, (4,)])";
    values(
        "",
        parameters,
        &[
            "t[0]",
            "len(t)",
            "t.size",
            "sum(t)",
            "max(t, t)",
            "is_close(t, t)",
        ],
        "M12",
    );
    lines(
        "",
        parameters,
        &["for x in t:\n    print(x)", "a, b = t"],
        "M12",
    );
}

#[test]
fn a_component_that_can_be_iterated_waits_for_traits() {
    for method in ["fn iter() -> list[int] = [1]", "fn next() -> int? = None"] {
        let count = format!("component Count:\n    n: int\n    {method}\n\n");
        lines(&count, "(c: Count)", &["for x in c:\n    print(x)"], "M10");
    }
    let record = "record R:\n    n: int\n";
    refused(record, "(r: R)", "M2018", &["for x in «r»:\n    pass"]);
    refused(
        "component C:\n    n: int\n",
        "(c: C)",
        "M2018",
        &["for x in «c»:\n    pass"],
    );
}

#[test]
fn a_record_is_indexed_only_with_a_declared_operator() {
    let index = "@operator(\"[]\")\nfn at(a: P, i: int) -> int = i\nrecord P:\n    x: int\n";
    let plus = "@operator(\"+\")\nfn add(a: P, b: P) -> P = a\nrecord P:\n    x: int\n";
    values(index, "(p: P)", &["p[0]"], "M10");
    refused(index, "(p: P)", "M2034", &["a, b = «p»"]);
    refused(plus, "(p: P)", "M2018", &["_ = «p»[0]"]);
    refused(
        "record P:\n    x: int\n",
        "(p: P)",
        "M2025",
        &["_ = len(«p»)"],
    );
    refused("", "(s: str)", "M2034", &["a, b = «s»"]);
}

#[test]
fn pointers_handles_locks_and_trait_objects_wait() {
    values("", "(p: ptr[int])", &["p[0]"], "M7");
    lines(
        "",
        "(s: shared[list[int]])",
        &["for x in s:\n    print(x)"],
        "M11",
    );
    values("", "(s: shared[list[int]])", &["s[0]", "len(s)"], "M11");
    values("", "(a: atomic[int])", &["a.load()"], "M14");
    values("trait T:\n    fn go()\n", "(t: dyn T)", &["t.go()"], "M10");
}

#[test]
fn imported_types_wait_for_packages() {
    let import = "from lib import C\n";
    values(
        import,
        "(c: C)",
        &["c()", "len(c)", "c.go()", "c[0]", "f32(c)"],
        "M9",
    );
    lines(
        import,
        "(c: C)",
        &["for x in c:\n    print(x)", "a, b = c"],
        "M9",
    );
}
