//! A block comment on its own line behaves like a `#` comment there (1.N3): it keeps the bracket
//! broken, is no element and stays before the same token.
//! @spec FR-1

mod formatting;
mod support;

use formatting::{formatted, formatted_inside};
use std::collections::BTreeMap;

const PARTS: [&str; 4] = [
    "student.has_paid_every_fee_of_the_year",
    "student.has_passed_the_entrance_examination",
    "student.is_enrolled",
    "student.is_present",
];

/// Formats a text with `~` for the place of the last comma, once with it and once without.
fn with_and_without_comma(text: &str) -> String {
    let [with, without] = [",", ""].map(|comma| formatted_inside(&text.replace('~', comma)));
    assert_eq!(with, without, "the comma changes the layout of\n{text}");
    with
}

#[test]
fn it_keeps_a_short_list_broken_before_an_element() {
    assert_eq!(
        with_and_without_comma("x = [1,\n#[ a ]#\n2~]"),
        "x = [\n    1,\n    #[ a ]#\n    2,\n]\n"
    );
    assert_eq!(
        with_and_without_comma("x = [\n#[ a ]#\n1~]"),
        "x = [\n    #[ a ]#\n    1,\n]\n"
    );
    // Also around the brackets it stands in.
    assert_eq!(
        formatted_inside("x = f(1, g(2,\n#[ a ]#\n3), 4)"),
        "x = f(\n    1,\n    g(\n        2,\n        #[ a ]#\n        3,\n    ),\n    4,\n)\n"
    );
}

#[test]
fn before_the_closing_bracket_it_is_no_element() {
    for (open, close) in [("f(", ")"), ("[", "]"), ("{", "}")] {
        assert_eq!(
            with_and_without_comma(&format!("x = {open}1~\n#[ a ]#\n{close}")),
            format!("x = {open}\n    1,\n    #[ a ]#\n{close}\n"),
        );
        assert_eq!(
            with_and_without_comma(&format!("x = {open}1, 2~\n#[ a ]#\n{close}")),
            format!("x = {open}\n    1,\n    2,\n    #[ a ]#\n{close}\n"),
        );
    }
    assert_eq!(
        formatted_inside("x = f(\n#[ a ]#\n)"),
        "x = f(\n    #[ a ]#\n)\n"
    );
}

#[test]
fn comments_that_share_a_line_without_code_stay_together() {
    for (open, close) in [("f(", ")"), ("[", "]"), ("{", "}")] {
        assert_eq!(
            with_and_without_comma(&format!("x = {open}1,\n#[ a ]# #[ b ]#\n2~{close}")),
            format!("x = {open}\n    1,\n    #[ a ]# #[ b ]#\n    2,\n{close}\n"),
        );
        assert_eq!(
            with_and_without_comma(&format!("x = {open}1~\n#[ a ]# #[ b ]#\n{close}")),
            format!("x = {open}\n    1,\n    #[ a ]# #[ b ]#\n{close}\n"),
        );
        for text in [
            format!("x = {open}1,\n#[ a ]# # b\n2~{close}"),
            format!("x = {open}1~\n#[ a ]# # b\n{close}"),
        ] {
            let out = with_and_without_comma(&text);
            let line = out
                .lines()
                .map(str::trim)
                .find(|line| line.contains("#[ a ]#"))
                .unwrap();
            let rest = line.strip_prefix("#[ a ]#").map(str::trim_start);
            assert_eq!(rest, Some("# b"), "\n{out}");
        }
    }
}

/// `x = f(a and b and c and d)` with the comment before one of its operators.
fn element(at: usize, comment: &str, depth: usize) -> String {
    let mut text = PARTS[0].to_string();
    for (index, part) in PARTS.iter().enumerate().skip(1) {
        let start = format!("\n{}", " ".repeat(depth));
        if index == at {
            for line in comment.lines() {
                text += &format!("{start}{line}");
            }
        }
        text += &format!("{start}and {part}");
    }
    text
}

#[test]
fn before_an_operator_it_stands_as_deep_as_the_operator() {
    for at in 1..PARTS.len() {
        for comment in ["#[ a ]#", "#[ a ]#\n#[ b ]#", "#[ a ]# #[ b ]#"] {
            let source = element(at, comment, 2);
            assert_eq!(
                formatted_inside(&format!("x = f(\n    {source},\n)")),
                format!("x = f(\n    {},\n)\n", element(at, comment, 4)),
            );
            assert_eq!(
                formatted_inside(&format!("x = f(\n    id,\n    {source}\n)")),
                format!("x = f(\n    id,\n    {},\n)\n", element(at, comment, 8)),
            );
            assert_eq!(
                formatted_inside(&format!("x = [\n    {source},\n    id,\n]")),
                format!("x = [\n    {},\n    id,\n]\n", element(at, comment, 8)),
            );
        }
    }
}

