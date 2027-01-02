//! Where a value can come from, for the tests of M4.11: each origin with who holds it and
//! whether it may be changed, the ways to write it, and what the checker says of a program.
#![allow(dead_code)] // each test uses its own part
use report::Source;
use std::collections::BTreeSet;

/// The declarations in front of every made program. The calls that give records back are
/// recursive, so that no closure has to build a callable.
pub const DECLARED: &str = "record P:
    n: str
record B:
    xs: list[str]
    ts: tuple[list[str], list[str]]
    h: owned fn() -> int
    rows: list[list[str]]
    ps: list[P]
    fs: list[write fn() -> int]
component D:
    b: B
    fn drop():
        pass
record W:
    xs: list[str]
fn load() -> B:
    return load()
fn loads() -> list[B]:
    return loads()
fn loadd() -> D:
    return loadd()
fn view(ps: list[B]) -> slice[B]:
    return ps[0 to 1]
fn viewed(write ps: list[B]) -> slice[write B]:
    return viewed(ps)
fn see(x: list[str]):
    print(len(x))
fn own(owned x: list[str]):
    pass
fn keep(x: list[str]) -> list[str]:
    return x
fn loadxs() -> list[str]:
    return loadxs()
fn bump(write x: list[str]):
    x.append(\"z\")
";

/// The parameters that every made `f` has in front of those of its origin.
pub const ALWAYS: &str = "c: bool, n: int, g: fn(owned list[str]) -> unit";

/// Who holds a value.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Held {
    /// Fresh or moved: whoever reads the expression may have it.
    Nobody,
    /// A local, an `owned` parameter or a loop variable that was handed over.
    Function,
    /// A `write` parameter: the caller wants a value back.
    Caller,
    /// A parameter without a word, as a whole. It becomes `owned` when it is taken.
    Unsaid,
    /// Only lent: an element, a view, a part of a parameter that is read, a lent variable.
    Lender,
}

/// A record of type `B` and how a function came to it.
#[derive(Clone, Copy)]
pub struct Origin {
    pub name: &'static str,
    pub params: &'static str,
    pub setup: &'static str,
    /// The loops that the use stands in, each line with its own indentation.
    pub head: &'static str,
    pub e: &'static str,
    pub held: Held,
    /// May a part of it be changed?
    pub changes: bool,
    /// Variables of the origin that hold owners, and that the function still has at the end.
    pub listed: &'static [&'static str],
    /// Variables of the origin that no exit may list.
    pub never: &'static [&'static str],
    /// Variables that the expression itself moves.
    pub spent: &'static [&'static str],
}

const fn origin(
    name: &'static str,
    params: &'static str,
    setup: &'static str,
    e: &'static str,
    held: Held,
    changes: bool,
) -> Origin {
    Origin {
        name,
        params,
        setup,
        head: "",
        e,
        held,
        changes,
        listed: &[],
        never: &[],
        spent: &[],
    }
}

use Held::{Caller, Function, Lender, Nobody};

impl Origin {
    const fn looped(mut self, head: &'static str) -> Self {
        self.head = head;
        self
    }
    const fn lists(mut self, names: &'static [&'static str]) -> Self {
        self.listed = names;
        self
    }
    const fn never(mut self, names: &'static [&'static str]) -> Self {
        self.never = names;
        self
    }
    const fn spends(mut self, names: &'static [&'static str]) -> Self {
        self.spent = names;
        self
    }
}

const LOCAL_LIST: &str = "l = [load()]";
const PLAIN: &str = "ps: list[B]";
const READ: &str = "read ps: list[B]";
const WRITE: &str = "write ps: list[B]";
const OWNED: &str = "owned ps: list[B]";

