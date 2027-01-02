//! M4.12.1: a new value after a move ends first (3.12, D-54). An assignment that ends an old
//! value keeps its place, and one to a variable that had nothing left initializes it. The made
//! programs are held against a model that walks every path.
//! @spec FR-11
mod every;
mod semantics;
mod support;

use every::Cases;
use report::Source;
use std::collections::{BTreeMap, BTreeSet};

/// Each exit in source order, as the text where it stands and its owners in clean-up order,
/// with `?` behind an owner that is there only on some paths.
fn exits(source: &str) -> Vec<(usize, Vec<String>)> {
    let file = Source::new("main.dusa", source);
    let parsed = syntax::parse(&file);
    assert!(parsed.diagnostics.is_empty(), "invalid fixture: {source}");
    let checked = check::check(&file, &parsed);
    let codes: Vec<_> = checked
        .diagnostics
        .iter()
        .map(|d| (d.code, d.message.clone()))
        .collect();
    assert!(codes.is_empty(), "{codes:?} in\n{source}");
    assert!(checked.left_out().is_empty(), "left out in\n{source}");
    let mut found: Vec<_> = checked
        .exits()
        .into_iter()
        .map(|exit| {
            let owners = exit
                .owners
                .into_iter()
                .map(|(_, place, state)| {
                    let mark = if state == "maybe" { "?" } else { "" };
                    format!("{place}{mark}")
                })
                .collect();
            (exit.range.start as usize, owners)
        })
        .collect();
    found.sort_by_key(|exit| exit.0);
    found
}

/// The owners at the `return` that ends the program.
fn at_return(source: &str) -> Vec<String> {
    let at = source.rfind("return").expect("a return");
    exits(source)
        .into_iter()
        .find(|exit| exit.0 == at)
        .unwrap_or_else(|| panic!("no exit at the last return of\n{source}"))
        .1
}

const DECLARED: &str = "fn same(owned x: str) -> str:
    return x
";

fn program(params: &str, lines: &str) -> String {
    let mut source = format!("{DECLARED}fn f({params}):\n");
    for line in lines.lines() {
        source.push_str(&format!("    {line}\n"));
    }
    source.push_str("    return\n");
    source
}

#[test]
fn a_value_that_was_made_last_ends_first() {
    let mut cases = Cases::default();
    const TUPLE: &str = "t = (\"a\", \"b\")\nu = \"u\"\n";
    let two = "a = \"a\"\nb = \"b\"\n";
    for (name, params, lines, expected) in [
        (
            "a new value after a move",
            "",
            "a = \"a\"\nb = a\na = \"c\"".to_owned(),
            vec!["a", "b"],
        ),
        (
            "a value that the call gives back",
            "",
            format!("{two}a = same(move a)"),
            vec!["a", "b"],
        ),
        (
            "owned parameters",
            "owned a: str, owned b: str",
            "c = a\na = \"c\"".to_owned(),
            vec!["a", "c", "b"],
        ),
        (
            "the loop may not run, so the paths disagree",
            "",
            format!("{two}for i in 0 to 2:\n    x = a\n    a = \"n\""),
            vec!["b", "a"],
        ),
        (
            "every owning part of a tuple was taken",
            "",
            format!("{TUPLE}x = t[0]\ny = t[1]\nt = (\"c\", \"d\")"),
            vec!["t", "y", "x", "u"],
        ),
        (
            "a live value is replaced",
            "",
            format!("{two}a = \"c\""),
            vec!["b", "a"],
        ),
        (
            "a part of a tuple is left",
            "",
            format!("{TUPLE}x = t[0]\nt = (\"c\", \"d\")"),
            vec!["x", "u", "t"],
        ),
        (
            "the parts come back one by one",
            "",
            format!("{TUPLE}x = t[0]\ny = t[1]\nt[0] = \"c\"\nt[1] = \"d\""),
            vec!["y", "x", "u", "t"],
        ),
        (
            "moved on one path",
            "c: bool",
            format!("{two}if c:\n    x = a\na = \"n\""),
            vec!["b", "a"],
        ),
        (
            "moved and filled on one path",
            "c: bool",
            format!("{two}if c:\n    x = a\n    a = \"n\""),
            vec!["b", "a"],
        ),
        (
            "moved and filled on both paths",
            "c: bool",
            format!("{two}if c:\n    x = a\n    a = \"n\"\nelse:\n    y = a\n    a = \"m\""),
            vec!["a", "b"],
        ),
    ] {
        cases.case(name, || {
            let source = program(params, &lines);
            assert_eq!(at_return(&source), expected, "{source}");
        });
    }
    cases.case("in a loop body, in each pass anew", || {
        let source = program(
            "",
            "for i in 0 to 2:\n    a = \"a\"\n    b = a\n    a = \"c\"\n    print(b)",
        );
        let found = exits(&source);
        assert!(
            found.iter().any(|exit| exit.1 == ["a", "b"]),
            "{found:?} in\n{source}"
        );
        assert!(at_return(&source).is_empty(), "{found:?}");
    });
    cases.finish();
}

