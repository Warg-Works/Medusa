//! M4.10.4: a value with arms gets the answer of the written out `if`.
//!
//! The test makes a statement that uses `a if c else b` or a `match` value, and the same
//! statement written once in each arm of an `if`, and compares the two answers. D-51: these
//! answers may not change when M29 takes the engine out.
//! @spec FR-11, FR-12
use report::Source;
use std::collections::{BTreeMap, BTreeSet};
use std::time::{Duration, Instant};

/// A type of the value that has the arms, with a fresh value of it.
#[derive(Clone, Copy)]
struct Type {
    name: &'static str,
    fresh: &'static str,
}

const LIST: Type = Type {
    name: "list[int]",
    fresh: "[1]",
};
const ROWS: Type = Type {
    name: "list[list[int]]",
    fresh: "[[1]]",
};
const PAIR: Type = Type {
    name: "tuple[list[int], list[int]]",
    fresh: "([1], [2])",
};
const BOX: Type = Type {
    name: "Box",
    fresh: "Box([1])",
};
const TEXT: Type = Type {
    name: "str",
    fresh: "\"s\"",
};

/// A statement that reads a value, with `@` where the value stands.
struct Reader {
    of: Type,
    /// The variable that the statement gives a value, which both forms declare in front.
    result: Option<&'static str>,
    statement: &'static str,
    /// A `move` in an arm is no part of this statement.
    takes: bool,
    /// The value ends the statement, so a `match` can stand there.
    ends: bool,
}

const fn reader(of: Type, result: Option<&'static str>, statement: &'static str) -> Reader {
    Reader {
        of,
        result,
        statement,
        takes: false,
        ends: false,
    }
}

const fn taking(of: Type, result: Option<&'static str>, statement: &'static str) -> Reader {
    Reader {
        of,
        result,
        statement,
        takes: true,
        ends: false,
    }
}

const READERS: [Reader; 30] = [
    Reader {
        ends: true,
        ..taking(LIST, Some("list[int]"), "x = @")
    },
    taking(LIST, Some("list[list[int]]"), "x = [@]"),
    Reader {
        ends: true,
        ..taking(LIST, None, "return @")
    },
    taking(PAIR, None, "(p, q) = @"),
    taking(BOX, Some("list[int]"), "x = (@).n"),
    reader(BOX, None, "_ = len((@).n)"),
    taking(PAIR, Some("list[int]"), "x = (@)[0]"),
    reader(ROWS, None, "_ = len((@)[0])"),
    taking(ROWS, Some("list[int]"), "x = (@)[0]"),
    reader(LIST, None, "_ = len((@)[0 to 1])"),
    reader(LIST, None, "y = (@).copy()"),
    reader(LIST, None, "(@).append(1)"),
    reader(LIST, None, "_ = (@).pop()"),
    taking(LIST, None, "ys = [[0]]\nys.append(@)"),
    reader(LIST, None, "see(@)"),
    reader(LIST, None, "only_read(@)"),
    reader(LIST, None, "change(@)"),
    taking(LIST, None, "own(@)"),
    reader(LIST, None, "own(move (@))"),
    taking(LIST, Some("Box"), "x = Box(@)"),
    reader(ROWS, None, "for e in @:\n    _ = len(e)"),
    reader(ROWS, None, "for e in @:\n    y = e"),
    reader(ROWS, None, "for e in @:\n    e.append(1)"),
    reader(ROWS, None, "y = [len(e) for e in (@)]"),
    reader(ROWS, None, "y = [len(e) for i in [0] for e in (@)]"),
    reader(TEXT, Some("str"), "x = max(@, \"m\")"),
    reader(TEXT, Some("str"), "x = min(\"m\", @)"),
    reader(LIST, None, "z = $\"{@}\""),
    reader(LIST, None, "g = fn () -> int:\n    return len(@)\n_ = g()"),
    taking(TEXT, None, "own_text(@)"),
];

