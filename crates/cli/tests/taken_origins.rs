//! M4.11.1: what is taken is judged by where it comes from. Each origin, each use that takes
//! or reads and each way of writing are crossed. The right answer comes from who holds the
//! origin and from what the use does with it. No code of the checker is asked for it.
//! @spec FR-11, FR-12, NFR-2
mod every;
mod origins;
mod ownership;
mod semantics;
mod support;

use every::Cases;
use origins::{
    ALWAYS, CLAUSES, Clause, DECLARED, Held, Kind, LOOP_READ, ORIGINS, Origin, USES, Use, WAYS,
    Way, Wrong, behind, function, inside, said,
};
use ownership::{answer, report};
use std::collections::BTreeSet;

/// The message that a use of a value of this holder gets, if any.
fn refused(kind: Kind, held: Held) -> Option<&'static str> {
    use Held::{Caller, Function, Lender, Nobody, Unsaid};
    match (kind, held) {
        (Kind::Read, _) | (_, Nobody) => None,
        (Kind::Loop, _) | (_, Lender) => Some("M3107"),
        (Kind::Give, Function | Caller | Unsaid) => Some("M3108"),
        (Kind::Take | Kind::Moved, Caller) => Some("M3110"),
        (Kind::Take | Kind::Moved, Function | Unsaid) => None,
    }
}

fn expected(kind: Kind, arms: &[Held]) -> BTreeSet<&'static str> {
    arms.iter()
        .filter_map(|&held| refused(kind, held))
        .collect()
}

fn names(list: &[&str]) -> BTreeSet<String> {
    list.iter().map(|name| (*name).to_owned()).collect()
}

/// Hold one program against the expected codes, and one that passes against the names that
/// its exits have to list and may not list.
fn judge(
    wrong: &mut Wrong,
    what: String,
    source: &str,
    codes: &BTreeSet<&'static str>,
    listing: Option<(BTreeSet<String>, BTreeSet<String>)>,
) {
    wrong.tried += 1;
    let found = said(source);
    if found.code_set() != *codes || !found.left.is_empty() {
        wrong.add(
            format!(
                "{what}: expected {codes:?}, found {:?} left out {:?}",
                found.codes, found.left
            ),
            source,
        );
    } else if codes.is_empty()
        && let Some((listed, tracked)) = listing
    {
        let seen: BTreeSet<_> = found.listed().intersection(&tracked).cloned().collect();
        if seen != listed {
            wrong.add(format!("{what}: lists {seen:?}, not {listed:?}"), source);
        }
    }
}

/// The program of one origin, one use and one way, with the names to hold its exits against.
fn made(origin: &Origin, use_: &Use, way: Way) -> (String, BTreeSet<String>, BTreeSet<String>) {
    let value = way.write(origin.e, use_.end);
    let body = use_.lines.replace('@', &value);
    let before = if use_.lines.starts_with("sink") {
        "sink: list[list[str]] = []"
    } else {
        ""
    };
    let mut lines = inside(origin, way, before, &body);
    let returns = use_.lines.starts_with("return");
    if returns && !origin.head.is_empty() {
        lines.push("return [\"e\"]".to_owned());
    }
    let result = if returns { " -> list[str]" } else { "" };
    let source = function(origin.params, result, &lines);
    let mut listed = names(origin.listed);
    let mut tracked: BTreeSet<_> = names(origin.listed);
    tracked.extend(names(origin.never));
    tracked.extend(names(origin.spent));
    tracked.extend(names(&["other"]));
    if way.beside() {
        listed.extend(names(origin.spent));
    }
    if way.needs_other() {
        listed.extend(names(&["other"]));
    }
    // A loop that only reads owns its variable only when every arm hands its elements over.
    if use_.lines == LOOP_READ {
        tracked.insert("x".to_owned());
        if way
            .arms(origin.held)
            .iter()
            .all(|&held| held == Held::Nobody)
        {
            listed.insert("x".to_owned());
        }
    }
    (source, listed, tracked)
}

