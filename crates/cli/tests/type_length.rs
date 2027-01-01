//! M26.11.1: every use of a type reads its parts, whatever the length of its spelling.
//! @spec FR-3, NFR-2
mod every;
mod semantics;
mod support;
use every::{Cases, answer, at_line, function, left_to, within};
use semantics::accepts;
use std::panic::{AssertUnwindSafe, catch_unwind};

/// The types that `{P}` stands for in a shape.
const SHAPES: [&str; 21] = [
    "A",
    "list[A]",
    "set[A]",
    "dict[A, int]",
    "dict[int, A]",
    "tuple[A, A]",
    "tuple[A, int]",
    "array[A, 2]",
    "slice[A]",
    "buffer[A]",
    "A?",
    "result[A, str]",
    "result[int, A]",
    "A | str",
    "fn(A) -> int",
    "fn(int) -> A",
    "ptr[A]",
    "shared[A]",
    "weak[A]",
    "cell[A]",
    "G[A]",
];

/// The result type of the function, and the lines of its body.
const USES: &[(&str, &str)] = &[
    // The functions of the prelude that take a collection, and those that take any value.
    ("", "_ = len(x)"),
    ("", "_ = sum(x)"),
    ("", "_ = min(x)"),
    ("", "_ = max(x)"),
    ("", "_ = mean(x)"),
    ("", "_ = median(x)"),
    ("", "_ = variance(x)"),
    ("", "_ = std(x)"),
    ("", "_ = try_sum(x)"),
    ("", "_ = min(x, y)"),
    ("", "_ = byte_len(x)"),
    ("", "_ = numel(x)"),
    ("", "_ = chars(x)"),
    ("", "_ = bytes_of(x)"),
    ("", "_ = graphemes(x)"),
    ("", "print(x)"),
    ("", "drop(x)"),
    ("", "_ = box(x)"),
    ("", "_ = pin(x)"),
    ("", "_ = typeof(x)"),
    ("", "_ = eq_elements(x, y)"),
    ("", "_ = get(x, 0)"),
    ("", "_ = map(x, q => q)"),
    ("", "_ = split_at_mut(x, 1)"),
    // Index, slice and loop.
    ("", "_ = x[0]"),
    ("", "_ = x[1]"),
    ("", "_ = x[999]"),
    ("", "_ = x[\"a\"]"),
    ("", "_ = x[p]"),
    ("", "_ = x[n]"),
    ("", "_ = x[0][0]"),
    ("", "_ = x[0].nope"),
    ("", "k: int = x[0]"),
    ("", "k: A = x[0]"),
    ("", "_ = x[0 to 1]"),
    ("", "_ = x[0 to 1][0]"),
    ("", "for q in x:\n    _ = q"),
    ("", "for q in x:\n    k: int = q"),
    ("", "_ = [q for q in x]"),
    // Members and methods.
    ("", "_ = x.nope"),
    ("", "_ = x.n"),
    ("", "k: int = x.n"),
    ("", "x.n = p"),
    ("", "x.n = 1"),
    ("", "_ = x.copy()"),
    ("", "_ = x.copy().nope"),
    ("", "_ = x.is_empty()"),
    ("", "_ = x.len()"),
    ("", "_ = x.pop()"),
    ("", "x.clear()"),
    ("", "x.nope()"),
    // Writes and appends.
    ("", "x[0] = p"),
    ("", "x[0] = 1"),
    ("", "x[p] = p"),
    ("", "x[p] = 1"),
    ("", "x[0] += 1"),
    ("", "x = y"),
    ("", "x.append(p)"),
    ("", "x.append(1)"),
    ("", "x.extend(y)"),
    ("", "x.insert(0, p)"),
    // Unpacking and calls.
    ("", "(a, b) = x"),
    ("", "a, b = x"),
    ("", "_ = x(p)"),
    ("", "_ = x()"),
    ("", "_ = x(1)"),
    ("", "k: int = x(p)"),
    // Comparisons, membership and options.
    ("", "_ = x == y"),
    ("", "_ = x != y"),
    ("", "_ = x < y"),
    ("", "_ = x == 1"),
    ("", "_ = x == p"),
    ("", "_ = p in x"),
    ("", "_ = 1 in x"),
    ("", "_ = x in [y]"),
    ("", "_ = x is None"),
    ("", "_ = x is not None"),
    ("", "_ = x ?? p"),
    ("", "_ = x ?? y"),
    ("", "_ = x ?? 1"),
    // Conditions and conditional expressions.
    ("", "if x:\n    pass"),
    ("", "while x:\n    pass"),
    ("", "_ = not x"),
    ("", "_ = x and True"),
    ("", "assert(x)"),
    ("", "_ = x if c else y"),
    ("", "_ = p if c else x"),
    ("", "_ = 1 if c else x"),
    // Literals and operators.
    ("", "_ = [x, y]"),
    ("", "_ = [x, 1]"),
    ("", "_ = {x: 1}"),
    ("", "_ = {x}"),
    ("", "_ = (x, 1)"),
    ("", "_ = x + y"),
    ("", "_ = -x"),
    ("", "_ = x * 2"),
    // Arguments, results and bindings.
    ("", "sink(x)"),
    ("", "take(x)"),
    ("", "z: str = x"),
    ("", "z: int = x"),
    ("", "z = x\nk: int = z"),
    (" -> int", "return x"),
    (" -> A", "return x"),
    // An open list that gets the type as its evidence.
    ("", "xs = []\nxs.append(x)\ns: str = xs[0]"),
    ("", "xs = []\nk = xs[0] == x\nxs.append(x)"),
    ("", "xs = []\n_ = len(xs)\nxs.append(x)"),
    ("", "xs = []\nxs = [x]\ns: str = xs[0]"),
    ("", "xs = []\n_ = [xs, [x]]\nk: int = xs[0]"),
    ("", "xs = []\nxs.append(x)\nfor q in xs[0]:\n    _ = q"),
];

