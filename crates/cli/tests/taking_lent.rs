//! M4.3.4: what is only lent cannot be taken (D-48).
//! A captured value has no case: every closure that takes one is left out (M4.2.3).
//! @spec FR-11, FR-12, NFR-2
mod ownership;
mod semantics;
mod support;

use ownership::{help, passes, rejects, report, says, words};
use serde_json::json;

const LOAD: &str = "fn load() -> list[list[int]]:\n    return [[1]]\n";

fn function(params: &str, lines: &str) -> String {
    let mut source = format!("fn f({params}):\n");
    for line in lines.lines() {
        source.push_str(&format!("    {line}\n"));
    }
    source
}

#[test]
fn the_message_of_an_element_is_the_planned_one() {
    let source = "fn main():\n    names = [\"Ada\"]\n    first = names[0]\n";
    let (plain, values) = report(source, 1);
    assert_eq!(
        plain,
        "error[M3107]: Cannot move names[0] out of names\n  --> main.dusa:3:13\n   |\n 3 |     first = names[0]\n   |             ^^^^^^^^\n  collection  main.dusa:2:5  names = [\"Ada\"]\n  cause: Indexing lends the element. It still belongs to names.\n  help: Use first = names[0].copy() to keep an independent copy.\n"
    );
    let place = |line, column, offset, end_column, end_offset| json!({"file":"main.dusa","start":{"line":line,"column":column,"offset":offset},"end":{"line":line,"column":end_column,"offset":end_offset}});
    assert_eq!(
        values[0],
        json!({"schema":1,"kind":"diagnostic","code":"M3107","severity":"error",
            "message":"Cannot move names[0] out of names",
            "cause":"Indexing lends the element. It still belongs to names.",
            "span":place(3, 13, 43, 21, 51),
            "related":[{"label":"collection","span":place(2, 5, 15, 10, 20)}],
            "help":[{"message":"Use first = names[0].copy() to keep an independent copy.","edits":[]}]})
    );
    passes(
        "fn main():\n    names = [\"Ada\"]\n    first = names[0].copy()\n    print(names)\n    print(first)\n",
    );
}

#[test]
fn an_owner_does_not_leave_a_collection_by_its_index() {
    for (take, place) in [
        ("b = «names[i]»", "names[i]"),
        ("b = [«names[0]»]", "names[0]"),
        ("b = («names[0]», 1)", "names[0]"),
        ("_ = «names[0]»", "names[0]"),
        ("b = move «names[0]»", "names[0]"),
        ("eat(move «names[0]»)", "names[0]"),
        ("drop(«names[0]»)", "names[0]"),
        ("all.append(«names[0]»)", "names[0]"),
        ("all[0] = «names[0]»", "names[0]"),
        ("b = «names[-1]»", "names[-1]"),
        ("b = (\n        «names[0]»\n    )", "names[0]"),
    ] {
        let value = rejects(
            &format!(
                "fn eat(owned s: str):\n    pass\n{}",
                function(
                    "‹collection|names›: list[str], i: int, write all: list[str]",
                    take
                )
            ),
            "M3107",
            &["collection"],
        );
        assert_eq!(
            value["message"],
            format!("Cannot move {place} out of names")
        );
        assert_eq!(
            value["cause"],
            "Indexing lends the element. It still belongs to names."
        );
    }
    // Out of a dictionary, out of a field and at two levels.
    let value = rejects(
        &function("‹collection|d›: dict[str, str]", "b = «d[\"a\"]»"),
        "M3107",
        &["collection"],
    );
    assert_eq!(value["message"], "Cannot move d[\"a\"] out of d");
    let value = rejects(
        &function("‹collection|g›: list[list[str]]", "b = «g[0][1]»"),
        "M3107",
        &["collection"],
    );
    assert_eq!(value["message"], "Cannot move g[0][1] out of g");
    // Reading it, copying it and a copyable element need nothing.
    passes(&function(
        "names: list[str], ns: list[int]",
        "print(names[0])\nb = names[0].copy()\nn = ns[0]\nc = len(names[0])\nd = names[0] + \"x\"",
    ));
}