/// Where the value of an arm comes from.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Kind {
    Variable,
    Part,
    Element,
    Lent,
    Fresh,
    Unmarked,
    Read,
    Write,
    Owned,
    Moved,
}

const KINDS: [Kind; 10] = [
    Kind::Variable,
    Kind::Part,
    Kind::Element,
    Kind::Lent,
    Kind::Fresh,
    Kind::Unmarked,
    Kind::Read,
    Kind::Write,
    Kind::Owned,
    Kind::Moved,
];

/// The names of the variables of each arm. A message names an arm by one of them.
const NAMES: [[&str; 8]; 2] = [
    ["av", "hv", "gv", "lv", "mv", "pn", "pr", "po"],
    ["bv", "hw", "gw", "lw", "mw", "qn", "qr", "qo"],
];
const WRITTEN: [&str; 2] = ["pw", "qw"];

struct Arm {
    parameter: Option<String>,
    setup: Option<String>,
    /// The head of a loop around the statement, for a lent loop variable.
    around: Option<String>,
    value: String,
    /// The place of the value, to use it once more behind the statement.
    place: Option<String>,
}

fn arm(side: usize, kind: Kind, of: Type) -> Arm {
    let [variable, part, element, lent, many, unmarked, read, owned] = NAMES[side];
    let (ty, fresh) = (of.name, of.fresh);
    let mut arm = Arm {
        parameter: None,
        setup: None,
        around: None,
        value: String::new(),
        place: None,
    };
    let mut place = |value: String| {
        arm.place = Some(value.clone());
        arm.value = value;
    };
    match kind {
        Kind::Variable | Kind::Moved => {
            place(variable.to_owned());
            arm.setup = Some(format!("{variable} = {fresh}"));
            if kind == Kind::Moved {
                arm.value = format!("(move {variable})");
            }
        }
        Kind::Part => {
            place(format!("{part}[0]"));
            arm.setup = Some(format!("{part} = ({fresh}, 0)"));
        }
        Kind::Element => {
            place(format!("{element}[0]"));
            arm.setup = Some(format!("{element} = [{fresh}]"));
        }
        Kind::Lent => {
            arm.value = lent.to_owned();
            arm.setup = Some(format!("{many} = [{fresh}]"));
            arm.around = Some(format!("for {lent} in {many}:"));
        }
        Kind::Fresh => arm.value = fresh.to_owned(),
        Kind::Unmarked | Kind::Read | Kind::Write | Kind::Owned => {
            let (name, word) = match kind {
                Kind::Unmarked => (unmarked, ""),
                Kind::Read => (read, "read "),
                Kind::Write => (WRITTEN[side], "write "),
                _ => (owned, "owned "),
            };
            place(name.to_owned());
            arm.parameter = Some(format!("{word}{name}: {ty}"));
        }
    }
    arm
}

const HEADER: &str = "record Box:
    n: list[int]
fn see(v: list[int]):
    pass
fn only_read(read v: list[int]):
    pass
fn change(write v: list[int]):
    pass
fn own(owned v: list[int]):
    pass
fn own_text(owned v: str):
    pass
";

#[derive(Clone, Copy)]
enum Form {
    Conditional,
    Match,
}

/// The program around a body, which `value` writes for the two arms.
fn program(reader: &Reader, arms: &[Arm; 2], body: &str, after: Option<usize>) -> String {
    let mut parameters = vec!["c: bool".to_owned(), "n: int".to_owned()];
    parameters.extend(arms.iter().filter_map(|arm| arm.parameter.clone()));
    let returns = reader.statement.starts_with("return");
    let result = if returns { " -> list[int]" } else { "" };
    let mut source = format!("{HEADER}fn f({}){result}:\n", parameters.join(", "));
    for setup in arms.iter().filter_map(|arm| arm.setup.as_ref()) {
        source.push_str(&format!("    {setup}\n"));
    }
    if let Some(ty) = reader.result {
        source.push_str(&format!("    x: {ty}\n"));
    }
    let mut depth = 1;
    for head in arms.iter().filter_map(|arm| arm.around.as_ref()) {
        source.push_str(&format!("{}{head}\n", "    ".repeat(depth)));
        depth += 1;
    }
    for line in body.lines() {
        source.push_str(&format!("{}{line}\n", "    ".repeat(depth)));
    }
    if let Some(place) = after.and_then(|side| arms[side].place.as_ref()) {
        source.push_str(&format!("{}_ = {place}\n", "    ".repeat(depth)));
    }
    if !returns {
        source.push_str("    _ = n\n");
    } else if depth > 1 {
        source.push_str("    return [0]\n");
    }
    source
}