/// The elements of a tuple: `ints` of type `int` and then `bools` of type `bool`.
fn tuple(ints: usize, bools: usize) -> String {
    let mut parts = vec!["int"; ints];
    parts.extend(vec!["bool"; bools]);
    format!("tuple[{}]", parts.join(", "))
}

/// A program with `A` as this type, and one function with the shape and this body.
fn program(a: &str, shape: &str, result: &str, lines: &str) -> String {
    format!(
        "alias A = {a}\nrecord G[T]:\n    n: T\nfn sink(a: int):\n    pass\nfn take(a: {shape}):\n    pass\nfn f(write x: {shape}, y: {shape}, p: A, c: bool, n: int){result}:\n{}",
        function("", lines).split_once('\n').unwrap().1,
    )
}

/// Code, line and column of each message, and each listed place. The line of `A` differs
/// between the sizes and is left out.
type Placed = (
    Vec<(&'static str, (usize, usize))>,
    Vec<((usize, usize), usize, &'static str)>,
);

/// The answers of a program, or none where `check` stopped. Which calls and accesses have an
/// answer at all is M26.12.2: here only the two sizes have to agree.
fn placed(source: &str) -> Option<Placed> {
    catch_unwind(AssertUnwindSafe(|| {
        let found = answer(source);
        let messages = found
            .messages
            .iter()
            .map(|(code, range, _)| (*code, at_line(source, range.start)))
            .filter(|(_, (line, _))| *line != 1)
            .collect();
        let undecided = found
            .undecided
            .iter()
            .map(|(range, module)| (at_line(source, range.start), range.len(), *module))
            .filter(|((line, _), ..)| *line != 1)
            .collect();
        (messages, undecided)
    }))
    .ok()
}

/// Each shape against each use, for a part under the limit and for one above it. The short
/// form has the same elements but for their number.
fn hold(shapes: &[String], large: (usize, usize)) {
    let small = tuple(3, 1);
    let large = tuple(large.0, large.1);
    let mut failed = Vec::new();
    for shape in shapes {
        for (result, lines) in USES {
            let short = program(&small, shape, result, lines);
            let long = program(&large, shape, result, lines);
            let expected = placed(&short);
            let found = placed(&long);
            if expected != found {
                failed.push(format!(
                    "{shape} :: {lines:?}{result}\n    short: {}\n    long:  {}",
                    short_of(&expected),
                    short_of(&found)
                ));
            }
        }
    }
    assert!(
        failed.is_empty(),
        "{} of {} cells differ:\n{}",
        failed.len(),
        shapes.len() * USES.len(),
        failed
            .iter()
            .take(60)
            .map(String::as_str)
            .collect::<Vec<_>>()
            .join("\n")
    );
}

fn short_of(answer: &Option<Placed>) -> String {
    format!("{answer:?}").chars().take(200).collect()
}

fn bare() -> Vec<String> {
    SHAPES.iter().map(|shape| shape.to_string()).collect()
}

/// Each shape inside an option.
fn optional() -> Vec<String> {
    SHAPES
        .iter()
        .map(|shape| {
            if shape.contains('|') || shape.starts_with("fn(") {
                format!("({shape})?")
            } else {
                format!("{shape}?")
            }
        })
        .collect()
}

/// `A` is a tuple of exactly 1,024 bytes, so that each shape around it is longer.
const BELOW: (usize, usize) = (199, 4);
/// `A` is itself longer than 1,024 bytes.
const ABOVE: (usize, usize) = (215, 4);

#[test]
fn the_sizes_of_the_parts_stand_on_both_sides_of_the_limit() {
    assert_eq!(tuple(BELOW.0, BELOW.1).len(), 1024);
    assert!(tuple(ABOVE.0, ABOVE.1).len() > 1024);
}

#[test]
fn a_type_over_the_limit_with_parts_below_it_answers_like_a_short_one() {
    hold(&bare(), BELOW);
}

#[test]
fn a_type_over_the_limit_with_parts_above_it_answers_like_a_short_one() {
    hold(&bare(), ABOVE);
}

#[test]
fn the_same_inside_an_option_with_parts_below_the_limit() {
    hold(&optional(), BELOW);
}

#[test]
fn the_same_inside_an_option_with_parts_above_the_limit() {
    hold(&optional(), ABOVE);
}

/// `A0 = int`, and `A1` to `A6` each a pair of the one before. `A6` has under 1,024 bytes.
fn doubled() -> String {
    let mut header = String::from("alias A0 = int\n");
    for level in 1..=6 {
        let below = level - 1;
        header.push_str(&format!("alias A{level} = tuple[A{below}, A{below}]\n"));
    }
    header
}

#[test]
fn len_takes_a_long_tuple_and_a_long_dictionary() {
    let mut cases = Cases::default();
    for ty in ["tuple[A6, A6]", "dict[A6, A6]"] {
        let source = format!("{}fn f(x: {ty}) -> int = len(x)\n", doubled());
        cases.case(ty, || {
            let found = answer(&source);
            assert!(found.messages.is_empty(), "{:?}", found.messages);
            accepts(&source);
        });
    }
    cases.finish();
}

/// `A` is a tuple of 195 `int`, about 1,000 bytes, and `x` has two of them in this shape.
fn pairs(shape: &str, lines: &str) -> String {
    format!(
        "alias A = {}\n{}",
        tuple(195, 0),
        function(&format!("x: {shape}"), lines)
    )
}

#[test]
fn a_long_tuple_has_the_members_of_a_tuple() {
    let mut cases = Cases::default();
    for line in ["_ = x.copy()", "_ = x.is_empty()"] {
        let source = pairs("tuple[A, A]", line);
        cases.case(line, || {
            let found = answer(&source);
            assert!(found.messages.is_empty(), "{:?}", found.messages);
            assert!(!found.modules().contains("none"), "{:?}", found.undecided);
        });
    }
    for marked in ["_ = x.«nope»", "x.«append»(1)"] {
        let source = pairs("tuple[A, A]", marked);
        cases.case(marked, || {
            within(&source, &["M2009"]);
        });
    }
    cases.finish();
}

#[test]
fn a_long_result_has_no_index_slice_or_loop() {
    let mut cases = Cases::default();
    for marked in ["_ = «x[0]»", "_ = «x[0 to 1]»", "for q in «x»:\n    pass"] {
        let source = pairs("result[A, A]", marked);
        cases.case(marked, || {
            within(&source, &["M2018"]);
        });
    }
    let source = pairs("result[A, A]", "_ = x.«nope»");
    cases.case("x.nope", || {
        within(&source, &["M2009"]);
    });
    cases.finish();
}

#[test]
fn a_long_optional_tuple_is_left_to_matching() {
    let mut cases = Cases::default();
    for line in ["_ = len(x)", "_ = x.copy()"] {
        let source = pairs("tuple[A, A]?", line);
        cases.case(line, || left_to(&source, "M6"));
    }
    cases.finish();
}