#[test]
fn a_swap_of_two_elements_names_swap() {
    let value = rejects(
        &function(
            "write ‹collection|a›: list[str], i: int, j: int",
            "a[i], a[j] = «a[j]», a[i]",
        ),
        "M3107",
        &["collection"],
    );
    says(
        &value,
        "Cannot move a[j] out of a",
        "Indexing lends the element. It still belongs to a.",
        &["Use a.swap(i, j) to exchange the two elements."],
    );
    passes(&function(
        "write a: list[str], i: int, j: int",
        "a.swap(i, j)",
    ));
    // Copyable elements are exchanged as written.
    passes(&function(
        "write a: list[int], i: int, j: int",
        "a[i], a[j] = a[j], a[i]",
    ));
}

#[test]
fn a_row_that_is_changed_later_is_changed_in_the_matrix() {
    let value = rejects(
        &function(
            "write ‹collection|matrix›: list[list[int]], i: int, j: int, v: int",
            "row = «matrix[i]»\nrow[j] = v",
        ),
        "M3107",
        &["collection"],
    );
    assert_eq!(
        help(&value),
        ["To change the original row, assign directly to matrix[i][j], as in matrix[i][j] = v."]
    );
    passes(&function(
        "write matrix: list[list[int]], i: int, j: int, v: int",
        "matrix[i][j] = v",
    ));
}

#[test]
fn a_loop_over_an_existing_collection_lends_its_elements() {
    for (head, iterable) in [
        ("for ‹loop variable|row› in ‹iterable|rows›:", "rows"),
        (
            "for ‹loop variable|row› in ‹iterable|rows[0 to 2]›:",
            "rows[0 to 2]",
        ),
        ("for ‹loop variable|row› in (‹iterable|rows›):", "rows"),
    ] {
        let value = rejects(
            &function("", &format!("rows = [[1], [2]]\n{head}\n    b = «row»")),
            "M3107",
            &["loop variable", "iterable"],
        );
        assert_eq!(
            value["message"], "Cannot move row out of rows",
            "{iterable}"
        );
        assert_eq!(value["cause"], "The loop lends each row to the loop body.");
        let helps = help(&value);
        assert_eq!(helps[0], "Use row.copy() for an independent copy.");
        let given = "Use for row in move rows to take each row. You cannot use rows afterward.";
        if iterable == "rows" {
            assert_eq!(helps, [helps[0].as_str(), given]);
        } else {
            // A view cannot be given up.
            assert_eq!(helps.len(), 1, "{helps:?}");
        }
    }
    // A parameter that only reads cannot be given up either.
    let value = rejects(
        &function(
            "rows: list[list[int]]",
            "for ‹loop variable|row› in ‹iterable|rows›:\n    b = «row»",
        ),
        "M3107",
        &["loop variable", "iterable"],
    );
    assert_eq!(help(&value), ["Use row.copy() for an independent copy."]);
    // A view lends also when it is fresh.
    let value = rejects(
        &format!(
            "{LOAD}{}",
            function(
                "",
                "for ‹loop variable|row› in ‹iterable|load()[0 to 1]›:\n    b = «row»"
            )
        ),
        "M3107",
        &["loop variable", "iterable"],
    );
    assert_eq!(help(&value), ["Use row.copy() for an independent copy."]);
}

#[test]
fn a_loop_over_a_fresh_or_moved_collection_hands_its_elements_over() {
    passes(&function(
        "",
        "rows = [[1]]\nfor row in move rows:\n    b = row",
    ));
    passes(&format!(
        "{LOAD}{}",
        function("", "for row in load():\n    b = row")
    ));
    passes(&function("", "for row in [[1], [2]]:\n    b = row"));
    passes(&function(
        "",
        "rows = [[1]]\nfor row in rows.copy():\n    b = row\nprint(rows)",
    ));
    passes(&function(
        "",
        "rows = [[1]]\nfor row in rows:\n    b = row.copy()\nprint(rows)",
    ));
}