#[test]
fn a_part_of_each_origin_gets_the_answer_of_its_holder() {
    let mut wrong = Wrong::default();
    for origin in ORIGINS {
        for use_ in &USES {
            for way in WAYS {
                // The syntax allows a `match` value only behind `=` and `return`.
                if way.matches() && !["y = @", "return @"].contains(&use_.lines) {
                    continue;
                }
                let (source, listed, tracked) = made(origin, use_, way);
                // A return inside a loop leaves the rest of what the loop goes over.
                let listing = (use_.lines != "return @" || origin.head.is_empty())
                    .then_some((listed, tracked));
                judge(
                    &mut wrong,
                    format!(
                        "{} | {} | {way:?}",
                        origin.name,
                        use_.lines.replace('\n', " ")
                    ),
                    &source,
                    &expected(use_.kind, &way.arms(origin.held)),
                    listing,
                );
            }
        }
    }
    wrong.finish(8000);
}

/// The uses that can stand in a comprehension.
const EXPRESSIONS: [(&str, Kind); 10] = [
    ("@", Kind::Take),
    ("own(@)", Kind::Give),
    ("keep(@)", Kind::Give),
    ("W(@)", Kind::Give),
    ("g(@)", Kind::Give),
    ("own(move (@))", Kind::Moved),
    ("[x for x in @]", Kind::Loop),
    ("see(@)", Kind::Read),
    ("len(@)", Kind::Read),
    ("(@).copy()", Kind::Read),
];

fn comprehension(clause: &Clause, expression: &str, way: Way) -> String {
    let element = expression.replace('@', &way.write("r", ".xs"));
    let mut lines = Vec::new();
    if !clause.setup.is_empty() {
        lines.push(clause.setup.to_owned());
    }
    lines.push(format!("_ = [{element} {}]", clause.clause));
    function(clause.params, "", &lines)
}

#[test]
fn the_variable_of_a_comprehension_is_held_like_a_loop_variable() {
    let mut wrong = Wrong::default();
    for clause in CLAUSES {
        for (expression, kind) in EXPRESSIONS {
            for way in [
                Way::Plain,
                Way::Paren,
                Way::Twice,
                Way::Same,
                Way::Fresh,
                Way::Whole,
            ] {
                let source = comprehension(clause, expression, way);
                let listed = if clause.clause == "for r in l" {
                    names(&["l"])
                } else {
                    BTreeSet::new()
                };
                judge(
                    &mut wrong,
                    format!("{} | {expression} | {way:?}", clause.name),
                    &source,
                    &expected(kind, &way.arms(clause.held)),
                    Some((listed, names(&["l", "ps"]))),
                );
            }
        }
    }
    wrong.finish(300);
}

/// A value that is not a part of a record.
struct Direct {
    name: &'static str,
    params: &'static str,
    setup: &'static str,
    head: &'static str,
    v: &'static str,
    held: Held,
    /// Variables that the end lists whatever the use does.
    keeps: &'static [&'static str],
    /// The variable that a take of the value ends.
    gives: &'static str,
    never: &'static [&'static str],
    /// The variable that the expression moves.
    spent: &'static str,
}

const fn direct(
    name: &'static str,
    params: &'static str,
    setup: &'static str,
    v: &'static str,
    held: Held,
) -> Direct {
    Direct {
        name,
        params,
        setup,
        head: "",
        v,
        held,
        keeps: &[],
        gives: "",
        never: &[],
        spent: "",
    }
}

impl Direct {
    const fn looped(mut self, head: &'static str) -> Self {
        self.head = head;
        self
    }
    const fn keeps(mut self, names: &'static [&'static str]) -> Self {
        self.keeps = names;
        self
    }
    const fn gives(mut self, name: &'static str) -> Self {
        self.gives = name;
        self
    }
    const fn never(mut self, names: &'static [&'static str]) -> Self {
        self.never = names;
        self
    }
    const fn spends(mut self, name: &'static str) -> Self {
        self.spent = name;
        self
    }
}

use Held::{Caller, Function, Lender, Nobody, Unsaid};

