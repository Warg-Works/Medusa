//! M4.5.2: the checker agrees with a model that walks every path.
//!
//! The model makes programs of a few statements, walks each path with up to three passes of
//! each loop and keeps for each place whether it has a value. Every condition counts as open.
//! @spec FR-11, FR-12
use report::Source;
use std::collections::{BTreeMap, BTreeSet};
use std::time::{Duration, Instant};

/// The smallest parts that hold a value, numbered: a variable, or a part of one that holds no
/// other. `o.two` holds the two leaves `o.two.a` and `o.two.b`.
const ELEMENT: usize = 9;
const READ_PARAMETER: usize = 10;

/// A value that holds others, which can be taken as a whole.
#[derive(Clone, Copy, PartialEq)]
enum Whole {
    Tuple = 1,
    Record = 2,
    Outer = 4,
    Two = 8,
}

struct Place {
    text: &'static str,
    /// The variable.
    root: &'static str,
    leaves: &'static [usize],
    whole: Option<Whole>,
    /// The values that this place is a part of.
    within: &'static [Whole],
    /// The functions that only read, take over and change a value of this type.
    see: &'static str,
    take: &'static str,
    bump: &'static str,
    fresh: &'static str,
}

macro_rules! list {
    ($text:expr, $root:expr, $leaf:expr, $within:expr) => {
        Place {
            text: $text,
            root: $root,
            leaves: &[$leaf],
            whole: None,
            within: $within,
            see: "see",
            take: "take",
            bump: "",
            fresh: "[1]",
        }
    };
}

const PLACES: [Place; 16] = [
    list!("v0", "v0", 0, &[]),
    list!("v1", "v1", 1, &[]),
    Place {
        text: "t",
        root: "t",
        leaves: &[2, 3],
        whole: Some(Whole::Tuple),
        within: &[],
        see: "see_t",
        take: "take_t",
        bump: "bump_t",
        fresh: "([1], [2])",
    },
    list!("t[0]", "t", 2, &[Whole::Tuple]),
    list!("t[1]", "t", 3, &[Whole::Tuple]),
    Place {
        text: "r",
        root: "r",
        leaves: &[4, 5],
        whole: Some(Whole::Record),
        within: &[],
        see: "see_two",
        take: "take_two",
        bump: "bump_two",
        fresh: "Two([1], [2])",
    },
    list!("r.a", "r", 4, &[Whole::Record]),
    list!("r.b", "r", 5, &[Whole::Record]),
    Place {
        text: "o",
        root: "o",
        leaves: &[6, 7, 8],
        whole: Some(Whole::Outer),
        within: &[],
        see: "see_o",
        take: "take_o",
        bump: "bump_o",
        fresh: "Outer(Two([1], [2]), [3])",
    },
    Place {
        text: "o.two",
        root: "o",
        leaves: &[6, 7],
        whole: Some(Whole::Two),
        within: &[Whole::Outer],
        see: "see_two",
        take: "take_two",
        bump: "bump_two",
        fresh: "Two([1], [2])",
    },
    list!("o.two.a", "o", 6, &[Whole::Two, Whole::Outer]),
    list!("o.two.b", "o", 7, &[Whole::Two, Whole::Outer]),
    list!("o.c", "o", 8, &[Whole::Outer]),
    Place {
        text: "g",
        root: "g",
        leaves: &[ELEMENT],
        whole: None,
        within: &[],
        see: "see_g",
        take: "take_g",
        bump: "",
        fresh: "[[1]]",
    },
    list!("g[0]", "g", ELEMENT, &[]),
    list!("d", "d", READ_PARAMETER, &[]),
];

fn leaves_of(whole: Whole) -> &'static [usize] {
    PLACES
        .iter()
        .find(|place| place.whole == Some(whole))
        .unwrap()
        .leaves
}

#[derive(Clone, Copy, PartialEq)]
enum Use {
    Read,
    Take,
    Change,
    Assign,
}

const USES: [Use; 4] = [Use::Read, Use::Take, Use::Change, Use::Assign];

/// One statement that uses a place, with where the place stands in its line.
struct Touch {
    place: usize,
    how: Use,
    line: String,
    column: usize,
}