#[test]
fn each_clause_of_a_comprehension_follows_the_same_rules() {
    for comprehension in [
        "_ = [«row» for ‹loop variable|row› in ‹iterable|rows›]",
        "_ = [(«row», n) for n in 0 to 2 for ‹loop variable|row› in ‹iterable|rows›]",
        "_ = [x for ‹loop variable|row› in ‹iterable|rows› for x in [«row»]]",
    ] {
        let value = rejects(
            &function("rows: list[list[int]]", comprehension),
            "M3107",
            &["loop variable", "iterable"],
        );
        assert_eq!(value["message"], "Cannot move row out of rows");
    }
    passes(&format!(
        "{LOAD}{}",
        function(
            "rows: list[list[int]]",
            "a = [row for row in load()]\nb = [row.copy() for row in rows]\nc = [len(row) for row in rows]"
        )
    ));
    passes(&function(
        "",
        "rows = [[1]]\na = [row for row in move rows]",
    ));
}

#[test]
fn a_lent_variable_cannot_be_replaced() {
    let value = rejects(
        &function(
            "lines: list[str]",
            "for ‹loop variable|line› in ‹iterable|lines›:\n    «line» = line.strip()",
        ),
        "M3107",
        &["loop variable", "iterable"],
    );
    says(
        &value,
        "Cannot assign to lent loop variable line",
        "The loop lends line but does not let you replace it.",
        &["Use a new name, as in trimmed = line.strip()."],
    );
    passes(&function(
        "lines: list[str]",
        "for line in lines:\n    trimmed = line.strip()\n    print(trimmed)",
    ));
    let value = rejects(
        &function(
            "",
            "rows = [[1]]\nfor ‹loop variable|row› in ‹iterable|rows›:\n    «row» = [1]",
        ),
        "M3107",
        &["loop variable", "iterable"],
    );
    assert_eq!(value["message"], "Cannot assign to lent loop variable row");
    assert!(help(&value)[0].starts_with("Use a new name"), "{value}");
}

#[test]
fn a_change_through_a_lent_element_changes_the_collection() {
    passes(&function(
        "",
        "rows = [[1]]\nfor row in rows:\n    row.append(1)\n    row[0] = 2\nprint(rows)",
    ));
    for word in ["write", "owned"] {
        passes(&function(
            &format!("{word} rows: list[list[int]]"),
            "for row in rows:\n    row.append(1)",
        ));
    }
    for change in ["«row».append(1)", "«row[0]» = 2", "«row[0]» += 2"] {
        let value = rejects(
            &function(
                "‹parameter|rows›: list[list[int]]",
                &format!("for ‹loop variable|row› in rows:\n    {change}"),
            ),
            "M3106",
            &["parameter", "loop variable"],
        );
        assert_eq!(value["message"], "Cannot change rows through row");
        let helps = help(&value);
        assert!(
            helps.iter().any(|line| line.contains("write rows"))
                && helps.iter().any(|line| line.contains("owned rows"))
                && !helps.iter().any(|line| line.contains("copy rows")),
            "{helps:?}"
        );
    }
}

#[test]
fn a_key_and_an_element_of_a_set_are_read_only() {
    for (params, cause) in [
        (
            "write ‹iterable|d›: dict[tuple[int, str], int]",
            "Dictionary keys are read-only.",
        ),
        (
            "write ‹iterable|d›: set[tuple[int, str]]",
            "Set elements are read-only.",
        ),
    ] {
        // The iterable is marked at its use, so the parameter's mark comes off.
        let params = params.replace("‹iterable|d›", "d");
        let value = rejects(
            &function(
                &params,
                "for ‹loop variable|key› in ‹iterable|d›:\n    «key[0]» = 1",
            ),
            "M3107",
            &["loop variable", "iterable"],
        );
        says(
            &value,
            "Cannot change key",
            cause,
            &["Store the changed value in a new local variable."],
        );
    }
}