/// The variables of a made program.
const VARIABLES: u8 = 4;

enum Statement {
    Assign(u8),
    /// The second variable gives its value to the first.
    Move(u8, u8),
    /// `v = same(move v)`.
    Back(u8),
    Take(u8),
    If(u8, Vec<Statement>, Vec<Statement>),
    Loop(Vec<Statement>),
    Return(usize),
    Break,
    Continue,
}

struct Random(u64);

impl Random {
    fn next(&mut self, below: u64) -> u64 {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        (self.0 >> 33) % below
    }

    fn variable(&mut self) -> u8 {
        self.next(u64::from(VARIABLES)) as u8
    }
}

fn block(random: &mut Random, depth: u32, looped: bool, returns: &mut usize) -> Vec<Statement> {
    let mut statements = Vec::new();
    for _ in 0..1 + random.next(if depth == 0 { 7 } else { 3 }) {
        match random.next(16) {
            0..=2 => statements.push(Statement::Assign(random.variable())),
            3..=6 => {
                let to = random.variable();
                let from = (to + 1 + random.next(u64::from(VARIABLES) - 1) as u8) % VARIABLES;
                statements.push(Statement::Move(to, from));
            }
            7 => statements.push(Statement::Back(random.variable())),
            8 => statements.push(Statement::Take(random.variable())),
            9..=11 if depth < 2 => {
                let condition = random.next(3) as u8;
                let yes = block(random, depth + 1, looped, returns);
                let no = if random.next(2) == 0 {
                    Vec::new()
                } else {
                    block(random, depth + 1, looped, returns)
                };
                statements.push(Statement::If(condition, yes, no));
            }
            12 if depth < 2 => {
                statements.push(Statement::Loop(block(random, depth + 1, true, returns)));
            }
            13 if depth > 0 => {
                *returns += 1;
                statements.push(Statement::Return(*returns));
                break;
            }
            14 if looped => {
                statements.push(Statement::Break);
                break;
            }
            15 if looped => {
                statements.push(Statement::Continue);
                break;
            }
            _ => statements.push(Statement::Assign(random.variable())),
        }
    }
    statements
}

/// The initializations of one path: the variables that have a value, the oldest first.
type Path = Vec<u8>;
type Paths = BTreeSet<Path>;

#[derive(Default)]
struct Model {
    /// What reaches each `return`.
    exits: BTreeMap<usize, Paths>,
    /// A path reads a variable that has nothing.
    refused: bool,
}

#[derive(Default)]
struct Flow {
    on: Paths,
    breaks: Paths,
    continues: Paths,
}

impl Model {
    /// Gives `to` a value, and takes that of `from` first.
    fn step(&mut self, paths: &Paths, from: Option<u8>, to: Option<u8>) -> Paths {
        paths
            .iter()
            .map(|path| {
                let mut path = path.clone();
                if let Some(from) = from {
                    self.refused |= !path.contains(&from);
                    path.retain(|&variable| variable != from);
                }
                if let Some(to) = to
                    && !path.contains(&to)
                {
                    path.push(to);
                }
                path
            })
            .collect()
    }