/// Every record origin of the table of M4.
pub const ORIGINS: &[Origin] = &[
    origin("fresh call", "", "", "load()", Nobody, true),
    origin("moved local", "", "b = load()", "(move b)", Nobody, true).spends(&["b"]),
    origin("local", "", "b = load()", "b", Function, true).lists(&["b"]),
    origin("owned parameter", "owned p: B", "", "p", Function, true).lists(&["p"]),
    origin("write parameter", "write p: B", "", "p", Caller, true).never(&["p"]),
    origin("part of a parameter", "p: B", "", "p", Lender, false).never(&["p"]),
    origin("read parameter", "read p: B", "", "p", Lender, false).never(&["p"]),
    origin("variadic element", "*v: B", "", "v[0]", Lender, false).never(&["v"]),
    origin("variadic slice", "*v: B", "", "v[0 to 1][0]", Lender, false).never(&["v"]),
    origin("element of a local", "", LOCAL_LIST, "l[0]", Lender, true).lists(&["l"]),
    origin("element of a parameter", PLAIN, "", "ps[0]", Lender, false).never(&["ps"]),
    origin("element of read", READ, "", "ps[0]", Lender, false).never(&["ps"]),
    origin("element of write", WRITE, "", "ps[0]", Lender, true).never(&["ps"]),
    origin("element of owned", OWNED, "", "ps[0]", Lender, true).lists(&["ps"]),
    origin(
        "slice of a local",
        "",
        LOCAL_LIST,
        "l[0 to 1][0]",
        Lender,
        true,
    )
    .lists(&["l"]),
    origin(
        "slice of a parameter",
        PLAIN,
        "",
        "ps[0 to 1][0]",
        Lender,
        false,
    )
    .never(&["ps"]),
    origin("slice of read", READ, "", "ps[0 to 1][0]", Lender, false).never(&["ps"]),
    origin("slice of write", WRITE, "", "ps[0 to 1][0]", Lender, true).never(&["ps"]),
    origin("slice of owned", OWNED, "", "ps[0 to 1][0]", Lender, true).lists(&["ps"]),
    origin(
        "two slices of a local",
        "",
        LOCAL_LIST,
        "l[0 to 1][0 to 1][0]",
        Lender,
        true,
    )
    .lists(&["l"]),
    origin(
        "two slices of a parameter",
        PLAIN,
        "",
        "ps[0 to 1][0 to 1][0]",
        Lender,
        false,
    )
    .never(&["ps"]),
    origin(
        "two slices of write",
        WRITE,
        "",
        "ps[0 to 1][0 to 1][0]",
        Lender,
        true,
    )
    .never(&["ps"]),
    // A view of type `slice[T]` only allows reads, whatever word stands in front (D-53).
    origin("slice[T]", "s: slice[B]", "", "s[0]", Lender, false),
    origin(
        "write slice[T]",
        "write s: slice[B]",
        "",
        "s[0]",
        Lender,
        false,
    ),
    origin(
        "owned slice[T]",
        "owned s: slice[B]",
        "",
        "s[0]",
        Lender,
        false,
    ),
    origin(
        "copy slice[T]",
        "copy s: slice[B]",
        "",
        "s[0]",
        Lender,
        false,
    ),
    origin(
        "slice[write T]",
        "s: slice[write B]",
        "",
        "s[0]",
        Lender,
        true,
    ),
    origin(
        "read slice[write T]",
        "read s: slice[write B]",
        "",
        "s[0]",
        Lender,
        false,
    ),
    origin(
        "write slice[write T]",
        "write s: slice[write B]",
        "",
        "s[0]",
        Lender,
        true,
    ),
    origin(
        "owned slice[write T]",
        "owned s: slice[write B]",
        "",
        "s[0]",
        Lender,
        true,
    ),
    origin(
        "slice of slice[T]",
        "s: slice[B]",
        "",
        "s[0 to 1][0]",
        Lender,
        false,
    ),
    origin(
        "slice of slice[write T]",
        "s: slice[write B]",
        "",
        "s[0 to 1][0]",
        Lender,
        true,
    ),
    origin(
        "local tuple part",
        "",
        "tu = (load(), 1)",
        "tu[0]",
        Function,
        true,
    )
    .lists(&["tu"]),
    origin(
        "tuple part of a parameter",
        "tu: tuple[B, int]",
        "",
        "tu[0]",
        Lender,
        false,
    )
    .never(&["tu"]),
    origin(
        "tuple part of write",
        "write tu: tuple[B, int]",
        "",
        "tu[0]",
        Caller,
        true,
    )
    .never(&["tu"]),
    origin(
        "tuple part of owned",
        "owned tu: tuple[B, int]",
        "",
        "tu[0]",
        Function,
        true,
    )
    .lists(&["tu"]),
    origin("fresh tuple part", "", "", "(load(), 1)[0]", Nobody, true),
    origin("element of a call", "", "", "loads()[0]", Lender, true),
    origin(
        "slice of a call",
        "",
        "",
        "loads()[0 to 1][0]",
        Lender,
        true,
    ),
    origin(
        "element of a moved list",
        "",
        LOCAL_LIST,
        "(move l)[0]",
        Lender,
        true,
    )
    .spends(&["l"]),
    origin(
        "dictionary entry",
        "",
        "d = {1: load()}",
        "d[1]",
        Lender,
        true,
    )
    .lists(&["d"]),
    origin(
        "entry of a parameter",
        "d: dict[int, B]",
        "",
        "d[1]",
        Lender,
        false,
    )
    .never(&["d"]),
    origin(
        "entry of read",
        "read d: dict[int, B]",
        "",
        "d[1]",
        Lender,
        false,
    )
    .never(&["d"]),
    origin(
        "entry of write",
        "write d: dict[int, B]",
        "",
        "d[1]",
        Lender,
        true,
    )
    .never(&["d"]),
    origin(
        "entry of owned",
        "owned d: dict[int, B]",
        "",
        "d[1]",
        Lender,
        true,
    )
    .lists(&["d"]),
    origin("view from a call", PLAIN, "", "view(ps)[0]", Lender, false).never(&["ps"]),
    origin("view of write", WRITE, "", "view(ps)[0]", Lender, false).never(&["ps"]),
    origin(
        "writable view from a call",
        WRITE,
        "",
        "viewed(ps)[0]",
        Lender,
        true,
    )
    .never(&["ps"]),
    origin(
        "behind a destructor",
        "",
        "d = loadd()",
        "d.b",
        Lender,
        true,
    )
    .lists(&["d"]),
    origin("owned destructor", "owned d: D", "", "d.b", Lender, true).lists(&["d"]),
    origin("write destructor", "write d: D", "", "d.b", Lender, true).never(&["d"]),
    origin("fresh destructor", "", "", "loadd().b", Lender, true),
    origin("loop over a local", "", LOCAL_LIST, "r", Lender, true)
        .looped("for r in l:")
        .lists(&["l"])
        .never(&["r"]),
    origin("loop over a parameter", PLAIN, "", "r", Lender, false)
        .looped("for r in ps:")
        .never(&["r", "ps"]),
    origin("loop over read", READ, "", "r", Lender, false)
        .looped("for r in ps:")
        .never(&["r", "ps"]),
    origin("loop over write", WRITE, "", "r", Lender, true)
        .looped("for r in ps:")
        .never(&["r", "ps"]),
    origin("loop over owned", OWNED, "", "r", Lender, true)
        .looped("for r in ps:")
        .lists(&["ps"])
        .never(&["r"]),
    origin(
        "loop over a slice of a local",
        "",
        LOCAL_LIST,
        "r",
        Lender,
        true,
    )
    .looped("for r in l[0 to 1]:")
    .lists(&["l"])
    .never(&["r"]),
    origin("loop over a slice", PLAIN, "", "r", Lender, false)
        .looped("for r in ps[0 to 1]:")
        .never(&["r", "ps"]),
    origin("loop over a slice of write", WRITE, "", "r", Lender, true)
        .looped("for r in ps[0 to 1]:")
        .never(&["r", "ps"]),
    origin("loop over slice[T]", "s: slice[B]", "", "r", Lender, false)
        .looped("for r in s:")
        .never(&["r"]),
    origin(
        "loop over slice[write T]",
        "s: slice[write B]",
        "",
        "r",
        Lender,
        true,
    )
    .looped("for r in s:")
    .never(&["r"]),
    origin(
        "loop over read slice[write T]",
        "read s: slice[write B]",
        "",
        "r",
        Lender,
        false,
    )
    .looped("for r in s:")
    .never(&["r"]),
    origin(
        "loop over a given list",
        "",
        LOCAL_LIST,
        "r",
        Function,
        true,
    )
    .looped("for r in move l:")
    .lists(&["r"]),
    origin("loop over a call", "", "", "r", Function, true)
        .looped("for r in loads():")
        .lists(&["r"]),
    origin(
        "loop in a loop over a local",
        "",
        "grid = [[load()]]",
        "r",
        Lender,
        true,
    )
    .looped("for row in grid:\n    for r in row:")
    .lists(&["grid"])
    .never(&["r", "row"]),
    origin(
        "loop in a loop over a parameter",
        "grid: list[list[B]]",
        "",
        "r",
        Lender,
        false,
    )
    .looped("for row in grid:\n    for r in row:")
    .never(&["r", "row", "grid"]),
];

