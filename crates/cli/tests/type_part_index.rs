//! M26.9.1: indexing an alias over 1,024 bytes gives the part, like indexing a shorter one.
//! @spec FR-3, NFR-2
mod every;
mod semantics;
mod support;
use every::{Cases, answer, function, within, words};
use semantics::accepts;

/// `A0 = int`, and `A1` to `A7` each a pair of the one before.
fn doubled() -> String {
    let mut header = String::from("alias A0 = int\n");
    for level in 1..=7 {
        let below = level - 1;
        header.push_str(&format!("alias A{level} = tuple[A{below}, A{below}]\n"));
    }
    header
}

/// Accepted without a message, and nothing is left to a later module.
fn clean(source: &str) {
    let found = answer(source);
    assert!(
        found.messages.is_empty() && found.undecided.is_empty(),
        "{:?} {:?}",
        found.messages,
        found.undecided
    );
    accepts(source);
}

#[test]
fn an_index_of_a_large_alias_gives_that_part() {
    let header = doubled();
    let mut cases = Cases::default();
    // Written out, A6 has under 1,024 bytes and A7 has more. A6 is the control.
    for (whole, part) in [("A6", "A5"), ("A7", "A6")] {
        for index in [0, 1] {
            let source = format!("{header}fn first(x: {whole}) -> {part} = x[{index}]\n");
            cases.case(format!("x[{index}] of {whole} is {part}"), || {
                clean(&source)
            });
        }
        let read = |params: &str, line: &str| format!("{header}{}", function(params, line));
        // The message names the part as it does for an element of that type.
        cases.case(format!("x[0] of {whole} is no int"), || {
            let found = within(
                &read(&format!("x: {whole}"), "«wrong: int = x[0]»"),
                &["M2030"],
            );
            let written = within(
                &read(&format!("x: list[{part}]"), "«wrong: int = x[0]»"),
                &["M2030"],
            );
            assert_eq!(words(&found), words(&written));
        });
        cases.case(format!("{whole} has no third part"), || {
            within(&read(&format!("x: {whole}"), "_ = x[«2»]"), &["M2018"]);
        });
    }
    cases.finish();
}

#[test]
fn an_index_of_a_large_tuple_takes_the_part_at_its_position() {
    let header = format!("{}alias M = tuple[A6, A6, str]\n", doubled());
    let mut cases = Cases::default();
    for (part, index) in [("A6", 0), ("A6", 1), ("str", 2), ("str", -1)] {
        let source = format!("{header}fn at(x: M) -> {part} = x[{index}]\n");
        cases.case(format!("x[{index}] is {part}"), || clean(&source));
    }
    cases.case("there is no fourth part", || {
        within(
            &format!("{header}{}", function("x: M", "_ = x[«3»]")),
            &["M2018"],
        );
    });
    cases.finish();
}
