//! Results, defaults, arms, list items and appends pass their type to literals.
//! @spec FR-3, FR-4, NFR-2
mod occurrences;
mod semantics;
mod support;
use occurrences::types;
use report::Source;
use semantics::{Example, FILE, accepts, body, rejects};

const OVER: &str = "200 + 100 exceeds the u8 maximum of 255";
const OVER_I64: &str = "9223372036854775807 + 1 exceeds the i64 maximum of 9223372036854775807";

/// One program for each place that takes its value's type from outside,
/// without the direct arguments of `append`.
fn places(ty: &str, value: &str) -> Vec<String> {
    vec![
        format!("fn f() -> {ty} = {value}\n"),
        format!("fn f() -> {ty}:\n    return {value}\n"),
        format!("fn f(flag: bool) -> {ty}:\n    if flag:\n        return {value}\n    return 0\n"),
        format!("fn f(x: {ty} = {value}):\n    pass\n"),
        format!("fn f(flag: bool):\n    x: {ty} = {value} if flag else 0\n"),
        format!("fn f(flag: bool):\n    x: {ty} = 0 if flag else {value}\n"),
        format!("fn f(flag: bool) -> {ty} = 0 if flag else {value}\n"),
        format!("fn f(a: bool, b: bool) -> {ty} = 0 if a else 1 if b else {value}\n"),
        format!("fn f(flag: bool):\n    x: {ty} = ({value} if flag else 0) + 1\n"),
        body(&format!("x: list[{ty}] = [1, {value}]")),
        body(&format!("x: list[list[{ty}]] = [[1], [{value}]]")),
        format!("fn f() -> list[{ty}] = [{value}]\n"),
        format!("fn f(x: list[{ty}] = [{value}]):\n    pass\n"),
        format!("fn f(flag: bool) -> list[{ty}] = [0] if flag else [{value}]\n"),
        format!("fn f(flag: bool):\n    x: list[{ty}] = [0 if flag else {value}]\n"),
    ]
}

/// One program for each way in which `append` knows the element type, with the
/// value inside a larger argument or as the argument itself.
fn appends(ty: &str, value: &str) -> Vec<String> {
    vec![
        body(&format!("x: list[{ty}] = []\nx.append({value})")),
        format!("fn f(x: list[{ty}]):\n    x.append({value})\n"),
        format!("fn f(n: {ty}):\n    x = []\n    x.append(n)\n    x.append({value})\n"),
        format!("fn f(n: {ty}):\n    x = [n]\n    x.append({value})\n"),
        body(&format!("x: list[list[{ty}]] = []\nx.append([{value}])")),
        format!("fn f(x: list[list[{ty}]]):\n    x[0].append({value})\n"),
        format!(
            "record Box:\n    items: list[{ty}]\n\nfn f(box: Box):\n    box.items.append({value})\n"
        ),
        format!("fn f(x: list[{ty}], flag: bool):\n    x.append({value} if flag else 0)\n"),
    ]
}

/// The type at each marked token, whatever else the check has to say about the
/// program: these operations get their own rules in other tasks.
fn literal_types(marked: &str, expected: &str) {
    let example = Example::new(marked);
    let source = Source::new(FILE, &example.source);
    let parsed = syntax::parse(&source);
    assert!(parsed.diagnostics.is_empty(), "invalid fixture: {marked}");
    let checked = check::check(&source, &parsed);
    assert!(!example.primary.is_empty());
    for range in &example.primary {
        assert_eq!(
            checked.type_at(range.start as u32),
            Some(expected),
            "{marked} at {}",
            range.start
        );
    }
}

#[test]
fn a_value_wider_than_the_default_is_accepted_in_each_place() {
    for (ty, value) in [
        ("i128", "9223372036854775807 + 1"),
        ("i128", "9223372036854775808"),
        ("u64", "18446744073709551614 + 1"),
    ] {
        for source in places(ty, value).into_iter().chain(appends(ty, value)) {
            accepts(&source);
        }
    }
    for value in [
        "(9223372036854775807 + 1)",
        "+(9223372036854775807 + 1)",
        "-(9223372036854775807 + 2)",
        "-9223372036854775808 - 1",
        "3037000500 * 3037000500",
        "1 + (9223372036854775807 * 2) - 1",
    ] {
        accepts(&format!("fn f() -> i128 = {value}\n"));
        accepts(&format!("fn f() -> i128:\n    return {value}\n"));
        accepts(&body(&format!("x: list[i128] = []\nx.append({value})")));
        accepts(&body(&format!("x: list[i128] = [{value}]")));
    }
}