#[test]
fn a_change_of_a_copied_element_would_be_lost() {
    let points = "record V:\n    x: float\n";
    let value = rejects(
        &format!(
            "{points}{}",
            function(
                "write points: list[V]",
                "for ‹copied here|p› in points:\n    «p.x» = 0.0"
            )
        ),
        "M3106",
        &["copied here"],
    );
    says(
        &value,
        "Cannot change p.x on a copy of a loop element",
        "Changing p.x would leave points unchanged.",
        &["Loop over indices and assign to points[i].x, as in points[i].x = 0.0."],
    );
    passes(&format!(
        "{points}{}",
        function(
            "write points: list[V]",
            "for i in 0 to len(points):\n    points[i].x = 0.0"
        )
    ));
    // The copy itself is an ordinary local.
    passes(&function(
        "ns: list[int]",
        "for q in ns:\n    q += 1\n    print(q)\n    q = 0",
    ));
    passes(&format!(
        "{points}{}",
        function(
            "points: list[V]",
            "for p in points:\n    p = V(1.0)\n    print(p.x)"
        )
    ));
}

#[test]
fn a_field_or_a_constant_is_not_taken() {
    let value = rejects(
        "record P:\n    name: str\nfn f(‹parameter|p›: P):\n    name = «p.name»\n",
        "M3107",
        &["parameter"],
    );
    assert_eq!(value["message"], "Cannot move p.name out of parameter p");
    assert_eq!(
        value["cause"],
        "Taking a field does not give this function ownership of p."
    );
    assert_eq!(
        help(&value),
        [
            "Use p.name.copy() for an independent copy.",
            "Use owned p to take the whole record from the caller."
        ]
    );
    for take in [
        "a = «TITLE»",
        "a = [«TITLE»]",
        "a = move «TITLE»",
        "eat(move «TITLE»)",
    ] {
        let value = rejects(
            &format!(
                "‹constant|TITLE›: str = \"t\"\nfn eat(owned s: str):\n    pass\n{}",
                function("", take)
            ),
            "M3107",
            &["constant"],
        );
        says(
            &value,
            "Cannot move constant TITLE",
            "A constant must keep its value.",
            &["Use TITLE.copy() for an independent copy."],
        );
    }
    passes(
        "TITLE: str = \"t\"\nN: int = 2\nfn f():\n    print(TITLE)\n    a = TITLE.copy()\n    n = N\n",
    );
}

#[test]
fn the_result_of_max_and_min_is_lent() {
    for function_name in ["max", "min"] {
        let call = format!("{function_name}(names)");
        let value = rejects(
            &function("‹input|names›: list[str]", &format!("best = «{call}»")),
            "M3107",
            &["input"],
        );
        says(
            &value,
            &format!("Cannot move the result of {call}"),
            &format!("{function_name} lends the selected value."),
            &[&format!(
                "Use best = {call}.copy() for an independent copy."
            )],
        );
        passes(&function(
            "names: list[str]",
            &format!("best = {call}.copy()\nprint({call})\nprint(best)"),
        ));
    }
    let value = rejects(
        &function("‹input|a›: str, ‹input|b›: str", "best = «max(a, b)»"),
        "M3107",
        &["input", "input"],
    );
    assert_eq!(value["message"], "Cannot move the result of max(a, b)");
    passes(&function(
        "ns: list[int]",
        "best = max(ns)\nlow = min(1, 2)\nprint(best + low)",
    ));
}

#[test]
fn no_help_suggests_remove() {
    for source in [
        function("write names: list[str]", "b = names[0]"),
        function("write names: list[str]", "for n in names:\n    b = n"),
        function(
            "write rows: list[list[int]]",
            "row = rows[0]\nrow.append(1)",
        ),
    ] {
        let (_, values) = report(&source, 1);
        let said = words(&values[0]);
        assert!(!said.contains("remove"), "{said}");
    }
}