enum Statement {
    Touch(Touch),
    If(Vec<Statement>, Vec<Statement>),
    While(Vec<Statement>),
    For(Vec<Statement>),
    Break,
    Continue,
    Return,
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

struct Maker {
    random: Random,
    names: usize,
    /// Most statements of a program use parts of one or two variables, so that they meet.
    roots: [&'static str; 2],
}

impl Maker {
    fn touch(&mut self) -> Statement {
        let place = loop {
            let place = self.random.below(PLACES.len());
            if self.random.below(10) == 0 || self.roots.contains(&PLACES[place].root) {
                break place;
            }
        };
        let how = USES[self.random.below(USES.len())];
        self.names += 1;
        let p = &PLACES[place];
        let (before, after) = match how {
            Use::Read if p.see == "see" || p.see == "see_g" => ("_ = len(".to_owned(), ")".into()),
            Use::Read => (format!("{}(", p.see), ")".to_owned()),
            Use::Take if self.random.below(2) == 0 => {
                (format!("x{} = ", self.names), String::new())
            }
            Use::Take => (format!("{}(move ", p.take), ")".to_owned()),
            Use::Change if p.text == "g" => (String::new(), ".append([1])".to_owned()),
            Use::Change if p.bump.is_empty() => (String::new(), ".append(1)".to_owned()),
            Use::Change => (format!("{}(", p.bump), ")".to_owned()),
            Use::Assign => (String::new(), format!(" = {}", p.fresh)),
        };
        Statement::Touch(Touch {
            place,
            how,
            column: before.len(),
            line: format!("{before}{}{after}", p.text),
        })
    }

    fn block(&mut self, depth: usize, in_loop: bool, most: usize) -> Vec<Statement> {
        let count = 1 + self.random.below(most);
        let mut block = Vec::new();
        for _ in 0..count {
            let statement = match self.random.below(16) {
                0 | 1 if depth < 2 => {
                    let then = self.block(depth + 1, in_loop, 3);
                    let other = match self.random.below(2) {
                        0 => self.block(depth + 1, in_loop, 2),
                        _ => Vec::new(),
                    };
                    Statement::If(then, other)
                }
                2 if depth < 2 => Statement::While(self.block(depth + 1, true, 3)),
                3 if depth < 2 => Statement::For(self.block(depth + 1, true, 3)),
                4 if in_loop => Statement::Break,
                5 if in_loop => Statement::Continue,
                6 => Statement::Return,
                _ => self.touch(),
            };
            let ends = matches!(
                statement,
                Statement::Break | Statement::Continue | Statement::Return
            );
            block.push(statement);
            // What stands behind a jump is reached by no path. Keep a little of it.
            if ends && self.random.below(4) != 0 {
                break;
            }
        }
        block
    }
}

/// What a path knows: the leaves that were moved or never given, and the whole values that
/// were taken.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct State {
    moved: u16,
    never: u16,
    gone: u8,
}

type States = BTreeSet<State>;

/// Why a use at an offset is wrong.
#[derive(Default, Clone, Copy)]
struct Wrong {
    moved: bool,
    never: bool,
    lent: bool,
    parameter: bool,
}

#[derive(Default)]
struct Walk {
    wrong: BTreeMap<usize, Wrong>,
    /// A case of which the rules do not say which message it gets, or whether any.
    open: bool,
    loops: usize,
}

#[derive(Default)]
struct Ends {
    on: States,
    breaks: States,
    continues: States,
}

impl Walk {
    fn touch(&mut self, touch: &Touch, offset: usize, states: States) -> States {
        let place = &PLACES[touch.place];
        let mask = place
            .leaves
            .iter()
            .fold(0u16, |mask, leaf| mask | 1 << leaf);
        let element = place.text == "g[0]";
        states
            .into_iter()
            .map(|mut state| {
                let missing = (state.moved | state.never) & mask != 0;
                if place.leaves == [READ_PARAMETER] {
                    match touch.how {
                        Use::Read => {}
                        Use::Take => self.wrong.entry(offset).or_default().lent = true,
                        _ => self.wrong.entry(offset).or_default().parameter = true,
                    }
                    return state;
                }
                if element && touch.how == Use::Take {
                    self.open |= missing;
                    self.wrong.entry(offset).or_default().lent = true;
                    return state;
                }
                // An element is changed through its collection, which needs a value.
                let needs = touch.how != Use::Assign || element;
                if needs && missing {
                    let wrong = self.wrong.entry(offset).or_default();
                    wrong.moved |= state.moved & mask != 0;
                    wrong.never |= state.never & mask != 0;
                }
                // A take that is refused takes nothing: the parts that are left stay usable (3.6).
                if touch.how == Use::Take && state.moved & mask == 0 {
                    // Whether a take of a value that never was makes it a moved one is open,
                    // and a loop would show the difference.
                    self.open |= self.loops > 0 && state.never & mask != 0;
                    state.moved |= mask;
                    state.never &= !mask;
                    if let Some(whole) = place.whole {
                        state.gone |= whole as u8;
                        if whole == Whole::Outer {
                            state.gone |= Whole::Two as u8;
                        }
                    }
                }
                if touch.how == Use::Assign && !element {
                    for whole in place.within {
                        let all = leaves_of(*whole)
                            .iter()
                            .all(|leaf| (state.moved | state.never) & 1 << leaf != 0);
                        // A part of a value that was taken as a whole, or whose every part
                        // is gone.
                        self.open |= state.gone & *whole as u8 != 0 || all;
                    }
                    state.moved &= !mask;
                    state.never &= !mask;
                    if let Some(whole) = place.whole {
                        state.gone &= !(whole as u8);
                        if whole == Whole::Outer {
                            state.gone &= !(Whole::Two as u8);
                        }
                    }
                }
                state
            })
            .collect()
    }