#[test]
fn each_place_reports_the_operation_that_fails_in_the_expected_type() {
    for source in places("u8", "200 «+» 100")
        .into_iter()
        .chain(appends("u8", "200 «+» 100"))
    {
        // One report: an append gives no M2008 beside the failed operation.
        let error = rejects(&source, "M2012", &[]);
        assert_eq!(error["message"], OVER, "{source}");
    }
    for (value, words) in [
        ("+(200 «+» 100)", ["200 + 100", "u8"]),
        ("(100 + 100) «+» 100", ["200 + 100", "u8"]),
        ("1 * (200 «+» 100)", ["200 + 100", "u8"]),
        ("16 «*» 16", ["16 * 16", "u8"]),
        ("(0 «-» 1) + 1", ["0 - 1", "u8"]),
    ] {
        rejects(&format!("fn f() -> u8 = {value}\n"), "M2012", &words);
    }
    rejects(
        "fn f() -> i8 = -(100 «+» 28) - 2\n",
        "M2012",
        &["100 + 28", "i8", "127"],
    );
    rejects(
        "alias Byte = u8\nfn f() -> Byte = 200 «+» 100\n",
        "M2012",
        &["200 + 100", "255"],
    );
}

#[test]
fn each_place_reports_a_literal_that_does_not_fit() {
    for source in places("u8", "«300»") {
        rejects(&source, "M2010", &["u8"]);
    }
    // Inside a larger argument the literal is an arm or an item.
    rejects(
        &body("x: list[list[u8]] = []\nx.append([«300»])"),
        "M2010",
        &["u8"],
    );
    rejects(
        "fn f(x: list[u8], flag: bool):\n    x.append(«300» if flag else 0)\n",
        "M2010",
        &["u8"],
    );
    rejects(
        "alias Bytes = list[u8]\nfn f() -> Bytes = [«300»]\n",
        "M2010",
        &[],
    );
    rejects("fn f() -> f16 = «1e10»\n", "M2010", &["f16"]);
    rejects("fn f() -> f32 = «16777217»\n", "M2010", &["f32"]);
    // A block that is never reached still has its literals checked, not its sums.
    rejects(
        "fn f() -> u8:\n    if False:\n        return «300»\n    return 0\n",
        "M2010",
        &["u8"],
    );
    accepts("fn f() -> u8:\n    if False:\n        return 200 + 100\n    return 0\n");
}

#[test]
fn literals_show_the_type_that_their_place_supplies() {
    types("fn f() -> f32 = «0.5» + «1»\n", &["f32", "f32"]);
    types("fn f() -> u8:\n    return «1»\n", &["u8"]);
    types("fn f(x: f16 = «0.1»):\n    pass\n", &["f16"]);
    types(
        "fn f(flag: bool) -> u16 = «1» if flag else «2»\n",
        &["u16", "u16"],
    );
    types(&body("x: list[bf16] = [«0.5», -«2»]"), &["bf16", "bf16"]);
    types(
        &body("x: list[u32] = []\nx.append(«7» * «2»)"),
        &["u32", "u32"],
    );
}

#[test]
fn a_direct_literal_in_append_keeps_its_conflict_with_the_declaration() {
    rejects(&body("‹x›: list[u8] = []\nx.append(«300»)"), "M2008", &[]);
    rejects("fn f(‹x›: list[u8]):\n    x.append(«300»)\n", "M2008", &[]);
    accepts("fn f(x: list[u8]):\n    x.append(255)\n");
}

#[test]
fn a_compound_assignment_gives_its_type_only_to_a_direct_literal() {
    accepts(&body(
        "y: i128 = 0\ny += 9223372036854775808\ny -= 9223372036854775808\ny *= 18446744073709551616\nz: i8 = 0\nz += -128",
    ));
    for lines in [
        "y: u8 = 1\ny += «300»",
        "y: u8 = 1\ny -= «300»",
        "y: u8 = 1\ny *= «300»",
        "y: u8 = 1\ny += «-1»",
    ] {
        rejects(&body(lines), "M2010", &["u8"]);
    }
    // The sum keeps its i64 operands, as it does beside a typed operand.
    for lines in [
        "y: i128 = 0\ny += 9223372036854775807 «+» 1",
        "Y: i128 = 0\nx = Y + (9223372036854775807 «+» 1)",
    ] {
        let error = rejects(&body(lines), "M2012", &[]);
        assert_eq!(error["message"], OVER_I64);
    }
    literal_types(&body("y: u8 = 1\ny += «200» + «100»"), "i64");
}

#[test]
fn the_expected_type_stops_where_the_operands_have_their_own() {
    // An integer division stays one, whatever the result is meant to be.
    literal_types(&body("x: f64 = «7» / «2»"), "i64");
    literal_types("fn f() -> f64 = «7» / «2»\n", "i64");

    // Comparisons and conditions are not the value of the place.
    types("fn f(n: int) -> u8 = 1 if n > «300» else 2\n", &["i64"]);
    types("fn f() -> bool = «300» > «1»\n", &["i64", "i64"]);
    types(
        &body("x: list[bool] = [«300» > 1, 2 < «1000»]"),
        &["i64", "i64"],
    );

    // Without an expectation, or before the element is known, i64 stays.
    types(
        "fn f(flag: bool):\n    y = «1» if flag else «200» + «100»\n",
        &["i64", "i64", "i64"],
    );
    let error = rejects(
        &body("x = []\nx.append(9223372036854775807 «+» 1)"),
        "M2012",
        &[],
    );
    assert_eq!(error["message"], OVER_I64);
}
