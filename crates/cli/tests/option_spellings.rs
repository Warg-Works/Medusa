//! M26.11.4: `int?` and `option[int]` are one type at every depth, and each stays printed as
//! its author wrote it.
//! @spec FR-3, NFR-2
mod every;
mod semantics;
mod support;
use every::{Cases, answer, within, words};
use report::Source;
use semantics::{FILE, accepts};

/// Two spellings of one type.
const PAIRS: [(&str, &str); 3] = [
    ("int?", "option[int]"),
    ("option[option[int]]", "int??"),
    ("option[int?]", "int??"),
];

/// A type around the optional one, written `{}`.
const AROUND: [&str; 13] = [
    "{}",
    "list[{}]",
    "dict[str, {}]",
    "set[{}]",
    "tuple[int, {}]",
    "array[{}, 2]",
    "fn({}) -> int",
    "fn(int) -> {}",
    "shared[{}]",
    "ptr[{}]",
    "list[{}] | str",
    "list[list[{}]]",
    "tuple[int, list[{}]]",
];

/// Each place where two types meet, with `x` of the type `{Y}` and the other side `{X}`.
const PLACES: [&str; 7] = [
    // A local.
    "fn f(x: {Y}):\n    z: {X} = x\n",
    // An argument.
    "fn take(a: {X}):\n    pass\nfn f(x: {Y}):\n    take(x)\n",
    // A result.
    "fn f(x: {Y}) -> {X} = x\n",
    // An item beside an item.
    "fn f(x: {Y}, y: {X}):\n    _ = [y, x]\n",
    // An arm of a conditional expression and of a match.
    "fn f(x: {Y}, y: {X}, c: bool):\n    z: {X} = y if c else x\n",
    "fn f(x: {Y}, y: {X}, n: int):\n    z: {X} = match n:\n        case 0 => y\n        case _ => x\n",
    // Evidence for an open list.
    "fn f(x: {Y}, y: {X}):\n    xs = []\n    xs.append(y)\n    xs.append(x)\n    z: list[{X}] = xs\n",
];

/// The listed places of a program without a message, by text and module.
fn left(source: &str) -> Vec<(String, &'static str)> {
    let found = answer(source);
    assert!(
        found.messages.is_empty(),
        "{:?} in\n{source}",
        found.messages
    );
    found
        .undecided
        .iter()
        .map(|(range, module)| (source[range.clone()].to_owned(), *module))
        .collect()
}

#[test]
fn the_two_spellings_meet_at_every_depth() {
    let mut cases = Cases::default();
    for (one, other) in PAIRS {
        for around in AROUND {
            let (first, second) = (around.replace("{}", one), around.replace("{}", other));
            for place in PLACES {
                let program = |x: &str, y: &str| place.replace("{X}", x).replace("{Y}", y);
                for (x, y) in [(&first, &second), (&second, &first)] {
                    let mixed = program(x, y);
                    cases.case(format!("{x} from {y}: {place:?}"), || {
                        assert_eq!(left(&mixed), left(&program(x, x)), "{mixed}");
                    });
                }
            }
        }
    }
    cases.finish();
}

#[test]
fn an_alias_of_one_spelling_meets_the_other() {
    let mut cases = Cases::default();
    for source in [
        "alias O = option[int]\nfn f(x: list[O]):\n    z: list[int?] = x\n",
        "alias O = int?\nfn f(x: list[option[int]]):\n    z: list[O] = x\n",
        "alias O = list[option[int]]\nfn f(x: O):\n    z: list[int?] = x\n",
        "alias O = list[int?]\nfn f(x: O) -> list[option[int]] = x\n",
    ] {
        cases.case(source, || accepts(source));
    }
    cases.finish();
}

#[test]
fn two_different_types_inside_stay_refused() {
    let mut cases = Cases::default();
    for around in ["{}", "list[{}]", "dict[str, {}]", "tuple[int, {}]"] {
        for (wanted, found) in [("str?", "int?"), ("str?", "option[int]")] {
            let (wanted, found) = (around.replace("{}", wanted), around.replace("{}", found));
            let source = format!("fn f(x: {found}):\n    «z: {wanted} = x»\n");
            cases.case(&source, || {
                within(&source, &["M2030"]);
            });
        }
    }
    cases.finish();
}

#[test]
fn messages_and_type_at_print_the_spelling_of_the_author() {
    let mut cases = Cases::default();
    // Both spellings stand in one program, so that neither takes the place of the other.
    let source = "fn f(x: list[option[int]], y: list[int?]):\n    a: str = x\n    b: str = y\n";
    cases.case("messages", || {
        let found = answer(source);
        assert_eq!(found.codes(), ["M2030", "M2030"]);
        let (first, second) = (&found.messages[0].2, &found.messages[1].2);
        assert!(first.contains("list[option[i64]]"), "{first}");
        assert!(second.contains("list[i64?]"), "{second}");
    });
    let program = "fn f(x: list[option[int]], y: list[int?]):\n    _ = x\n    _ = y\n";
    cases.case("type_at", || {
        let parsed = Source::new(FILE, program);
        let checked = check::check(&parsed, &syntax::parse(&parsed));
        for (needle, ty) in [("_ = x", "list[option[i64]]"), ("_ = y", "list[i64?]")] {
            let at = program.find(needle).unwrap() + 4;
            assert_eq!(checked.type_at(at as u32), Some(ty), "{needle}");
        }
    });
    let refused = "fn f(x: option[int]):\n    «k: str = x»\n";
    cases.case("the words", || {
        let said = words(&within(refused, &["M2030"]));
        assert!(said.contains("option[i64]"), "{said}");
    });
    cases.finish();
}