/// The variable of a comprehension, with the clause that gives it.
#[derive(Clone, Copy)]
pub struct Clause {
    pub name: &'static str,
    pub params: &'static str,
    pub setup: &'static str,
    pub clause: &'static str,
    pub held: Held,
    pub changes: bool,
}

const fn clause(
    name: &'static str,
    params: &'static str,
    setup: &'static str,
    clause: &'static str,
    held: Held,
    changes: bool,
) -> Clause {
    Clause {
        name,
        params,
        setup,
        clause,
        held,
        changes,
    }
}

pub const CLAUSES: &[Clause] = &[
    clause(
        "comprehension over a local",
        "",
        LOCAL_LIST,
        "for r in l",
        Lender,
        true,
    ),
    clause(
        "comprehension over a parameter",
        PLAIN,
        "",
        "for r in ps",
        Lender,
        false,
    ),
    clause(
        "comprehension over write",
        WRITE,
        "",
        "for r in ps",
        Lender,
        true,
    ),
    clause(
        "comprehension over a given list",
        "",
        LOCAL_LIST,
        "for r in move l",
        Function,
        true,
    ),
    clause(
        "comprehension over a call",
        "",
        "",
        "for r in loads()",
        Function,
        true,
    ),
];

/// What a use does with its value.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// An assignment, a literal, a return, an insertion, `drop`, unpacking or an owned call.
    Take,
    /// An argument for a parameter that takes it, without `move`.
    Give,
    /// The same with `move`.
    Moved,
    /// A loop or a comprehension that takes the elements.
    Loop,
    Read,
}