/// Values of type `list[str]`.
const LISTS: &[Direct] = &[
    direct("literal", "", "", "[\"v\"]", Nobody),
    direct("call", "", "", "loadxs()", Nobody),
    direct("copy", "", "a = [\"a\"]", "a.copy()", Nobody).keeps(&["a"]),
    direct("moved", "", "a = [\"a\"]", "move a", Nobody).spends("a"),
    direct("local", "", "a = [\"a\"]", "a", Function).gives("a"),
    direct("owned parameter", "owned a: list[str]", "", "a", Function).gives("a"),
    direct("write parameter", "write a: list[str]", "", "a", Caller).never(&["a"]),
    direct("parameter without a word", "a: list[str]", "", "a", Unsaid),
    direct("read parameter", "read a: list[str]", "", "a", Lender).never(&["a"]),
    direct("element of a local", "", "m = [[\"a\"]]", "m[0]", Lender).keeps(&["m"]),
    direct("slice element", "", "m = [[\"a\"]]", "m[0 to 1][0]", Lender).keeps(&["m"]),
    direct("variadic element", "*v: list[str]", "", "v[0]", Lender).never(&["v"]),
    direct("loop variable", "", "m = [[\"a\"]]", "r", Lender)
        .looped("for r in m:")
        .keeps(&["m"])
        .never(&["r"]),
    direct("handed loop variable", "", "m = [[\"a\"]]", "r", Function)
        .looped("for r in move m:")
        .gives("r"),
];

/// Values of type `str`.
const TEXTS: &[Direct] = &[
    direct("max of two", "", "a = \"a\"", "max(a, \"z\")", Lender).keeps(&["a"]),
    direct("min of a list", "", "m = [\"a\"]", "min(m)", Lender).keeps(&["m"]),
    direct("max of a fresh list", "", "", "max([\"a\"])", Lender),
    direct("constant", "", "", "T", Lender),
    direct("literal", "", "", "\"v\"", Nobody),
    direct("local", "", "a = \"a\"", "a", Function).gives("a"),
    direct("write parameter", "write a: str", "", "a", Caller).never(&["a"]),
    direct("parameter without a word", "a: str", "", "a", Unsaid),
    direct("read parameter", "read a: str", "", "a", Lender).never(&["a"]),
];

const TEXT_DECLARED: &str = "record W:
    xs: str
T = \"t\"
fn see(x: str):
    print(x)
fn own(owned x: str):
    pass
fn keep(x: str) -> str:
    return x
";

const TEXT_ALWAYS: &str = "c: bool, n: int, g: fn(owned str) -> unit";

/// The ways to write a value that stands for itself.
const SPELLINGS: [&str; 7] = [
    "@",
    "(@)",
    "((@))",
    "(@ if c else @)",
    "(@ if c else other)",
    "(@ if c else fresh)",
    "match n:\n    case 1 => @\n    case _ => @",
];

fn direct_program(value: &Direct, text: bool, use_: &Use, spelling: &str, public: bool) -> String {
    let (other, fresh, ty) = if text {
        ("\"o\"", "\"f\"", "str")
    } else {
        ("[\"o\"]", "[\"f\"]", "list[str]")
    };
    let written = spelling.replace("fresh", fresh).replace('@', value.v);
    let mut lines = Vec::new();
    if !value.setup.is_empty() {
        lines.push(value.setup.to_owned());
    }
    if use_.lines.starts_with("sink") {
        lines.push(format!("sink: list[{ty}] = []"));
    }
    let indent = if value.head.is_empty() { "" } else { "    " };
    if !value.head.is_empty() {
        lines.push(value.head.to_owned());
    }
    if spelling.contains("other") {
        lines.push(format!("{indent}other = {other}"));
    }
    for line in use_.lines.replace('@', &written).lines() {
        lines.push(format!("{indent}{line}"));
    }
    let returns = use_.lines.starts_with("return");
    if returns && !value.head.is_empty() {
        lines.push(format!("return {fresh}"));
    }
    let result = if returns {
        format!(" -> {ty}")
    } else {
        String::new()
    };
    let (declared, always) = if text {
        (TEXT_DECLARED, TEXT_ALWAYS)
    } else {
        (DECLARED, ALWAYS)
    };
    let source = behind(declared, always, value.params, &result, &lines);
    if public {
        source.replace("\nfn f(", "\npublic fn f(")
    } else {
        source
    }
}