/// A `#` comment in the same place gives the same layout, also in a short element.
#[test]
fn in_a_short_element_it_lays_out_as_a_hash_comment_does() {
    for text in [
        "x = (a\n@\n+ b)",
        "x = f(a\n@\nand b)",
        "x = [a\n@\n+ b, c]",
        "x = f(c, a\n@\n+ b)",
        "x = (a\n@\nif b else c)",
    ] {
        let hash = formatted_inside(&text.replace('@', "# n"));
        let block = formatted_inside(&text.replace('@', "#[ n ]#"));
        assert_eq!(block, hash.replace("# n", "#[ n ]#"), "{text}");
    }
}

#[test]
fn in_parentheses_around_an_expression() {
    assert_eq!(
        formatted_inside("x = (a\n#[ c ]#\n)"),
        "x = (\n    a\n    #[ c ]#\n)\n"
    );
    assert_eq!(
        formatted_inside("x = (\n#[ c ]#\na)"),
        "x = (\n    #[ c ]#\n    a\n)\n"
    );
}

#[test]
fn a_comment_over_several_lines_keeps_its_inner_lines() {
    assert_eq!(
        formatted("X = [1,\n#[ a\n  b ]#\n2]\n"),
        "X = [\n    1,\n    #[ a\n  b ]#\n    2,\n]\n"
    );
    assert_eq!(
        formatted("X = [1\n#[ a\n  b ]#\n]\n"),
        "X = [\n    1,\n    #[ a\n  b ]#\n]\n"
    );
}

#[test]
fn it_does_not_count_for_the_width() {
    let long = format!("#[ {} ]#", "c".repeat(120));
    assert_eq!(
        formatted_inside(&format!("x = [\n{long}\nf(aaaa, bbbb)]")),
        format!("x = [\n    {long}\n    f(aaaa, bbbb),\n]\n")
    );
    assert_eq!(
        formatted_inside(&format!("x = f(g(aaaa, bbbb)\n{long}\n)")),
        format!("x = f(\n    g(aaaa, bbbb),\n    {long}\n)\n")
    );
}

#[test]
fn a_block_comment_beside_code_stays_beside_it() {
    for (text, expected) in [
        ("x = [1,\n#[ a ]# 2]", "x = [1, #[ a ]# 2]\n"),
        ("x = [1, #[ a ]#\n2]", "x = [1, #[ a ]# 2]\n"),
        ("x = [1, 2 #[ a ]#\n]", "x = [1, 2 #[ a ]#]\n"),
        ("x = [\n#[ a ]# 1]", "x = [#[ a ]# 1]\n"),
    ] {
        assert_eq!(formatted_inside(text), expected, "{text}");
    }
}

/// A fixed row of numbers, so that a failure comes again.
struct Numbers(u64);

impl Numbers {
    fn below(&mut self, limit: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0 as usize % limit
    }
}

const NAMES: [&str; 5] = [
    "id",
    "price_of_the_order",
    "student.has_paid_every_fee_of_the_year",
    "weight",
    "shipping_cost_to_the_customer",
];

/// A part of a generated bracket. `place` says that the part is an element, an operator or a
/// closing bracket, before which a comment can stand on its own line.
struct Part {
    text: String,
    place: bool,
}

fn add(parts: &mut Vec<Part>, text: &str, place: bool) {
    parts.push(Part {
        text: text.to_string(),
        place,
    });
}

fn bracket(numbers: &mut Numbers, deeper: usize, parts: &mut Vec<Part>) {
    let (open, close) = [("(", ")"), ("[", "]"), ("{", "}"), ("(", ")")][numbers.below(4)];
    let call = open == "(";
    if call {
        add(parts, "load_grade", false);
    }
    add(parts, open, false);
    let count = 1 + numbers.below(3);
    for element in 1..=count {
        for part in 0..1 + numbers.below(4) {
            if part > 0 {
                let operator =
                    ["+", "*", "and", "=="][numbers.below(if part == 1 { 4 } else { 3 })];
                add(parts, operator, true);
            }
            let first = part == 0;
            match numbers.below(6) {
                0 if deeper > 0 => {
                    let start = parts.len();
                    bracket(numbers, deeper - 1, parts);
                    parts[start].place = first;
                }
                1 => {
                    add(parts, "(", first);
                    add(parts, NAMES[numbers.below(5)], true);
                    add(parts, "+", true);
                    add(parts, NAMES[numbers.below(5)], false);
                    add(parts, ")", true);
                }
                _ => add(parts, NAMES[numbers.below(5)], first),
            }
        }
        if element < count {
            add(parts, ",", false);
        }
    }
    // The last comma, which the caller keeps or drops.
    add(parts, "~", false);
    add(parts, close, true);
}

