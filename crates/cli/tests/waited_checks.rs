//! M26.2.1: a check that waited for a type answers like one that ran at once.
//! @spec FR-3, FR-4, NFR-2
mod every;
mod semantics;
mod support;
use every::{Cases, answer, at_line, function, left_to, within};
use report::Source;
use semantics::FILE;

const HEAD: &str = "fn g(a: int):\n    pass\n";
const PARAMS: &str = "c: bool, n: int, s: str, d: list[int], e: list[str]";

/// Element types and the evidence that gives them.
const EVIDENCE: [(&str, &str); 4] = [
    ("int", "1"),
    ("str", "\"a\""),
    ("bool", "True"),
    ("u8", "u8(1)"),
];

/// The answers of a program: code and place of each message, and each listed place
/// but those of the line that declares `x`.
type Placed = (
    Vec<(&'static str, (usize, usize))>,
    Vec<((usize, usize), usize, &'static str)>,
);

fn placed(source: &str) -> Placed {
    let found = answer(source);
    let messages = found
        .messages
        .iter()
        .map(|(code, range, _)| (*code, at_line(source, range.start)))
        .collect();
    let declaration = HEAD.lines().count() + 2;
    let undecided = found
        .undecided
        .iter()
        .map(|(range, module)| (at_line(source, range.start), range.len(), *module))
        .filter(|((line, _), ..)| *line != declaration)
        .collect();
    (messages, undecided)
}

/// `x` with the element type from its later evidence, and with it written down.
fn forms(ty: &str, evidence: &str, line: &str) -> (String, String) {
    let program = |first: &str| {
        let lines = format!("{first}\n{line}\nx.append({evidence})");
        format!("{HEAD}{}", function(PARAMS, &lines))
    };
    (program("x = []"), program(&format!("x: list[{ty}] = []")))
}

fn hold(cases: &mut Cases, lines: &[&str]) {
    for line in lines {
        for (ty, evidence) in EVIDENCE {
            let (open, written) = forms(ty, evidence, line);
            cases.case(format!("{line:?} with {ty}"), || {
                assert_eq!(placed(&open), placed(&written), "open form first:\n{open}");
            });
        }
    }
}

#[test]
fn every_function_of_the_prelude_that_takes_a_value() {
    let mut lines = Vec::new();
    for name in [
        "print",
        "assert",
        "debug_assert",
        "panic",
        "sum",
        "mean",
        "median",
        "min",
        "max",
        "variance",
        "std",
        "try_sum",
        "try_mean",
        "try_median",
        "try_min",
        "try_max",
        "try_variance",
        "try_std",
        "len",
        "byte_len",
        "numel",
        "chars",
        "bytes_of",
        "graphemes",
        "drop",
        "box",
        "pin",
        "typeof",
    ] {
        lines.push(format!("_ = {name}(x)"));
        lines.push(format!("_ = {name}(x[0])"));
    }
    for call in [
        "ceil_div(x[0], 2)",
        "ceil_div(2, x[0])",
        "trunc_div(x[0], 2)",
        "rem(x[0], 2)",
        "fma(x[0], 1.0, 2.0)",
        "is_close(x[0], 1.0)",
        "eq_elements(x, d)",
        "min(x[0], n)",
        "max(x[0], x[0])",
        "linspace(x[0], 1.0, 3)",
        "parse[int](x[0])",
        "map(x, q => q)",
        "get(x, 0)",
        "get(d, x[0])",
        "split_at_mut(x, 1)",
        "u8(x[0])",
        "f32(x[0])",
        "str(x[0])",
        "u8.try_from(x[0])",
    ] {
        lines.push(format!("_ = {call}"));
    }
    let lines: Vec<&str> = lines.iter().map(String::as_str).collect();
    let mut cases = Cases::default();
    hold(&mut cases, &lines);
    cases.finish();
}

#[test]
fn every_operator() {
    let mut lines = Vec::new();
    for op in [
        "+", "-", "*", "/", "//", "%", "**", "@", "&", "^", "|", "<<", ">>", "==", "!=", "<", "<=",
        ">", ">=", "and", "or",
    ] {
        lines.push(format!("_ = x[0] {op} x[0]"));
        lines.push(format!("_ = x[0] {op} 1"));
        lines.push(format!("_ = 1 {op} x[0]"));
    }
    for other in [
        "_ = -x[0]",
        "_ = +x[0]",
        "_ = ~x[0]",
        "_ = not x[0]",
        "_ = x[0] is None",
        "_ = x[0] is not None",
        "_ = x[0] in d",
        "_ = x[0] not in d",
        "_ = 1 in x",
        "_ = x + d",
        "_ = x[0] ?? 1",
        "x[0] += 1",
    ] {
        lines.push(other.to_owned());
    }
    let lines: Vec<&str> = lines.iter().map(String::as_str).collect();
    let mut cases = Cases::default();
    hold(&mut cases, &lines);
    cases.finish();
}

#[test]
fn index_member_loop_conversion_argument_condition_and_assignment() {
    let mut cases = Cases::default();
    hold(
        &mut cases,
        &[
            "_ = x[0][0]",
            "_ = d[x[0]]",
            "_ = x[x[0]]",
            "_ = d[x[0] to 2]",
            "_ = x[0].nope",
            "_ = x[0].copy()",
            "_ = x[0].split(\",\")",
            "for q in x[0]:\n    pass",
            "for q in 0 to x[0]:\n    pass",
            "for q in x:\n    _ = q + 1",
            "_ = [q + 1 for q in x]",
            "_ = u8(x[0] + 1)",
            "if x[0]:\n    pass",
            "while x[0]:\n    pass",
            "_ = 1 if x[0] else 2",
            "y = x[0]\ny = 1",
        ],
    );
    cases.finish();
}

#[test]
fn a_place_that_takes_one_type_gives_it_to_the_list() {
    let mut cases = Cases::default();
    for (line, ty) in [
        ("g(x[0])", "int"),
        ("z: int = x[0]", "int"),
        ("z: str = x[0]", "str"),
        ("d[0] = x[0]", "int"),
        ("e[0] = x[0]", "str"),
        ("d.append(x[0])", "int"),
    ] {
        for (other, evidence) in EVIDENCE {
            let (open, written) = forms(ty, evidence, line);
            cases.case(format!("{line:?} with {other}"), || {
                let found = placed(&open);
                assert_eq!(found, placed(&written), "open form first:\n{open}");
                let item = at_line(&open, open.rfind(evidence).unwrap());
                let expected = if ty == other {
                    Vec::new()
                } else {
                    vec![("M2008", item)]
                };
                assert_eq!(found.0, expected, "{open}");
            });
        }
    }
    cases.finish();
}

#[test]
fn a_comparison_with_a_list_of_another_type_is_refused() {
    let mut cases = Cases::default();
    for line in ["_ = x == d", "_ = x != d", "_ = d == x"] {
        let wrong = function("d: list[int]", &format!("x = []\n{line}\nx.append(\"a\")"));
        cases.case(line, || {
            assert_eq!(answer(&wrong).codes().len(), 1, "{wrong}")
        });
        let right = function("d: list[int]", &format!("x = []\n{line}\nx.append(1)"));
        cases.case(format!("{line} with int"), || {
            assert_eq!(answer(&right).codes(), [""; 0], "{right}");
        });
    }
    cases.finish();
}

#[test]
fn a_sum_of_text_is_refused_with_the_message_of_the_written_type() {
    let mut cases = Cases::default();
    for line in ["_ = sum(x)", "_ = sum(y for y in x)"] {
        let (open, written) = forms("str", "\"a\"", line);
        cases.case(line, || {
            let written = answer(&written);
            assert_eq!(written.codes(), ["M2025"]);
            let open = answer(&open);
            assert_eq!(open.codes(), ["M2025"]);
            assert_eq!(open.messages[0].2, written.messages[0].2);
        });
    }
    let source = function("", "x = []\n_ = sum(«x»)\nx.append(\"a\")");
    cases.case("as text and JSON", || {
        within(&source, &["M2025"]);
    });
    cases.finish();
}

#[test]
fn the_name_of_a_later_result_is_listed_where_it_is_used() {
    let mut cases = Cases::default();
    for (first, later_use, module) in [
        ("v = mean(x)", "w: str = v", "M8"),
        ("v = mean(x)", "_ = v", "M8"),
        ("v = sum(x, axis=0)", "_ = v", "M12"),
        ("v = x[0] is None", "_ = v", "M6"),
    ] {
        let source = function("", &format!("x = []\n{first}\nx.append(1)\n{later_use}"));
        cases.case(format!("{first}, {later_use}"), || {
            left_to(&source, module);
            let at = source.rfind('v').unwrap();
            assert!(
                answer(&source)
                    .undecided
                    .iter()
                    .any(|(range, found)| range.start <= at && at < range.end && *found == module),
                "the use of v is not listed"
            );
        });
    }
    cases.finish();
}

#[test]
fn a_failed_conversion_is_no_change_of_type() {
    let text = function("", "x = 1\nx = u8(300)");
    let source = Source::new(FILE, &text);
    let checked = check::check(&source, &syntax::parse(&source));
    let codes: Vec<_> = checked.diagnostics.iter().map(|d| d.code).collect();
    assert_eq!(codes, ["M2013"]);
    let kinds: Vec<_> = checked.operations().into_iter().map(|o| o.kind).collect();
    assert!(!kinds.contains(&"retype"), "{kinds:?}");
    assert!(kinds.contains(&"assign"), "{kinds:?}");
}
