//! M4.11.4: the way a value is written changes nothing. Each origin and use of M4.11.1 and
//! M4.11.2 is written plainly, in parentheses and behind a condition with the same value in
//! both arms, and the checker's own answers are held against each other. No table of right
//! answers stands here. Then what no test noticed before.
//! @spec FR-11, FR-12, NFR-2
mod every;
mod origins;
mod ownership;
mod semantics;
mod support;

use every::Cases;
use origins::{
    CHANGES, ORIGINS, Origin, SLICES, Said, USES, Way, Wrong, function, inside, said, syntax,
};
use ownership::{passes, report, span};

/// Spellings that have to answer exactly as `E.f` does, where `@` is `E` and `~` is `.f`.
const EXACT: [&str; 4] = ["(@)~", "((@))~", "(@~)", "((@~))"];
/// A condition with the same value in both arms, around the record and around the value.
const BOTH_ARMS: [&str; 2] = ["(@ if c else @)~", "(@~ if c else @~)"];

fn written(spelling: &str, origin: &Origin, end: &str) -> String {
    spelling.replace('@', origin.e).replace('~', end)
}

fn program(origin: &Origin, lines: &str, end: &str, spelling: &str) -> String {
    let body = lines.replace('@', &written(spelling, origin, end));
    let sink = if lines.starts_with("sink") {
        "sink: list[list[str]] = []"
    } else {
        ""
    };
    let mut all = inside(origin, Way::Plain, sink, &body);
    let returns = lines.starts_with("return");
    if returns && !origin.head.is_empty() {
        all.push("return [\"e\"]".to_owned());
    }
    let result = if returns { " -> list[str]" } else { "" };
    function(origin.params, result, &all)
}

/// Each code of `once` stands once or, for each arm, twice, and they first appear in order.
fn for_each_arm(once: &[&str], both: &[&str]) -> bool {
    let count = |codes: &[&str], code: &str| codes.iter().filter(|found| **found == code).count();
    let order = |codes: &[&str]| -> Vec<String> {
        let mut seen: Vec<String> = Vec::new();
        for code in codes {
            if !seen.iter().any(|found| found == code) {
                seen.push((*code).to_owned());
            }
        }
        seen
    };
    order(once) == order(both)
        && order(once).iter().all(|code| {
            let (one, two) = (count(once, code), count(both, code));
            two == one || two == 2 * one
        })
}

/// What differs between the answer for the plain spelling and for another one.
fn difference(plain: &Said, other: &Said, both_arms: bool) -> Option<String> {
    let codes = if both_arms {
        for_each_arm(&plain.codes, &other.codes)
    } else {
        plain.codes == other.codes
    };
    if !codes {
        return Some(format!("codes {:?}, not {:?}", other.codes, plain.codes));
    }
    let modules = |said: &Said| -> Vec<&'static str> {
        said.left.iter().map(|(module, _)| *module).collect()
    };
    if modules(plain) != modules(other) {
        return Some(format!("left out {:?}, not {:?}", other.left, plain.left));
    }
    if plain.access != other.access {
        return Some(format!("access {:?}, not {:?}", other.access, plain.access));
    }
    (plain.exits != other.exits).then(|| format!("exits {:?}, not {:?}", other.exits, plain.exits))
}

/// One origin with one use, in each spelling.
fn spell(wrong: &mut Wrong, origin: &Origin, lines: &str, end: &str, stores: bool) {
    let source = program(origin, lines, end, "@~");
    // The syntax refuses to store behind parentheses and into what a call gives.
    if !syntax(&source).is_empty() {
        assert!(stores && origin.e.contains('('), "{source}");
        return;
    }
    let plain = said(&source);
    let spellings = EXACT
        .iter()
        .map(|spelling| (spelling, false))
        .chain(BOTH_ARMS.iter().map(|spelling| (spelling, true)));
    for (spelling, both_arms) in spellings {
        let source = program(origin, lines, end, spelling);
        let refused = syntax(&source);
        if !refused.is_empty() {
            assert!(
                stores && refused.iter().all(|code| *code == "M1016"),
                "{refused:?} in\n{source}"
            );
            continue;
        }
        wrong.tried += 1;
        if let Some(found) = difference(&plain, &said(&source), both_arms) {
            wrong.add(
                format!(
                    "{} | {} | {spelling}: {found}",
                    origin.name,
                    lines.replace('\n', " ")
                ),
                &source,
            );
        }
    }
}

