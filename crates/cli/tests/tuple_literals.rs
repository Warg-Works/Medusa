//! M26.11.2: a tuple literal is the entry of its type, in every place where a check builds one.
//! @spec FR-3, NFR-2
mod every;
mod semantics;
mod support;
use every::{Cases, answer, at_line, function};
use std::process::{Command, Output};
use support::{Folder, medusa, text};

/// `A0 = int`, and `A1` to `A7` each a pair of the one before. `A6` has under 1,024 bytes and
/// `A7` more.
fn doubled() -> String {
    let mut header = String::from("alias A0 = int\n");
    for level in 1..=7 {
        let below = level - 1;
        header.push_str(&format!("alias A{level} = tuple[A{below}, A{below}]\n"));
    }
    header
}

/// A program in which `A` is the part and `B` is the pair of two parts. Each line of `lines`
/// sees `a: A`, `b: B`, `c: bool` and `n: int`.
fn program(level: usize, lines: &str) -> String {
    format!(
        "{}alias A = A{level}\nalias B = A{}\nrecord R:\n    t: B\nfn take(b: B):\n    pass\nfn mk(a: A) -> B = (a, a)\n{}",
        doubled(),
        level + 1,
        function("a: A, b: B, c: bool, n: int, write r: R", lines)
    )
}

/// The places that build a type from a tuple literal. Each has to give no message, and each
/// wrong form beside it one M2030.
const PLACES: [&str; 22] = [
    "z = (a, a)\ny: B = z",
    "y: B = (a, a)",
    "take((a, a))",
    "r.t = (a, a)",
    "l = [(a, a)]\ny: list[B] = l",
    "y: list[B] = [(a, a), b]",
    "s = {(a, a)}\ny: set[B] = s",
    "m = {1: (a, a)}\ny: dict[int, B] = m",
    "m = {(a, a): 1}\ny: dict[B, int] = m",
    "l = [(a, a) for i in 0 to 3]\ny: list[B] = l",
    "l = [(a, a)]\nu = l[0 to 1]\ny: B = u[0]",
    "l = [(a, a)]\nu = l.copy()\ny: list[B] = u",
    "z = (a, a)\nu = z.copy()\ny: B = u",
    "l = [a]\nu = map(l, q => (q, q))\ny: list[B] = u",
    "g = q => (a, a)\ny: B = g(1)",
    "h = mk\ny: B = h(a)",
    "k: fn(A) -> B = mk\ny: B = k(a)",
    "z = (a, a) if c else b\ny: B = z",
    "z = b if c else (a, a)\ny: B = z",
    "z = ((a, a), (a, a))\ny: tuple[B, B] = z",
    "z = [[(a, a)]]\ny: list[list[B]] = z",
    "x = []\nx.append((a, a))\ny: list[B] = x",
];

/// Code and place of each message, and each listed place, by line and column after the
/// lines that name the sizes.
type Placed = (
    Vec<(&'static str, (usize, usize))>,
    Vec<((usize, usize), &'static str)>,
);

fn placed(source: &str) -> Placed {
    let found = answer(source);
    let messages = found
        .messages
        .iter()
        .map(|(code, range, _)| (*code, at_line(source, range.start)))
        .collect();
    let undecided = found
        .undecided
        .iter()
        .map(|(range, module)| (at_line(source, range.start), *module))
        .collect();
    (messages, undecided)
}

/// Each line gives the same answer for a small part as for the part under the limit, whose
/// pair is over it. The small one has no message.
fn hold(cases: &mut Cases, lines: &[&str], wrong: bool) {
    for lines in lines {
        let lines = if wrong {
            format!("{lines}\nwrong: int = y")
        } else {
            lines.to_string()
        };
        cases.case(&lines, || {
            let short = placed(&program(2, &lines));
            let codes: Vec<_> = short.0.iter().map(|(code, _)| *code).collect();
            let expected: &[&str] = if wrong { &["M2030"] } else { &[] };
            assert_eq!(codes, expected, "the short form");
            let long = program(6, &lines);
            assert_eq!(placed(&long), short, "the long form");
        });
    }
}

#[test]
fn a_pair_of_two_parts_under_the_limit_is_the_type_over_it() {
    let mut cases = Cases::default();
    cases.case("a function result", || {
        for level in [4, 6] {
            let source = format!(
                "{}fn f(a: A{level}) -> A{} = (a, a)\n",
                doubled(),
                level + 1
            );
            let found = answer(&source);
            assert!(found.messages.is_empty(), "{level}: {:?}", found.messages);
        }
    });
    hold(&mut cases, &PLACES, false);
    cases.finish();
}

#[test]
fn a_built_type_over_the_limit_is_still_checked() {
    let mut cases = Cases::default();
    let lines: Vec<&str> = PLACES
        .iter()
        .copied()
        .filter(|lines| lines.contains("y: "))
        .collect();
    hold(&mut cases, &lines, true);
    cases.finish();
}

/// 192 MiB, in KiB.
const BUDGET: &str = "196608";

/// Runs `medusa check` in a Linux process that cannot map more than the budget.
fn bounded(source: &str) -> Output {
    let folder = Folder::new();
    std::fs::write(folder.path().join("main.dusa"), source).unwrap();
    Command::new("sh")
        .args([
            "-c",
            "ulimit -v \"$1\" && exec timeout 120 \"$0\" check main.dusa",
        ])
        .arg(medusa())
        .arg(BUDGET)
        // This is about types: ownership has tests of its own.
        .env("MEDUSA_TEST_STAGE", "types")
        .current_dir(folder.path())
        .output()
        .unwrap()
}

/// 26 names that each hold two of the one before, as a tuple or a literal.
fn chain(first: &str, step: impl Fn(&str) -> String, end: &str) -> String {
    let mut source = format!("fn f():\n    x0 = {first}\n");
    for level in 1..=26 {
        let below = format!("x{}", level - 1);
        source.push_str(&format!("    x{level} = {}\n", step(&below)));
    }
    for line in end.lines() {
        source.push_str(&format!("    {line}\n"));
    }
    source
}

fn accepted(source: &str) {
    let output = bounded(source);
    let start: String = text(&output.stderr).chars().take(300).collect();
    assert_eq!(output.status.code(), Some(0), "{start}");
}

/// The last name is no `int`, and saying so fits the budget too.
fn refused(source: &str) {
    let output = bounded(source);
    let said = text(&output.stderr);
    let start: String = said.chars().take(300).collect();
    assert_eq!(output.status.code(), Some(1), "{start}");
    assert!(said.starts_with("error[M2030]"), "{start}");
    assert_eq!(said.matches("error[").count(), 1, "{start}");
}

/// One more level around the expression of the level below.
type Step = fn(&str) -> String;

#[test]
fn twenty_six_pairs_of_pairs_fit_a_fixed_memory_budget() {
    let mut cases = Cases::default();
    let forms: [(&str, Step); 3] = [
        ("tuple", |x| format!("({x}, {x})")),
        ("dictionary", |x| format!("{{1: {x}, 2: {x}}}")),
        ("list", |x| format!("[{x}, {x}]")),
    ];
    for (name, step) in forms {
        for (first, evidence) in [("1", ""), ("[]", "x0.append(1)")] {
            let accept = chain(first, step, evidence);
            cases.case(format!("{name} from {first}"), || accepted(&accept));
            let end = format!("{evidence}\nk: int = x26");
            let refuse = chain(first, step, end.trim_start());
            cases.case(format!("{name} from {first}, refused"), || refused(&refuse));
        }
    }
    cases.finish();
}