fn with_arms(reader: &Reader, arms: &[Arm; 2], form: Form) -> String {
    let [first, second] = [&arms[0].value, &arms[1].value];
    match form {
        Form::Conditional => reader
            .statement
            .replace('@', &format!("{first} if c else {second}")),
        Form::Match => reader.statement.replace(
            '@',
            &format!("match n:\n    case 1 => {first}\n    case _ => {second}"),
        ),
    }
}

fn written_out(reader: &Reader, arms: &[Arm; 2], form: Form) -> String {
    let condition = match form {
        Form::Conditional => "c",
        Form::Match => "n == 1",
    };
    let mut body = format!("if {condition}:\n");
    for (side, arm) in arms.iter().enumerate() {
        if side == 1 {
            body.push_str("else:\n");
        }
        for line in reader.statement.replace('@', &arm.value).lines() {
            body.push_str(&format!("    {line}\n"));
        }
    }
    body
}

#[derive(PartialEq, Debug)]
struct Answer {
    left_out: bool,
    codes: BTreeSet<&'static str>,
    /// The arm that the first message of each code names. Messages stand in the order of
    /// the source, and the written out form repeats the whole statement, so its order says
    /// nothing about messages for two parts of one statement.
    first: BTreeMap<&'static str, usize>,
    /// What the end of a correct function has to clean up.
    owners: BTreeSet<(String, &'static str)>,
}

/// The arm that a message blames. Two messages only quote source text: the result of `max`
/// and `min` is lent whatever they get (D-48), and a temporary value is no place of an arm
/// (M4.8.1).
fn blamed(message: &str) -> Option<usize> {
    let temporary = message
        .rsplit_once(" out of ")
        .is_some_and(|(_, owner)| owner.starts_with('('));
    if temporary || message.starts_with("Cannot move the result of ") {
        return None;
    }
    message
        .split(|c: char| !c.is_alphanumeric() && c != '_')
        .find_map(|word| (0..2).find(|&side| NAMES[side].contains(&word) || WRITTEN[side] == word))
}

fn answer(source: &str, returns: bool) -> Answer {
    let file = Source::new("main.dusa", source);
    let parsed = syntax::parse(&file);
    assert!(
        parsed.diagnostics.is_empty(),
        "invalid program:\n{source}\n{:?}",
        parsed.diagnostics.first().map(|d| &d.message)
    );
    let checked = check::check(&file, &parsed);
    let mut messages: Vec<_> = checked.diagnostics.iter().collect();
    messages.sort_by_key(|d| d.span.as_ref().map(|span| span.start));
    let mut first = BTreeMap::new();
    for d in &messages {
        if let Some(side) = blamed(&d.message) {
            first.entry(d.code).or_insert(side);
        }
    }
    let left_out = !checked.left_out().is_empty();
    let codes: BTreeSet<_> = messages.iter().map(|d| d.code).collect();
    // The last statement of the function is `_ = n`: what ends behind it is the function.
    let mut owners = BTreeSet::new();
    if !returns && !left_out && codes.is_empty() {
        let last = source.rfind("_ = n").unwrap();
        for exit in checked.exits() {
            if exit.range.start as usize >= last {
                // A variable that the statement declares ends in its arm of the `if`, so
                // only the places of the arms and `x` are compared.
                owners.extend(
                    exit.owners
                        .into_iter()
                        .map(|(_, place, state)| (place.to_string(), state))
                        .filter(|(place, _)| {
                            let root = place.split(['.', '[']).next().unwrap();
                            root == "x"
                                || WRITTEN.contains(&root)
                                || NAMES.iter().flatten().any(|name| *name == root)
                        }),
                );
            }
        }
    }
    Answer {
        left_out,
        codes,
        first,
        owners,
    }
}

/// A fixed sequence of numbers: the same programs in every run.
struct Random(u64);

impl Random {
    fn below(&mut self, limit: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % limit as u64) as usize
    }
}