pub struct Use {
    /// The lines, with `@` where the value stands.
    pub lines: &'static str,
    /// The field of the record that has the type that the use needs.
    pub end: &'static str,
    pub kind: Kind,
}

const fn used(lines: &'static str, end: &'static str, kind: Kind) -> Use {
    Use { lines, end, kind }
}

pub const LOOP_READ: &str = "for x in @:\n    print(x)";

pub const USES: [Use; 19] = [
    used("y = @", ".xs", Kind::Take),
    used("y = [@]", ".xs", Kind::Take),
    used("return @", ".xs", Kind::Take),
    used("sink.append(@)", ".xs", Kind::Take),
    used("drop(@)", ".xs", Kind::Take),
    used("(y, z) = @", ".ts", Kind::Take),
    used("@()", ".h", Kind::Take),
    used("own(@)", ".xs", Kind::Give),
    used("y = keep(@)", ".xs", Kind::Give),
    used("y = W(@)", ".xs", Kind::Give),
    used("g(@)", ".xs", Kind::Give),
    used("own(move (@))", ".xs", Kind::Moved),
    used("for x in @:\n    y = x", ".xs", Kind::Loop),
    used("y = [x for x in @]", ".xs", Kind::Loop),
    used("see(@)", ".xs", Kind::Read),
    used("print(len(@))", ".xs", Kind::Read),
    used("print($\"{@}\")", ".xs", Kind::Read),
    used("y = (@).copy()", ".xs", Kind::Read),
    used(LOOP_READ, ".xs", Kind::Read),
];

/// A statement that changes what `@` names. `~` stands for the slices in front of the index.
pub struct Change {
    pub lines: &'static str,
    pub end: &'static str,
    /// An assignment, which the syntax refuses for a conditional and for a call.
    pub stores: bool,
    /// Can a view do it? A slice cannot grow, has no `sort` yet and is no list for `bump`.
    pub sliced: bool,
}

const fn change(lines: &'static str, end: &'static str, stores: bool, sliced: bool) -> Change {
    Change {
        lines,
        end,
        stores,
        sliced,
    }
}

pub const CHANGES: [Change; 14] = [
    change("@~[0] = [\"s\"]", ".rows", true, true),
    change("@~[0][0] = \"s\"", ".rows", true, true),
    change("@~[0][0] += \"s\"", ".rows", true, true),
    change("@~[0][0], @~[1][0] = \"s\", \"t\"", ".rows", true, true),
    change("@~[0].n = \"s\"", ".ps", true, true),
    change("@~[0].append(\"s\")", ".rows", false, true),
    change("@~[0].sort()", ".rows", false, true),
    change("bump(@~[0])", ".rows", false, true),
    change("@~[0]()", ".fs", false, true),
    change("for x in @~:\n    x.append(\"s\")", ".rows", false, true),
    change("_ = [x.append(\"s\") for x in @~]", ".rows", false, true),
    change("@.sort()", ".xs", false, false),
    change("@.append([\"s\"])", ".rows", false, false),
    change("bump(@)", ".xs", false, false),
];