    fn walk(&mut self, statements: &[Statement], start: Paths) -> Flow {
        let mut flow = Flow {
            on: start,
            ..Flow::default()
        };
        for statement in statements {
            if flow.on.is_empty() {
                break;
            }
            match statement {
                Statement::Assign(to) => flow.on = self.step(&flow.on, None, Some(*to)),
                Statement::Move(to, from) => {
                    flow.on = self.step(&flow.on, Some(*from), Some(*to));
                }
                Statement::Back(variable) => {
                    flow.on = self.step(&flow.on, Some(*variable), Some(*variable));
                }
                Statement::Take(from) => flow.on = self.step(&flow.on, Some(*from), None),
                Statement::If(_, yes, no) => {
                    let yes = self.walk(yes, flow.on.clone());
                    let no = self.walk(no, flow.on);
                    flow.on = yes.on.union(&no.on).cloned().collect();
                    flow.breaks.extend(yes.breaks.into_iter().chain(no.breaks));
                    flow.continues
                        .extend(yes.continues.into_iter().chain(no.continues));
                }
                Statement::Loop(body) => {
                    // The loop may run any number of times, also not at all.
                    let mut start = flow.on.clone();
                    let mut left = Paths::new();
                    loop {
                        let inner = self.walk(body, start.clone());
                        let before = start.len();
                        start.extend(inner.on);
                        start.extend(inner.continues);
                        left.extend(inner.breaks);
                        if start.len() == before {
                            break;
                        }
                    }
                    flow.on = start.union(&left).cloned().collect();
                }
                Statement::Return(exit) => {
                    self.exits
                        .entry(*exit)
                        .or_default()
                        .extend(std::mem::take(&mut flow.on));
                }
                Statement::Break => flow.breaks.extend(std::mem::take(&mut flow.on)),
                Statement::Continue => flow.continues.extend(std::mem::take(&mut flow.on)),
            }
        }
        flow
    }
}

fn write(statements: &[Statement], depth: usize, text: &mut String, returns: &mut Vec<usize>) {
    let indent = "    ".repeat(depth);
    for statement in statements {
        match statement {
            Statement::Assign(to) => text.push_str(&format!("{indent}v{to} = \"s\"\n")),
            Statement::Move(to, from) => text.push_str(&format!("{indent}v{to} = v{from}\n")),
            Statement::Back(v) => text.push_str(&format!("{indent}v{v} = same(move v{v})\n")),
            Statement::Take(v) => text.push_str(&format!("{indent}_ = v{v}\n")),
            Statement::If(condition, yes, no) => {
                text.push_str(&format!("{indent}if c{condition}:\n"));
                write(yes, depth + 1, text, returns);
                if !no.is_empty() {
                    text.push_str(&format!("{indent}else:\n"));
                    write(no, depth + 1, text, returns);
                }
            }
            Statement::Loop(body) => {
                text.push_str(&format!("{indent}for i{depth} in 0 to 2:\n"));
                write(body, depth + 1, text, returns);
            }
            Statement::Return(exit) => {
                debug_assert_eq!(returns.len() + 1, *exit);
                returns.push(text.len() + indent.len());
                text.push_str(&format!("{indent}return\n"));
            }
            Statement::Break => text.push_str(&format!("{indent}break\n")),
            Statement::Continue => text.push_str(&format!("{indent}continue\n")),
        }
    }
}

/// The order of the first assignments in the source, as the rank of each variable.
fn first_assignments(source: &str) -> BTreeMap<u8, usize> {
    (0..VARIABLES)
        .filter_map(|v| {
            let at = source.find(&format!("v{v} = "))?;
            Some((v, at))
        })
        .collect()
}