/// Who holds each arm of a spelling.
fn direct_arms(spelling: &str, held: Held) -> Vec<Held> {
    if spelling.contains("other") {
        vec![held, Held::Function]
    } else if spelling.contains("fresh") {
        vec![held, Held::Nobody]
    } else {
        vec![held]
    }
}

fn cross_direct(wrong: &mut Wrong, values: &[Direct], text: bool, public: bool) {
    for value in values {
        for use_ in &USES {
            // Unpacking and calls need other types, and a text is not gone over here.
            if use_.end != ".xs" || (text && use_.lines.contains("for x")) {
                continue;
            }
            for spelling in SPELLINGS {
                if spelling.starts_with("match") && !["y = @", "return @"].contains(&use_.lines) {
                    continue;
                }
                let source = direct_program(value, text, use_, spelling, public);
                let held = if public && value.held == Held::Unsaid {
                    Held::Lender
                } else {
                    value.held
                };
                let arms = direct_arms(spelling, held);
                let beside = arms.len() > 1;
                let takes = matches!(use_.kind, Kind::Take | Kind::Moved);
                let mut listed = names(value.keeps);
                let mut tracked = listed.clone();
                tracked.extend(names(value.never));
                if !value.gives.is_empty() {
                    tracked.insert(value.gives.to_owned());
                    if !takes || beside {
                        listed.insert(value.gives.to_owned());
                    }
                }
                if !value.spent.is_empty() {
                    tracked.insert(value.spent.to_owned());
                    if beside {
                        listed.insert(value.spent.to_owned());
                    }
                }
                if spelling.contains("other") {
                    tracked.insert("other".to_owned());
                    listed.insert("other".to_owned());
                }
                let returns = use_.lines.starts_with("return") && !value.head.is_empty();
                judge(
                    wrong,
                    format!(
                        "{}{} | {} | {}",
                        if public { "public " } else { "" },
                        value.name,
                        use_.lines.replace('\n', " "),
                        spelling.replace('\n', " ")
                    ),
                    &source,
                    &expected(use_.kind, &arms),
                    (!returns).then_some((listed, tracked)),
                );
            }
        }
    }
}

#[test]
fn a_whole_value_of_each_origin_gets_the_answer_of_its_holder() {
    let mut wrong = Wrong::default();
    cross_direct(&mut wrong, LISTS, false, false);
    cross_direct(&mut wrong, TEXTS, true, false);
    // In a `public` function a parameter without a word is only lent.
    let unsaid =
        [direct("parameter without a word", "a: list[str]", "", "a", Unsaid).never(&["a"])];
    cross_direct(&mut wrong, &unsaid, false, true);
    wrong.finish(1800);
}

const NAMED: &str = "record P:
    n: str
record L:
    xs: list[str]
record R:
    s: str
fn keep(x: str) -> str:
    return x
fn eat(owned x: str):
    pass
fn load() -> list[P]:
    return load()
fn lists() -> list[L]:
    return lists()
";

/// The declarations, then `f` with these parameters and lines.
fn named(params: &str, lines: &str) -> String {
    let lines: Vec<_> = lines.lines().map(str::to_owned).collect();
    behind(NAMED, "c: bool", params, "", &lines)
}

/// So many messages of this code, all on the line that holds `at`, and no function left out.
fn only(source: &str, code: &str, count: usize, at: &str) {
    let (messages, left) = answer(source);
    let line = source[..source.find(at).expect("the line")]
        .matches('\n')
        .count()
        + 1;
    let found: Vec<_> = messages
        .iter()
        .map(|(code, line, _)| (*code, *line))
        .collect();
    assert_eq!(
        found,
        vec![(code, line); count],
        "{messages:?} in\n{source}"
    );
    assert!(left.is_empty(), "{left:?} in\n{source}");
    report(source, count);
}

