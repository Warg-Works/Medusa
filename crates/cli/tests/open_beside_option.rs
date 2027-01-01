//! M26.3.2: an open list beside an option or a union is no clash.
//! @spec FR-3, NFR-2
mod every;
mod semantics;
mod support;
use every::{Cases, answer, function, left_to, within};
use semantics::accepts;

const HEAD: &str = "fn h(a: list[int]?):\n    pass\n";
const PARAMS: &str = "o: list[int]?, u: list[int] | str";

fn program(lines: &str) -> String {
    format!("{HEAD}{}", function(PARAMS, lines))
}

#[test]
fn every_place_leaves_it_to_aggregates() {
    let mut cases = Cases::default();
    for lines in [
        "_ = [x, o]",
        "_ = [o, x]",
        "_ = [x, u]",
        "_ = [u, x]",
        "x = o",
        "y: list[int]? = x",
        "y: list[int] | str = x",
        "h(x)",
        "x.append([])\nx.append(o)",
    ] {
        let source = program(&format!("x = []\n{lines}\nx.append(1)"));
        // The outer list holds lists here, so its evidence is a list.
        let source = if lines.starts_with("x.append") {
            program(&format!("x = []\n{lines}"))
        } else {
            source
        };
        cases.case(lines, || left_to(&source, "M6"));
    }
    cases.finish();
}

#[test]
fn a_narrowed_option_passes_too() {
    let source = program("x = []\nif o is not None:\n    _ = [x, o]\nx.append(1)");
    let found = answer(&source);
    assert_eq!(found.codes(), [""; 0], "{:?}", found.messages);
}

#[test]
fn a_list_of_options_keeps_its_declared_type() {
    accepts(&program(
        "k = []\nz: list[list[int]?] = [k, o]\nk.append(1)",
    ));
}

#[test]
fn without_a_list_to_hold_the_clash_is_reported() {
    let mut cases = Cases::default();
    for ty in ["int?", "int | str"] {
        for (items, at) in [("x, o", "«o»"), ("o, x", "«x»")] {
            let lines = format!("x = []\n_ = [{items}]\nx.append(1)");
            let marked = lines.replacen(
                &format!("_ = [{items}]"),
                &format!("_ = [{}]", items.replace(&at.replace(['«', '»'], ""), at)),
                1,
            );
            let source = function(&format!("o: {ty}"), &marked);
            cases.case(format!("{ty}: [{items}]"), || {
                within(&source, &["M2008"]);
            });
        }
    }
    cases.finish();
}