/// The orders that D-54 allows at an exit, each as the order of initialization.
fn allowed(paths: &Paths, first: &BTreeMap<u8, usize>) -> Vec<Path> {
    // Every path agrees: there is one answer.
    if paths.len() == 1 {
        return paths.iter().cloned().collect();
    }
    let mut listed: Path = paths.iter().flatten().copied().collect();
    listed.sort_unstable();
    listed.dedup();
    // Where the paths disagree, the first assignments decide, for the whole list. A reading
    // that decides each pair for itself is as good, when it gives an order at all.
    let mut whole = listed.clone();
    whole.sort_by_key(|v| first[v]);
    let before = |x: u8, y: u8| {
        let seen = |x: u8, y: u8| {
            paths.iter().any(|path| {
                let at = |v| path.iter().position(|&found| found == v);
                matches!((at(x), at(y)), (Some(x), Some(y)) if x < y)
            })
        };
        match (seen(x, y), seen(y, x)) {
            (true, false) => true,
            (false, true) => false,
            _ => first[&x] < first[&y],
        }
    };
    let mut pairs = listed.clone();
    pairs.sort_by_key(|&x| listed.iter().filter(|&&y| y != x && before(y, x)).count());
    let orders = (0..pairs.len()).all(|i| (i + 1..pairs.len()).all(|j| before(pairs[i], pairs[j])));
    if orders && pairs != whole {
        vec![whole, pairs]
    } else {
        vec![whole]
    }
}

#[test]
fn made_programs_end_their_values_as_the_model_does() {
    let mut random = Random(20_270_102);
    let (mut made, mut agreed, mut anew) = (0, 0, 0);
    let mut wrong = Vec::new();
    while made < 1_500 {
        // A different order of the first assignments for each program.
        let mut order: Vec<u8> = (0..VARIABLES).collect();
        for i in 0..order.len() {
            let j = i + random.next((order.len() - i) as u64) as usize;
            order.swap(i, j);
        }
        let given = 2 + random.next(3) as usize;
        let mut count = 0;
        let mut body = block(&mut random, 0, false, &mut count);
        count += 1;
        body.push(Statement::Return(count));
        let mut model = Model::default();
        let start: Paths = [order[..given].to_vec()].into_iter().collect();
        model.walk(&body, start);
        if model.refused {
            continue;
        }

        let mut source = String::from(
            "fn same(owned x: str) -> str:\n    return x\nfn f(c0: bool, c1: bool, c2: bool):\n",
        );
        for v in &order[given..] {
            source.push_str(&format!("    v{v}: str\n"));
        }
        for v in &order[..given] {
            source.push_str(&format!("    v{v} = \"s\"\n"));
        }
        let mut returns = Vec::new();
        write(&body, 1, &mut source, &mut returns);
        made += 1;

        let first = first_assignments(&source);
        let found = exits(&source);
        for (exit, paths) in &model.exits {
            let at = returns[exit - 1];
            let owners = &found
                .iter()
                .find(|found| found.0 == at)
                .unwrap_or_else(|| panic!("no exit at byte {at} of\n{source}"))
                .1;
            // The value that was initialized last ends first.
            let expected: Vec<Vec<String>> = allowed(paths, &first)
                .into_iter()
                .map(|order| {
                    order
                        .iter()
                        .rev()
                        .map(|v| {
                            let always = paths.iter().all(|path| path.contains(v));
                            format!("v{v}{}", if always { "" } else { "?" })
                        })
                        .collect()
                })
                .collect();
            if paths.len() == 1 {
                agreed += 1;
                let mut kept: Vec<_> = paths.iter().next().unwrap().clone();
                kept.sort_by_key(|v| first[v]);
                if &kept != paths.iter().next().unwrap() {
                    anew += 1;
                }
            }
            if !expected.contains(owners) {
                wrong.push((
                    format!("byte {at}: {owners:?}, not {expected:?}"),
                    source.clone(),
                ));
            }
        }
    }
    // The set is no use unless many exits have one right order, and not that of the source.
    assert!(
        agreed >= 1_000 && anew >= 250,
        "{agreed} agreed, {anew} anew"
    );
    assert!(
        wrong.is_empty(),
        "{} exits are wrong, for example:\n{}\n{}",
        wrong.len(),
        wrong[0].0,
        wrong[0].1
    );
}