    /// Walk a block from these states. `offsets` are those of its touches, in source order.
    fn block(
        &mut self,
        block: &[Statement],
        offsets: &BTreeMap<*const Touch, usize>,
        mut states: States,
    ) -> Ends {
        let mut ends = Ends::default();
        for statement in block {
            if states.is_empty() {
                break;
            }
            match statement {
                Statement::Touch(touch) => {
                    let offset = offsets[&(touch as *const Touch)];
                    states = self.touch(touch, offset, states);
                }
                Statement::If(then, other) => {
                    let first = self.block(then, offsets, states.clone());
                    let second = self.block(other, offsets, states);
                    states = first.on.union(&second.on).copied().collect();
                    ends.breaks
                        .extend(first.breaks.into_iter().chain(second.breaks));
                    ends.continues
                        .extend(first.continues.into_iter().chain(second.continues));
                }
                Statement::While(body) | Statement::For(body) => {
                    let mut left = states.clone();
                    let mut pass = states;
                    self.loops += 1;
                    for _ in 0..3 {
                        let inner = self.block(body, offsets, pass);
                        pass = inner.on.union(&inner.continues).copied().collect();
                        left.extend(inner.breaks);
                        left.extend(pass.iter().copied());
                    }
                    self.loops -= 1;
                    states = left;
                }
                Statement::Break => ends.breaks.append(&mut states),
                Statement::Continue => ends.continues.append(&mut states),
                Statement::Return => states.clear(),
            }
        }
        ends.on = states;
        ends
    }
}

const HEADER: &str = "record Two:
    a: list[int]
    b: list[int]
record Outer:
    two: Two
    c: list[int]
fn see(x: list[int]):
    pass
fn see_t(x: tuple[list[int], list[int]]):
    pass
fn see_two(x: Two):
    pass
fn see_o(x: Outer):
    pass
fn take(owned x: list[int]):
    pass
fn take_t(owned x: tuple[list[int], list[int]]):
    pass
fn take_two(owned x: Two):
    pass
fn take_o(owned x: Outer):
    pass
fn take_g(owned x: list[list[int]]):
    pass
fn bump_t(write x: tuple[list[int], list[int]]):
    pass
fn bump_two(write x: Two):
    pass
fn bump_o(write x: Outer):
    pass
fn f(c: bool, n: int, read d: list[int]):
    v0 = [1]
";

const SETUP: &str = "    t = ([1], [2])
    r = Two([1], [2])
    o = Outer(Two([1], [2]), [3])
    g = [[1]]
";

fn write(
    block: &[Statement],
    depth: usize,
    source: &mut String,
    offsets: &mut BTreeMap<*const Touch, usize>,
) {
    let indent = "    ".repeat(depth);
    for statement in block {
        match statement {
            Statement::Touch(touch) => {
                offsets.insert(touch, source.len() + indent.len() + touch.column);
                source.push_str(&format!("{indent}{}\n", touch.line));
            }
            Statement::If(then, other) => {
                source.push_str(&format!("{indent}if c:\n"));
                write(then, depth + 1, source, offsets);
                if !other.is_empty() {
                    source.push_str(&format!("{indent}else:\n"));
                    write(other, depth + 1, source, offsets);
                }
            }
            Statement::While(body) => {
                source.push_str(&format!("{indent}while c:\n"));
                write(body, depth + 1, source, offsets);
            }
            Statement::For(body) => {
                source.push_str(&format!("{indent}for i in 0 to n:\n"));
                write(body, depth + 1, source, offsets);
            }
            Statement::Break => source.push_str(&format!("{indent}break\n")),
            Statement::Continue => source.push_str(&format!("{indent}continue\n")),
            Statement::Return => source.push_str(&format!("{indent}return\n")),
        }
    }
}

fn touched(block: &[Statement], found: &mut BTreeSet<(usize, usize)>) {
    for statement in block {
        match statement {
            Statement::Touch(touch) => {
                found.insert((touch.place, touch.how as usize));
            }
            Statement::If(then, other) => {
                touched(then, found);
                touched(other, found);
            }
            Statement::While(body) | Statement::For(body) => touched(body, found),
            _ => {}
        }
    }
}

#[test]
fn the_checker_gives_the_answer_of_every_path() {
    let started = Instant::now();
    let mut maker = Maker {
        random: Random(0x4d34_2e35_2e32),
        names: 0,
        roots: ["v0", "v0"],
    };
    const ROOTS: [&str; 7] = ["v0", "v1", "t", "r", "o", "g", "d"];
    let (mut compared, mut refused, mut made) = (0, 0, 0);
    let mut crossed = BTreeSet::new();
    while compared < 3_000 {
        made += 1;
        assert!(made < 100_000, "too many open cases");
        maker.roots = [
            ROOTS[maker.random.below(ROOTS.len())],
            ROOTS[maker.random.below(ROOTS.len())],
        ];
        // `v1` may be declared without a value.
        let given = maker.random.below(2) == 0;
        let body = maker.block(0, false, 5);

        let mut source = HEADER.to_owned();
        source.push_str(if given {
            "    v1 = [2]\n"
        } else {
            "    v1: list[int]\n"
        });
        source.push_str(SETUP);
        let mut offsets = BTreeMap::new();
        write(&body, 1, &mut source, &mut offsets);

        let mut walk = Walk::default();
        let start = State {
            moved: 0,
            never: if given { 0 } else { 1 << 1 },
            gone: 0,
        };
        walk.block(&body, &offsets, States::from([start]));
        if walk.open {
            continue;
        }
        compared += 1;
        touched(&body, &mut crossed);

        let expected = walk.wrong.iter().next().map(|(offset, wrong)| {
            let code = if wrong.parameter {
                "M3106"
            } else if wrong.lent {
                "M3107"
            } else if wrong.moved {
                "M3101"
            } else {
                assert!(wrong.never);
                "M3105"
            };
            (code, *offset)
        });
        refused += usize::from(expected.is_some());

        let file = Source::new("main.dusa", source.as_str());
        let parsed = syntax::parse(&file);
        assert!(parsed.diagnostics.is_empty(), "invalid program:\n{source}");
        let checked = check::check(&file, &parsed);
        assert!(checked.left_out().is_empty(), "left out:\n{source}");
        let found = checked
            .diagnostics
            .iter()
            .map(|d| (d.code, d.span.as_ref().unwrap().start as usize))
            .min_by_key(|(_, offset)| *offset);
        let shown = |answer: Option<(&str, usize)>| match answer {
            Some((code, offset)) => format!(
                "{code} in line {}",
                source[..offset].matches('\n').count() + 1
            ),
            None => "no message".to_owned(),
        };
        assert!(
            found == expected,
            "program {compared}: the paths give {}, the checker {}:\n{source}",
            shown(expected),
            shown(found)
        );
    }
    // Both answers are common, and each form of place was crossed with each form of use.
    assert!(
        (750..=2_250).contains(&refused),
        "{refused} of {compared} programs are wrong"
    );
    assert_eq!(crossed.len(), PLACES.len() * USES.len());
    assert!(
        started.elapsed() < Duration::from_secs(60),
        "{:?}",
        started.elapsed()
    );
}