/// Comments that are alone on their lines give the layout of `#` comments in the same places.
#[test]
fn generated_brackets_lay_out_as_with_hash_comments() {
    let mut numbers = Numbers(0x9e37_79b9_7f4a_7c15);
    for _ in 0..2_000 {
        let mut parts = Vec::new();
        bracket(&mut numbers, 2, &mut parts);
        let comma = if numbers.below(2) == 0 { "," } else { "" };
        let mut hash = String::from("X = ");
        let mut block = hash.clone();
        let mut replaced = Vec::new();
        let mut started = false;
        for (at, part) in parts.iter().enumerate() {
            if started && part.place && numbers.below(5) == 0 {
                let [a, b] = [format!("n{at}."), format!("m{at}.")];
                let (lines, comments) = match numbers.below(5) {
                    0 => (1, [format!("#[ {a} ]#"), String::new()]),
                    1 => (1, [format!("#[ {a} ]# #[ {b} ]#"), String::new()]),
                    2 => (1, [format!("#[ {a} ]# # {b}"), String::new()]),
                    3 => (2, [format!("#[ {a} ]#"), format!("#[ {b} ]#")]),
                    _ => (1, [format!("#[ {a}\n  more ]#"), String::new()]),
                };
                for (name, comment) in [a, b].iter().zip(comments).take(lines) {
                    hash += &format!("\n# {name}\n");
                    block += &format!("\n{comment}\n");
                    replaced.push((format!("# {name}"), comment));
                }
            }
            let text = part.text.replace('~', comma);
            started |= ["(", "[", "{"].contains(&&text[..]);
            hash += &format!("{text} ");
            block += &format!("{text} ");
        }
        hash.push('\n');
        block.push('\n');
        let mut expected = formatted(&hash);
        for (from, to) in &replaced {
            expected = expected.replace(from, to);
        }
        let one_space = |text: &str| text.replace("]#  #", "]# #");
        assert_eq!(
            one_space(&formatted(&block)),
            one_space(&expected),
            "\n{block}"
        );
    }
}

/// The text without spaces, line ends and commas: code and comments in their order.
fn order(text: &str) -> String {
    text.chars()
        .filter(|c| !c.is_whitespace() && *c != ',')
        .collect()
}

/// For each block comment, the code that stands on its lines.
fn code_beside(text: &str) -> BTreeMap<String, String> {
    let mut code = vec![String::new()];
    let mut comments = Vec::new();
    let mut rest = text;
    while let Some(c) = rest.chars().next() {
        if let Some(inside) = rest.strip_prefix("#[ ") {
            let name = inside.split_whitespace().next().unwrap().to_string();
            let end = rest.find("]#").unwrap() + 2;
            let start = code.len() - 1;
            for _ in rest[..end].matches('\n') {
                code.push(String::new());
            }
            comments.push((name, start, code.len() - 1));
            rest = &rest[end..];
        } else if c == '#' {
            rest = &rest[rest.find('\n').unwrap_or(rest.len())..];
        } else {
            if c == '\n' {
                code.push(String::new());
            } else {
                code.last_mut().unwrap().push(c);
            }
            rest = &rest[c.len_utf8()..];
        }
    }
    comments
        .into_iter()
        .map(|(name, start, end)| {
            let mut beside = code[start].trim().to_string();
            if end != start {
                beside += code[end].trim();
            }
            (name, beside)
        })
        .collect()
}

/// A comment without code on its line stays so, and one beside a name or an operator stays beside
/// code. Where only brackets and commas stand beside it, the layout is free: they move.
fn keeps_its_place(source: &str, after: &str) {
    let after_code = code_beside(after);
    for (name, beside) in code_beside(source) {
        let clear = beside.chars().any(|c| !"()[]{}, ".contains(c));
        if beside.is_empty() || clear {
            assert_eq!(
                after_code[&name].is_empty(),
                beside.is_empty(),
                "comment {name} in\n{source}\nbecame\n{after}"
            );
        }
    }
}

#[test]
fn comments_between_any_two_parts_keep_their_order_and_their_lines() {
    let mut numbers = Numbers(0x2545_f491_4f6c_dd1d);
    for _ in 0..3_000 {
        let mut parts = Vec::new();
        bracket(&mut numbers, 2, &mut parts);
        let comma = if numbers.below(2) == 0 { "," } else { "" };
        let mut text = String::from("X = ");
        let mut started = false;
        for (at, part) in parts.iter().enumerate() {
            let next = part.text.replace('~', comma);
            if started {
                let [a, b] = [format!("n{at}."), format!("m{at}.")];
                text += &match numbers.below(16) {
                    0 => format!("\n#[ {a} ]#\n"),
                    1 => format!("\n#[ {a} ]# #[ {b} ]#\n"),
                    2 => format!("\n#[ {a} ]# # {b}\n"),
                    3 => format!("\n#[ {a} ]#\n#[ {b} ]#\n"),
                    4 => format!("\n#[ {a}\n  more ]#\n"),
                    5 => format!(" #[ {a} ]# "),
                    6 => format!("\n#[ {a} ]# "),
                    7 => format!(" #[ {a} ]#\n"),
                    8 => format!(" # {a}\n"),
                    9 => "\n".to_string(),
                    _ => " ".to_string(),
                };
            }
            started |= ["(", "[", "{"].contains(&&next[..]);
            text += &next;
        }
        // Words such as `and` need room on both sides.
        let text = text
            .replace("and", " and ")
            .replace("load_grade", " load_grade")
            + "\n";
        let out = formatted(&text);
        assert_eq!(order(&out), order(&text), "\n{text}\nbecame\n{out}");
        keeps_its_place(&text, &out);
    }
}