/// A loop over arms lends unless every arm is fresh or moved, so a `move` in one arm of a
/// loop has no written out form.
fn crosses(reader: &Reader, form: Form, kind: Kind) -> bool {
    (kind != Kind::Moved || reader.takes) && (matches!(form, Form::Conditional) || reader.ends)
}

#[test]
fn a_value_with_arms_gets_the_answer_of_the_written_out_if() {
    let started = Instant::now();
    let mut random = Random(0x004d_342e_3130_2e34);
    let (mut compared, mut refused) = (0, 0);
    let mut differing = Vec::new();
    // One example for each statement and answer, so that one fault does not hide the others.
    let mut seen = BTreeSet::new();
    for (number, reader) in READERS.iter().enumerate() {
        for form in [Form::Conditional, Form::Match] {
            for first in KINDS {
                for second in KINDS {
                    if !crosses(reader, form, first) || !crosses(reader, form, second) {
                        continue;
                    }
                    let arms = [arm(0, first, reader.of), arm(1, second, reader.of)];
                    let after = [None, Some(0), Some(1)][random.below(3)];
                    let returns = reader.statement.starts_with("return");
                    let after = after.filter(|_| !returns);
                    let long = program(reader, &arms, &written_out(reader, &arms, form), after);
                    let short = program(reader, &arms, &with_arms(reader, &arms, form), after);
                    let expected = answer(&long, returns);
                    assert!(
                        expected.codes.iter().all(|code| code.starts_with("M31")),
                        "the written out form has another fault, {:?}:\n{long}",
                        expected.codes
                    );
                    let found = answer(&short, returns);
                    compared += 1;
                    refused += usize::from(!expected.codes.is_empty());
                    if found != expected && seen.insert(number) {
                        differing.push(format!(
                            "{short}written out {expected:?}\nwith arms   {found:?}\n"
                        ));
                    }
                }
            }
        }
    }
    assert!(compared >= 2_000, "only {compared} programs");
    // Both answers are common.
    assert!(
        refused > compared / 5 && refused < compared * 4 / 5,
        "{refused} of {compared} programs are refused"
    );
    assert!(
        differing.is_empty(),
        "{} of {} statements differ:\n{}",
        differing.len(),
        READERS.len(),
        differing.join("----\n")
    );
    assert!(
        started.elapsed() < Duration::from_secs(60),
        "{:?}",
        started.elapsed()
    );
}

/// 3,000 programs of `every_path.rs` miss this: the take of `t` is right on one path only,
/// and it still takes there.
#[test]
fn a_take_that_is_right_on_one_path_only_takes_there() {
    let source = "fn f(c: bool):\n    t = ([1], [2])\n    while c:\n        _ = len(t[1])\n        if c:\n            x = t[0]\n        y = t\n";
    let file = Source::new("main.dusa", source);
    let parsed = syntax::parse(&file);
    assert!(parsed.diagnostics.is_empty(), "invalid program");
    let checked = check::check(&file, &parsed);
    let mut found: Vec<_> = checked
        .diagnostics
        .iter()
        .map(|d| {
            let start = d.span.as_ref().unwrap().start as usize;
            (d.code, source[..start].matches('\n').count() + 1)
        })
        .collect();
    found.sort_by_key(|(_, line)| *line);
    assert_eq!(found, [("M3101", 4), ("M3101", 6)]);
}