pub const SLICES: [&str; 3] = ["", "[0 to 1]", "[0 to 2][0 to 1]"];

/// A way of writing the part `field` of an origin.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Way {
    Plain,
    Paren,
    Twice,
    /// The conditional stands at the record, both arms the same.
    Same,
    /// One arm is a local of the function.
    Local,
    /// One arm is a fresh value.
    Fresh,
    /// The whole value stands behind the condition.
    Whole,
    /// A `match` value, which the syntax allows only behind `=` and `return`.
    Match,
    MatchLocal,
}

pub const WAYS: [Way; 9] = [
    Way::Plain,
    Way::Paren,
    Way::Twice,
    Way::Same,
    Way::Local,
    Way::Fresh,
    Way::Whole,
    Way::Match,
    Way::MatchLocal,
];

impl Way {
    /// The text of the value, where `end` is what follows the record, as `.xs`.
    pub fn write(self, e: &str, end: &str) -> String {
        match self {
            Way::Plain => format!("{e}{end}"),
            Way::Paren => format!("({e}){end}"),
            Way::Twice => format!("(({e}){end})"),
            Way::Same => format!("({e} if c else {e}){end}"),
            Way::Local => format!("({e} if c else other){end}"),
            Way::Fresh => format!("({e} if c else load()){end}"),
            Way::Whole => format!("({e}{end} if c else {e}{end})"),
            Way::Match => {
                format!("match n:\n    case 1 => {e}{end}\n    case _ => {e}{end}")
            }
            Way::MatchLocal => {
                format!("match n:\n    case 1 => {e}{end}\n    case _ => other{end}")
            }
        }
    }

    pub fn matches(self) -> bool {
        matches!(self, Way::Match | Way::MatchLocal)
    }

    /// The local `other` has to be there.
    pub fn needs_other(self) -> bool {
        matches!(self, Way::Local | Way::MatchLocal)
    }

    /// Who holds each arm that can be chosen.
    pub fn arms(self, held: Held) -> Vec<Held> {
        match self {
            Way::Local | Way::MatchLocal => vec![held, Function],
            Way::Fresh => vec![held, Nobody],
            _ => vec![held],
        }
    }

    /// Is there an arm beside the origin, so that the origin is not used on every path?
    pub fn beside(self) -> bool {
        matches!(self, Way::Local | Way::Fresh | Way::MatchLocal)
    }
}

/// A `f` with these parameters behind the declarations, its lines indented.
pub fn function(params: &str, result: &str, lines: &[String]) -> String {
    behind(DECLARED, ALWAYS, params, result, lines)
}

/// The same behind declarations of its own.
pub fn behind(
    declared: &str,
    always: &str,
    params: &str,
    result: &str,
    lines: &[String],
) -> String {
    let mut all = always.to_owned();
    if !params.is_empty() {
        all.push_str(", ");
        all.push_str(params);
    }
    let mut source = format!("{declared}fn f({all}){result}:\n");
    for line in lines.iter().flat_map(|part| part.lines()) {
        source.push_str(&format!("    {line}\n"));
    }
    source
}

/// The setup, then the loops, then `body` inside them.
pub fn inside(origin: &Origin, way: Way, before: &str, body: &str) -> Vec<String> {
    let mut lines = Vec::new();
    for part in [origin.setup, before] {
        if !part.is_empty() {
            lines.push(part.to_owned());
        }
    }
    let depth = origin.head.lines().count();
    let indent = "    ".repeat(depth);
    if depth > 0 {
        lines.push(origin.head.to_owned());
    }
    // `other` is new in each pass, so that taking it there is no second take.
    let mut inner = String::new();
    if way.needs_other() {
        inner.push_str("other = load()\n");
    }
    inner.push_str(body);
    for line in inner.lines() {
        lines.push(format!("{indent}{line}"));
    }
    lines
}

