//! Every byte of a file is kept, and what is no Medusa text is named at its place.
//! @spec FR-1, NFR-2

mod support;

use report::Source;
use support::{expression, message, outline, parsed, problems, problems_inside, samples};
use syntax::{MAX_BYTES, decode};

/// The tokens cover the text from its first to its last byte, without a gap.
fn check_tokens(text: &str) {
    let parsed = parsed(text);
    let mut end = 0;
    for token in parsed.tree.tokens() {
        let range = token.range();
        assert_eq!(range.start, end, "in {text:?}");
        assert_eq!(
            token.text(),
            &text[range.start as usize..range.end as usize]
        );
        end = range.end;
    }
    assert_eq!(end as usize, text.len(), "in {text:?}");
}

#[test]
fn keeps_every_byte() {
    for (_, text) in samples() {
        check_tokens(&text);
        check_tokens(&text.replace('\n', "\r\n"));
    }
    for text in [
        "",
        "\n",
        "x",
        "   ",
        "\r\n\r\n",
        "x = 1",
        "\tx = 1\n  \ty",
        "a \\\n b",
        "a;b",
        "é\u{0}\u{feff}",
        "'a",
        "$\"a {b",
        "$\"{a:>8}\" # c",
        "#[ a",
        "$[ a",
        "((]}",
    ] {
        check_tokens(text);
    }
}

#[test]
fn reads_bytes_as_utf_8() {
    let source = decode("a.dusa", "x = 'é'\r\n".into()).unwrap();
    assert_eq!(source.name(), "a.dusa");
    assert_eq!(source.text(), "x = 'é'\r\n");

    let error = decode("a.dusa", b"x = 1\ny = '\xe9'\n".to_vec()).unwrap_err();
    assert_eq!(error.code, "M1001");
    assert!(error.message.contains("0xE9"), "{}", error.message);
    let span = error.span.as_ref().unwrap();
    let place = span.source.position(span.start);
    assert_eq!((span.start, place.line, place.column), (11, 2, 6));
    assert!(error.text().contains("a.dusa:2:6\n"), "{}", error.text());
}

#[test]
fn refuses_a_file_larger_than_16_mib() {
    assert_eq!(MAX_BYTES, 16 * 1024 * 1024);
    assert!(decode("a.dusa", vec![b' '; MAX_BYTES]).is_ok());
    let error = decode("a.dusa", vec![b' '; MAX_BYTES + 1]).unwrap_err();
    assert_eq!(error.code, "M1002");
    assert!(error.span.is_none());
    assert!(error.message.contains("a.dusa"), "{}", error.message);
    assert!(error.message.contains("16 MiB"), "{}", error.message);
}

#[test]
fn a_windows_line_break_is_a_line_break() {
    let text = "fn main():\r\n    x = foo(1,\r\n        2)\r\n\r\n    pass\r\n";
    assert_eq!(outline(text), outline(&text.replace("\r\n", "\n")));
}

#[test]
fn the_last_line_needs_no_line_break() {
    assert_eq!(
        outline("fn main():\n    pass"),
        outline("fn main():\n    pass\n")
    );
    assert_eq!(problems(""), [""; 0]);
}

#[test]
fn names_a_character_that_does_not_belong_to_the_language() {
    for (text, place, named) in [
        ("X = 1 ! 2\n", "M1003 1:7-1:8", "U+0021"),
        ("X = 1\u{a0}\n", "M1003 1:6-1:7", "U+00A0"),
        ("X = 1\rY = 2\n", "M1003 1:6-1:7", "U+000D"),
        ("X = \u{0}1\n", "M1003 1:5-1:6", "U+0000"),
        ("X = “a”\n", "M1003 1:5-1:6", "U+201C"),
    ] {
        assert_eq!(problems(text)[0], place, "{text:?}");
        let first = parsed(text).diagnostics.remove(0).message;
        assert!(first.contains(named), "{first}");
    }
    // Nothing else is wrong with these, so one message is enough.
    assert_eq!(problems("X = \u{0}1\n").len(), 1);
    assert_eq!(problems("\u{feff}X = 1\n"), ["M1003 1:1-1:2"]);
    assert!(message("\u{feff}X = 1\n").contains("byte order mark"));
}

#[test]
fn a_name_has_only_ascii_letters() {
    assert_eq!(
        problems_inside("größe = 1\nx = größe + 1"),
        ["M1003 2:5-2:10", "M1003 3:9-3:14"]
    );
    assert!(message("GRÖSSE = 1\n").contains("GRÖSSE"));
}

#[test]
fn a_semicolon_separates_nothing_and_a_backslash_joins_nothing() {
    // The rest of the line is read as the author meant it.
    assert_eq!(
        problems_inside("a = 1; b = 2\nc = 3;"),
        ["M1003 2:10-2:11", "M1003 3:10-3:11"]
    );
    assert_eq!(
        problems_inside("a = 1 + \\\n    2\nb = 3"),
        ["M1003 2:13-2:14"]
    );
}

#[test]
fn numbers_have_their_forms() {
    for number in [
        "0", "7", "007", "1_000", "0x1F_ff", "0b10_01", "0o17", "1.5", "1_0.2_5", "1e9", "1E-9",
        "2.5e+10", "16777219",
    ] {
        assert_eq!(expression(number), number);
    }
    // Only a digit after the point continues the number.
    assert_eq!(
        expression("1.abs()"),
        "(Chain 1 (Member . abs) (Arguments ( )))"
    );
    assert_eq!(expression("1 to 5"), "(Range 1 to 5)");
    assert_eq!(expression("1-2"), "(Binary 1 - 2)");
    assert_eq!(expression("0xE-1"), "(Binary 0xE - 1)");
}

#[test]
fn names_a_number_that_has_no_form() {
    for number in [
        "1_", "1__0", "0x", "0xG1", "0b12", "0o8", "0x_1", "1e", "1.5e", "1_.5", "1.5_", "12ab",
        "0X1F",
    ] {
        let text = format!("X = {number}\n");
        let end = 5 + number.len();
        assert_eq!(problems(&text), [format!("M1010 1:5-1:{end}")], "{number}");
        assert!(message(&text).contains(number));
    }
    assert_eq!(problems("X = 1.\n"), ["M1012 1:7-1:7"]);
    assert_eq!(problems("X = .5\n"), ["M1012 1:5-1:6"]);
}

#[test]
fn the_longest_operator_wins() {
    assert_eq!(expression("a ** -b"), "(Binary a ** (Prefix - b))");
    assert_eq!(expression("a<<b"), "(Binary a << b)");
    assert_eq!(expression("a//b"), "(Binary a // b)");
    assert_eq!(expression("a??b"), "(Binary a ?? b)");
    assert_eq!(expression("a?.b"), "(Chain a (Member ?. b))");
    assert_eq!(expression("a? .b"), "(Chain a ? (Member . b))");
    assert_eq!(expression("a to+b"), "(Range a to+ b)");
    assert_eq!(expression("a to +b"), "(Range a to (Prefix + b))");
    assert_eq!(expression("a.to+b"), "(Binary (Chain a (Member . to)) + b)");
}

#[test]
fn a_tree_can_go_to_another_thread() {
    fn check<T: Send + Sync + 'static>(_: &T) {}
    check(&parsed("X = 1\n"));
    check(&Source::new("a.dusa", ""));
}
