//! Strings, their escapes and the fields of an interpolated string.
//! @spec FR-1, NFR-2

mod support;

use support::{expression, message, parsed, problems_inside, statement};

#[test]
fn a_string_is_one_literal() {
    for string in [
        r#""""#,
        "''",
        r#""it's""#,
        r#"'say "hi"'"#,
        r#""a # b $[ c ]$""#,
        r#""\\ \" \' \n \r \t \u{41} \u{0000041} \u{10FFFF}""#,
        r#"r"C:\new""#,
        r"r'\u{zz}'",
        "\"\"\"a\n  \"b\" 'c'\n\"\"\"",
        "'''a\n'b\n'''",
        "r\"\"\"\\a\n\"\"\"",
        "\"{a}\"",
        "'\t'",
    ] {
        assert_eq!(expression(string), string);
    }
}

#[test]
fn a_letter_alone_is_a_name() {
    assert_eq!(expression("r + a"), "(Binary r + a)");
}

#[test]
fn fields_hold_expressions() {
    assert_eq!(
        expression(r#"$"Mean = {mean(grades):.2f}!""#),
        "(Interpolated $\" Mean =  (Placeholder { (Chain mean (Arguments ( grades ))) :.2f }) ! \")"
    );
    assert_eq!(
        expression(r#"$"{a}{b.c}""#),
        "(Interpolated $\" (Placeholder { a }) (Placeholder { (Chain b (Member . c)) }) \")"
    );
    assert_eq!(expression("$'plain'"), "(Interpolated $' plain ')");
    assert_eq!(expression(r#"$"""#), "(Interpolated $\" \")");
}

#[test]
fn doubled_braces_are_text() {
    assert_eq!(expression(r#"$"{{a}}""#), "(Interpolated $\" {{a}} \")");
    assert_eq!(
        expression(r#"$"{{{a}}}""#),
        "(Interpolated $\" {{ (Placeholder { a }) }} \")"
    );
}

#[test]
fn a_field_ends_at_its_own_brace() {
    // Strings, brackets and colons inside belong to the expression.
    assert_eq!(
        expression(r#"$"{names["a}"]}""#),
        "(Interpolated $\" (Placeholder { (Chain names (Brackets [ \"a}\" ])) }) \")"
    );
    assert_eq!(
        expression(r#"$"{f({a: 1}):>8}""#),
        "(Interpolated $\" (Placeholder { (Chain f (Arguments ( (Dict { (Pair a : 1) }) ))) :>8 }) \")"
    );
    assert_eq!(
        expression(r#"$"{$"{a}"}""#),
        "(Interpolated $\" (Placeholder { (Interpolated $\" (Placeholder { a }) \") }) \")"
    );
    assert_eq!(
        expression(r#"$"{a if b else c:.1f}""#),
        "(Interpolated $\" (Placeholder { (Conditional a if b else c) :.1f }) \")"
    );
}

#[test]
fn only_triple_quotes_go_over_lines() {
    assert_eq!(
        expression("$\"\"\"a\n{f(b,\n  c)}\n\"\"\""),
        "(Interpolated $\"\"\" a\n (Placeholder { (Chain f (Arguments ( b , c ))) }) \n \"\"\")"
    );
}

#[test]
fn names_a_string_that_is_not_closed_once() {
    // Not the bracket after it, which the string has swallowed. The next line is read.
    for (line, end) in [
        ("print(\"abc)", 12),
        ("print($\"a {b\")", 13),
        ("print($\"a {b)", 13),
        ("print(r'abc)", 13),
    ] {
        let text = format!("{line}\ny = 3");
        let expected = format!("M1007 2:11-2:{end}");
        assert_eq!(problems_inside(&text), [expected], "{line}");
        let tree = format!("{:?}", parsed(&support::in_function(&text)).tree);
        assert!(tree.contains("(Assignment y = 3)"), "{tree}");
    }
    assert_eq!(problems_inside("x = \"\"\"abc\ny = 3"), ["M1007 2:9-2:12"]);
}

#[test]
fn names_an_escape_that_does_not_exist() {
    assert_eq!(
        problems_inside(r#"x = "a\qb\zc""#),
        ["M1008 2:11-2:13", "M1008 2:14-2:16"]
    );
    assert!(message("X = \"\\q\"\n").contains(r"\q"));
    for (escape, length) in [
        (r"\u{}", 4),
        (r"\u{110000}", 10),
        (r"\u{D800}", 8),
        (r"\u{100000041}", 13),
        (r"\u41", 2),
        (r"\u{4g}", 6),
        (r"\u{41", 5),
    ] {
        let text = format!("x = \"{escape}\"");
        let expected = format!("M1008 2:10-2:{}", 10 + length);
        assert_eq!(problems_inside(&text), [expected], "{escape}");
    }
    assert_eq!(
        problems_inside(r#"x = $"\q{a}\z""#),
        ["M1008 2:11-2:13", "M1008 2:16-2:18"]
    );
}

#[test]
fn names_a_brace_without_a_partner() {
    assert_eq!(problems_inside(r#"x = $"a } b""#), ["M1020 2:13-2:14"]);
    assert_eq!(problems_inside(r#"x = $"{}""#), ["M1012 2:12-2:13"]);
    assert_eq!(problems_inside(r#"x = $"{a b}""#), ["M1012 2:14-2:15"]);
    assert_eq!(problems_inside(r#"x = $"{a:>{b}}""#).len(), 1);
}

#[test]
fn a_string_can_stand_alone() {
    assert_eq!(statement("\"a\""), "(Expression \"a\")");
}