/// What the whole check says of a program.
pub struct Said {
    /// The code of each message, in the order of the output.
    pub codes: Vec<&'static str>,
    /// The message and the marked text of each.
    pub messages: Vec<(String, String)>,
    /// The module of each function that is left out, and the line of the place.
    pub left: Vec<(&'static str, usize)>,
    /// The places that each exit of `f` lists, with their states, in source order.
    pub exits: Vec<Vec<(String, &'static str)>>,
    /// The access of each parameter of `f`, by name.
    pub access: Vec<(String, Option<&'static str>)>,
}

impl Said {
    pub fn code_set(&self) -> BTreeSet<&'static str> {
        self.codes.iter().copied().collect()
    }

    /// The names of the variables that some exit lists, whole or by a part.
    pub fn listed(&self) -> BTreeSet<String> {
        self.exits
            .iter()
            .flatten()
            .map(|(place, _)| root(place).to_owned())
            .collect()
    }
}

/// The variable of a place such as `b.xs` or `l[_]`.
pub fn root(place: &str) -> &str {
    place.split(['.', '[']).next().unwrap_or(place)
}

/// The syntax refusals of a program, by code.
pub fn syntax(source: &str) -> Vec<&'static str> {
    let file = Source::new("main.dusa", source);
    let parsed = syntax::parse(&file);
    parsed.diagnostics.iter().map(|d| d.code).collect()
}

pub fn said(source: &str) -> Said {
    let file = Source::new("main.dusa", source);
    let parsed = syntax::parse(&file);
    assert!(
        parsed.diagnostics.is_empty(),
        "invalid fixture: {source}\n{:?}",
        parsed.diagnostics.first().map(|d| (d.code, &d.message))
    );
    let checked = check::check(&file, &parsed);
    let line = |offset: u32| source[..offset as usize].matches('\n').count() + 1;
    let codes = checked.diagnostics.iter().map(|d| d.code).collect();
    let messages = checked
        .diagnostics
        .iter()
        .map(|d| {
            let words = d
                .span
                .as_ref()
                .map(|s| source[s.start as usize..s.end as usize].to_owned())
                .unwrap_or_default();
            (d.message.clone(), words)
        })
        .collect();
    let left = checked
        .left_out()
        .iter()
        .map(|place| (place.module, line(place.range.start)))
        .collect();
    // The last function of the program is `f`.
    let header = source.rfind("fn f(").unwrap_or(0);
    let from = source[..header].rfind('\n').map_or(0, |at| at + 1);
    let mut exits: Vec<_> = checked
        .exits()
        .into_iter()
        .filter(|exit| exit.range.start as usize >= from)
        .collect();
    exits.sort_by_key(|exit| (exit.range.start, exit.range.end));
    let exits = exits
        .into_iter()
        .map(|exit| {
            exit.owners
                .into_iter()
                .map(|(_, place, state)| (place.to_string(), state))
                .collect()
        })
        .collect();
    let mut access = Vec::new();
    if let Some(head) = source[from..].lines().next() {
        let mut depth = 0;
        let mut start = head.find('(').map_or(head.len(), |at| at + 1);
        for (at, character) in head.char_indices().skip(start) {
            let ends = depth == 0 && (character == ',' || character == ')');
            match character {
                '(' | '[' => depth += 1,
                ')' | ']' => depth -= 1,
                _ => {}
            }
            if ends {
                let part = &head[start..at];
                if let Some((before, _)) = part.split_once(':') {
                    let name = before
                        .rsplit([' ', '*'])
                        .next()
                        .expect("a parameter's name");
                    let offset = from + start + before.len() - name.len();
                    access.push((name.to_owned(), checked.parameter_access(offset as u32)));
                }
                start = at + 1;
                if character == ')' {
                    break;
                }
            }
        }
    }
    Said {
        codes,
        messages,
        left,
        exits,
        access,
    }
}

/// The wrong answers of a made set, all counted and the first ones shown.
#[derive(Default)]
pub struct Wrong {
    pub tried: usize,
    found: Vec<(String, String)>,
}

impl Wrong {
    pub fn add(&mut self, what: String, source: &str) {
        self.found.push((what, source.to_owned()));
    }

    pub fn finish(self, at_least: usize) {
        assert!(
            self.tried >= at_least,
            "only {} programs were made",
            self.tried
        );
        if self.found.is_empty() {
            return;
        }
        let lines: Vec<_> = self
            .found
            .iter()
            .take(60)
            .map(|(what, _)| what.as_str())
            .collect();
        let shown: Vec<_> = self
            .found
            .iter()
            .step_by((self.found.len() / 3).max(1))
            .take(3)
            .map(|(what, source)| {
                let program = source.strip_prefix(DECLARED).unwrap_or(source);
                format!("{what}\n{program}")
            })
            .collect();
        panic!(
            "{} of {} programs answer wrongly:\n{}\n\nfor example:\n{}",
            self.found.len(),
            self.tried,
            lines.join("\n"),
            shown.join("\n")
        );
    }
}
