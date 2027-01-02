//! M4.3.3: a part of a record or a tuple can be taken and given back.
//! @spec FR-11, NFR-2
mod ownership;
mod semantics;
mod support;

use ownership::{messages, passes, rejects};

const TYPES: &str =
    "record N:\n    first: str\n    last: str\nrecord P:\n    name: N\n    tag: str\n    n: int\n";

fn function(lines: &str) -> String {
    let mut source = format!("{TYPES}fn f(c: bool):\n");
    for line in lines.lines() {
        source.push_str(&format!("    {line}\n"));
    }
    source
}

const P: &str = "p = P(N(\"a\", \"b\"), \"t\", 1)";

#[test]
fn the_other_parts_stay_usable() {
    for take in [
        "w = move p.tag",
        "w = p.tag",
        "w = move p.name.first",
        "w = p.name.first",
        "w = move p.name",
    ] {
        passes(&function(&format!("{P}\n{take}\nprint(p.n)\nprint(w)")));
    }
    passes(&function(&format!(
        "{P}\nw = p.name.first\nprint(p.name.last)\nprint(p.tag)"
    )));
    passes(&function(
        "t = (\"a\", \"b\")\nw = t[0]\nprint(t[1])\nprint(w)",
    ));
    // A copyable part is copied and nothing is missing.
    passes(&function(&format!("{P}\nm = p.n\nq = p\nprint(m)")));
}

#[test]
fn the_whole_is_not_usable_until_the_part_is_back() {
    for using in [
        "q = «p»",
        "q = (1, «p»)",
        "eat(move «p»)",
        "look(«p»)",
        "drop(«p»)",
    ] {
        let value = rejects(
            &format!(
                "fn eat(owned p: P):\n    pass\nfn look(p: P):\n    pass\n{}",
                function(&format!("{P}\nw = ‹moved|p.tag›\n{using}"))
            ),
            "M3101",
            &["moved"],
        );
        assert_eq!(value["message"], "Cannot use p after p.tag was moved");
        assert_eq!(value["cause"], "Using p requires all its fields.");
    }
    passes(&function(&format!(
        "{P}\nw = p.tag\np.tag = \"new\"\nq = p"
    )));
}

#[test]
fn the_missing_part_itself_is_moved() {
    let value = rejects(
        &function(&format!("{P}\nw = ‹moved|p.tag›\nprint(«p.tag»)")),
        "M3101",
        &["moved"],
    );
    assert_eq!(value["message"], "Cannot use p.tag after it was moved");
}

#[test]
fn parts_at_two_levels_are_followed() {
    let value = rejects(
        &function(&format!("{P}\nw = ‹moved|p.name.first›\nq = «p»")),
        "M3101",
        &["moved"],
    );
    assert_eq!(
        value["message"],
        "Cannot use p after p.name.first was moved"
    );
    let value = rejects(
        &function(&format!("{P}\nw = ‹moved|p.name.first›\nq = «p.name»")),
        "M3101",
        &["moved"],
    );
    assert_eq!(
        value["message"],
        "Cannot use p.name after p.name.first was moved"
    );
    passes(&function(&format!(
        "{P}\nw = p.name.first\np.name.first = \"c\"\nq = p"
    )));
    // A new value for the whole part gives everything below it back.
    passes(&function(&format!(
        "{P}\nw = p.name.first\np.name = N(\"c\", \"d\")\nq = p"
    )));
    passes(&function(&format!(
        "{P}\nw = p.name.first\np = P(N(\"c\", \"d\"), \"u\", 2)\nq = p"
    )));
}

#[test]
fn an_element_of_a_tuple_is_a_part() {
    let value = rejects(
        &function("t = (\"a\", \"b\")\nw = ‹moved|t[0]›\nu = «t»"),
        "M3101",
        &["moved"],
    );
    assert_eq!(value["message"], "Cannot use t after t[0] was moved");
    let value = rejects(
        &function("t = ((\"a\", \"b\"), 1)\nw = ‹moved|t[0][1]›\nu = «t[0]»"),
        "M3101",
        &["moved"],
    );
    assert_eq!(value["message"], "Cannot use t[0] after t[0][1] was moved");
    passes(&function(
        "t = (\"a\", \"b\")\nw = t[0]\nt[0] = \"c\"\nu = t",
    ));
}

#[test]
fn unpacking_takes_all_parts() {
    messages(
        &function("t = (\"a\", \"b\")\n(x, y) = t\nprint(t[0])"),
        &[("M3101", 11, "t[0]")],
    );
    messages(
        &function("t = (\"a\", \"b\")\nx, y = t\nprint(t[1])"),
        &[("M3101", 11, "t[1]")],
    );
    passes(&function(
        "t = (\"a\", \"b\")\nx, y = t\nprint(x)\nprint(y)",
    ));
    passes(&function("t = (1, 2)\nx, y = t\nprint(t[0] + x + y)"));
}

#[test]
fn paths_that_took_different_parts_both_count() {
    let value = rejects(
        &function(&format!(
            "{P}\nif ‹when true|c›:\n    w = ‹moved|p.tag›\nelse:\n    pass\nq = «p»"
        )),
        "M3101",
        &["moved", "when true"],
    );
    assert!(
        value["message"].as_str().unwrap().contains("p.tag"),
        "{value}"
    );
    // Each path misses its own part: the message names one that is missing on that path,
    // and the other is quiet.
    let (_, values) = ownership::report(
        &function(&format!(
            "{P}\nif c:\n    w = p.tag\nelse:\n    v = p.name\nq = p"
        )),
        1,
    );
    let said = ownership::words(&values[0]);
    assert!(said.contains("p.tag") || said.contains("p.name"), "{said}");
    passes(&function(&format!(
        "{P}\nif c:\n    w = p.tag\n    p.tag = \"a\"\nelse:\n    v = p.name\n    p.name = N(\"a\", \"b\")\nq = p"
    )));
}

#[test]
fn a_component_with_a_destructor_stays_whole() {
    let value = rejects(
        "component C:\n    name: str = \"a\"\n    ‹destructor|fn drop›():\n        pass\nfn f():\n    item = C()\n    w = «item.name»\n",
        "M3107",
        &["destructor"],
    );
    assert_eq!(value["message"], "Cannot move item.name out of item");
    assert_eq!(value["cause"], "The destructor needs the whole value.");
}