#[test]
fn a_take_and_a_read_answer_the_same_in_every_spelling() {
    let mut wrong = Wrong::default();
    for origin in ORIGINS {
        for use_ in &USES {
            spell(&mut wrong, origin, use_.lines, use_.end, false);
        }
    }
    wrong.finish(7500);
}

#[test]
fn a_change_answers_the_same_in_every_spelling() {
    let mut wrong = Wrong::default();
    for origin in ORIGINS {
        for change in &CHANGES {
            for slices in &SLICES[..2] {
                if !slices.is_empty() && !change.sliced {
                    continue;
                }
                let lines = change.lines.replace('~', slices);
                spell(&mut wrong, origin, &lines, change.end, change.stores);
            }
        }
    }
    wrong.finish(6000);
}

const NOTICED: &str = "record P:
    n: str
fn eat(owned s: str):
    pass
fn k() -> owned fn() -> int:
    return k()
";

fn small(params: &str, lines: &str) -> String {
    let mut source = format!("{NOTICED}fn f({params}):\n");
    for line in lines.lines() {
        source.push_str(&format!("    {line}\n"));
    }
    source
}

#[test]
fn a_fresh_arm_of_a_call_leaves_the_other_callable_maybe_there() {
    let mut cases = Cases::default();
    for call in [
        "(h if c else k())()",
        "(k() if c else h)()",
        "(h if c else k())()\nprint(c)",
    ] {
        cases.case(call, || {
            let source = small(
                "c: bool, owned h: owned fn() -> int",
                &format!("_ = {call}\nreturn"),
            );
            let found = said(&source);
            assert!(found.codes.is_empty(), "{:?} in\n{source}", found.messages);
            let last = found.exits.last().expect("an exit");
            assert!(
                last.iter()
                    .any(|(place, state)| place == "h" && *state == "maybe"),
                "{last:?} in\n{source}"
            );
        });
    }
    cases.finish();
}

#[test]
fn an_arm_that_cannot_be_chosen_asks_for_no_move() {
    let mut cases = Cases::default();
    for lines in [
        "a = \"a\"\nb = \"b\"\neat(move a if True else b)\nprint(b)",
        "a = \"a\"\nb = \"b\"\neat(b if False else move a)\nprint(b)",
    ] {
        cases.case(lines, || passes(&small("", lines)));
    }
    cases.finish();
}

/// One message at the «marked» arm, with these words in it.
fn names_the_arm(params: &str, lines: &str, code: &str, words: &str) {
    let program = ownership::marked(&small(params, lines));
    let (plain, values) = report(&program.source, 1);
    assert_eq!(values[0]["code"], code, "{plain}\nin\n{}", program.source);
    let found = span(&values[0]["span"]);
    let mark = program.primary[0].clone();
    assert!(
        found.start <= mark.start && found.end >= mark.end,
        "{plain}\nin\n{}",
        program.source
    );
    let message = values[0]["message"].as_str().unwrap();
    assert!(message.contains(words), "{plain}\nin\n{}", program.source);
}

#[test]
fn a_fault_in_one_arm_names_that_arm() {
    let mut cases = Cases::default();
    const LOCALS: &str = "a = \"a\"\nb = \"b\"\n";
    for (lines, name) in [
        ("eat(move a if c else «b»)", "pass b to eat"),
        ("eat(«a» if c else move b)", "pass a to eat"),
    ] {
        cases.case(lines, || {
            names_the_arm("c: bool", &format!("{LOCALS}{lines}"), "M3108", name);
        });
    }
    for (lines, name) in [
        ("m = b\nx = a if c else «b»", "use b after"),
        ("m = a\nx = «a» if c else b", "use a after"),
    ] {
        cases.case(lines, || {
            names_the_arm("c: bool", &format!("{LOCALS}{lines}"), "M3101", name);
        });
    }
    for (params, lines, name) in [
        (
            "c: bool, read b: P",
            "a = P(\"a\")\nx = (a if c else «b»).n",
            "b.n",
        ),
        (
            "c: bool, read a: P",
            "b = P(\"b\")\nx = («a» if c else b).n",
            "a.n",
        ),
        (
            "c: bool, n: int, read b: str",
            "a = \"a\"\nx = match n:\n    case 1 => a\n    case _ => «b»",
            "parameter b",
        ),
    ] {
        cases.case(lines, || names_the_arm(params, lines, "M3107", name));
    }
    cases.finish();
}