#[test]
fn the_reported_programs_are_refused() {
    let mut cases = Cases::default();
    const TWO: &str = "p = P(\"a\")\nq = P(\"b\")\n";
    // R5: a part of a conditional value is handed to a call.
    for (params, lines, code, count) in [
        (
            "",
            "y = keep((p if c else q).n)\nprint(p.n, q.n, y)",
            "M3108",
            2,
        ),
        ("", "eat((p if c else q).n)", "M3108", 2),
        ("", "y = R((p if c else q).n)", "M3108", 2),
        (
            "g: fn(owned str) -> str",
            "y = g((p if c else q).n)",
            "M3108",
            2,
        ),
        (
            "",
            "t = (\"a\", \"b\")\nu = (\"c\", \"d\")\ny = keep((t if c else u)[0])",
            "M3108",
            2,
        ),
    ] {
        let source = named(params, &format!("{TWO}{lines}"));
        let at = if lines.contains("(t if") {
            "(t if"
        } else {
            "(p if"
        };
        cases.case(lines, || only(&source, code, count, at));
    }
    // R6: a loop gives away the elements of a part of a conditional value.
    const LOOP: &str = "for x in (p if c else q).xs:\n    y = x\nprint(p.xs, q.xs)";
    for (params, lines) in [
        ("", format!("p = L([\"a\"])\nq = L([\"b\"])\n{LOOP}")),
        ("p: L, q: L", LOOP.to_owned()),
        (
            "",
            "p = L([\"a\"])\nq = L([\"b\"])\ny = [x for x in (p if c else q).xs]".to_owned(),
        ),
        (
            "",
            "for x in (lists()[0] if c else lists()[1]).xs:\n    y = x".to_owned(),
        ),
    ] {
        let source = named(params, &lines);
        let at = if lines.contains("y = x") {
            "y = x"
        } else {
            "y = [x"
        };
        cases.case(lines.clone(), || only(&source, "M3107", 1, at));
    }
    // R7: a part of a lent element stands in an arm. Then those that pass today.
    for (params, lines, count) in [
        ("", "a = P(\"a\")\ny = (load()[0] if c else a).n", 1),
        ("", "y = (load()[0] if c else load()[1]).n", 2),
        (
            "xs: list[tuple[str, str]]",
            "a = (\"a\", \"b\")\ny = (xs[0 to 2][0] if c else a)[0]",
            1,
        ),
        ("", "y = (load()[0]).n", 1),
        ("", "l = [(\"a\", \"b\")]\ny = ((move l)[0])[1]", 1),
        (
            "xs: list[tuple[tuple[str, str], int]]",
            "(x, y) = (xs[0 to 1][0])[0]",
            1,
        ),
    ] {
        let source = named(params, lines);
        let at = lines.lines().last().expect("a line");
        cases.case(lines, || {
            let (messages, left) = answer(&source);
            let line = source[..source.find(at).expect("the line")]
                .matches('\n')
                .count()
                + 1;
            assert!(
                !messages.is_empty()
                    && messages
                        .iter()
                        .all(|(code, found, _)| *code == "M3107" && *found == line),
                "{messages:?} in\n{source}"
            );
            assert!(left.is_empty(), "{left:?} in\n{source}");
            if count == 2 {
                assert_eq!(messages.len(), 2, "one for each arm: {messages:?}");
            }
            report(&source, messages.len());
        });
    }
    const ROWS: &str = "a = [[\"a\"]]\nb = [[\"b\"]]\n";
    cases.case("a loop over an element of an arm", || {
        let source = named(
            "",
            &format!("{ROWS}for x in (move a if c else b)[0]:\n    y = x"),
        );
        only(&source, "M3107", 1, "y = x");
    });
    cases.case("its variable is never listed", || {
        let source = named(
            "",
            &format!("{ROWS}for x in (a if c else b)[0]:\n    print(x)"),
        );
        let found = said(&source);
        assert!(found.codes.is_empty(), "{:?}", found.messages);
        assert!(found.left.is_empty(), "{:?}", found.left);
        let listed = found.listed();
        assert!(!listed.contains("x"), "{:?} in\n{source}", found.exits);
        assert!(listed.contains("a") && listed.contains("b"), "{listed:?}");
    });
    cases.case("a copied loop variable is copied", || {
        let source = named(
            "ns: list[int]",
            "for m in ns:\n    y = m\n    ys = [m, y]\nprint(ns)",
        );
        let (messages, left) = answer(&source);
        assert!(
            messages.is_empty() && left.is_empty(),
            "{messages:?} {left:?}"
        );
    });
    cases.finish();
}
