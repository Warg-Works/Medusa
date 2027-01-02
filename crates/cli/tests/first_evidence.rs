//! M27.5.3: a message names the first use of its own list (D-45, D-47).
//! @spec FR-3, NFR-2
mod every;
mod findings;
mod nested;
mod semantics;
mod support;
mod written;
use every::Cases;
use findings::{related, report};
use nested::{Shape, shapes};
use written::{codes, function, said, same};

/// `x = …` is the first line of a body and the first use the second. The head of a
/// program has three lines.
const DECLARED: u64 = 4;
const FIRST_USE: u64 = 5;

/// The one message of the program relates one place, on this line.
fn relates(source: &str, line: u64) {
    let found = report(source, 1).pop().unwrap();
    let places = found.value["related"].as_array().unwrap();
    assert_eq!(places.len(), 1, "{}\n{source}", found.value);
    assert_eq!(
        places[0]["span"]["start"]["line"].as_u64(),
        Some(line),
        "the related place is {:?}\n{source}",
        found.related
    );
}

/// The second use is refused as with the written type, and names the first use. With a
/// written type it names the declaration, if `declared` says that `x` itself is used.
fn names_the_first(cases: &mut Cases, shape: &Shape, second: &str, declared: bool) {
    let first = format!("x{}.append(1)", shape.path());
    let body = format!("x = {}\n{first}\n{second}", shape.literal());
    cases.case(body.replace('\n', "; "), || {
        let typed = format!("x: {} = ", shape.ty("int"));
        let full = function(&body.replacen("x = ", &typed, 1));
        assert_eq!(codes(&said(&full)).len(), 1, "the written form:\n{full}");
        if declared {
            relates(&full, DECLARED);
        }
        let open = function(&body);
        same(&open, &full);
        relates(&open, FIRST_USE);
    });
}

const WRONG: &str = "\"a\"";

/// An item that is added, and one that is written at an index.
fn writes(list: &str) -> [String; 2] {
    [
        format!("{list}.append({WRONG})"),
        format!("{list}[0] = {WRONG}"),
    ]
}

#[test]
fn an_added_and_a_written_item_name_the_first_use() {
    let mut cases = Cases::default();
    for shape in shapes() {
        for second in writes(&format!("x{}", shape.path())) {
            names_the_first(&mut cases, &shape, &second, true);
        }
    }
    cases.finish();
}

#[test]
fn an_item_behind_a_copy_names_the_first_use() {
    let mut cases = Cases::default();
    for shape in shapes().into_iter().filter(Shape::list_like) {
        for second in writes(&format!("y{}", shape.path())) {
            let second = format!("y = x.copy()\n{second}");
            names_the_first(&mut cases, &shape, &second, false);
        }
    }
    cases.finish();
}

#[test]
fn an_item_behind_a_loop_variable_names_the_first_use() {
    let mut cases = Cases::default();
    for shape in shapes().into_iter().filter(Shape::list_like) {
        let Some(inner) = shape.inner() else { continue };
        for second in writes(&format!("a{}", inner.path())) {
            let second = format!("for a in x:\n    {second}");
            names_the_first(&mut cases, &shape, &second, false);
        }
    }
    cases.finish();
}

#[test]
fn an_assigned_literal_names_the_first_use() {
    let mut cases = Cases::default();
    for shape in shapes() {
        let second = format!("x = {}", shape.filled(WRONG));
        names_the_first(&mut cases, &shape, &second, true);
        if let Some(inner) = shape.inner()
            && shape.writable()
        {
            let second = format!("x{} = {}", shape.step(), inner.filled(WRONG));
            names_the_first(&mut cases, &shape, &second, true);
        }
    }
    cases.finish();
}

#[test]
fn the_first_item_is_named_and_not_the_value_around_its_list() {
    for (made, list) in [("[[]]", "x[0]"), ("([], 1)", "x[0]"), ("{1: []}", "x[1]")] {
        related(
            &function(&format!(
                "x = {made}\n{list}.append(‹1›)\n{list}.append(«\"s\"»)"
            )),
            "M2008",
        );
    }
}

#[test]
fn two_lists_in_one_value_keep_their_own_places() {
    related(
        &function("x = ([], [])\nx[0].append(1)\nx[1].append(‹\"b\"›)\nx[1].append(«2»)"),
        "M2008",
    );
    related(
        &function("x = ([], [])\nx[0].append(‹1›)\nx[1].append(\"b\")\nx[0].append(«\"c\"»)"),
        "M2008",
    );
}
