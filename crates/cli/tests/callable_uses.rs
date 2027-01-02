//! M4.9.3: a call uses the callable as its type says. OWN11.
//! @spec FR-11, FR-12, NFR-2
mod every;
mod ownership;
mod semantics;
mod support;

use every::Cases;
use ownership::{answer, help, passes, rejects, report, says, span};
use report::Source;

const DECLARED: &str = "record P:
    h: owned fn() -> int
    n: int
fn once(owned h: owned fn() -> int):
    print(h())
";

fn program(params: &str, lines: &str) -> String {
    let mut source = format!("{DECLARED}fn f({params}):\n");
    for line in lines.lines() {
        source.push_str(&format!("    {line}\n"));
    }
    source
}

/// Two callables of the type that allows one call. No closure can be given to that type yet.
const TWO: &str = "c: bool, g: owned fn() -> int, h: owned fn() -> int";

#[test]
fn a_second_call_is_the_planned_message() {
    let value = rejects(
        "fn f(h: owned fn() -> int):\n    print(‹moved|h›())\n    print(«h»())\n",
        "M3101",
        &["moved"],
    );
    says(
        &value,
        "Cannot use h after it was moved",
        "The type owned fn() -> int allows one call, and that call uses h up.",
        &["Use the result of the first call again, or give h a new value."],
    );
    let value = rejects(
        "fn f(h: owned fn() -> int):\n    for i in 0 to 2:\n        print(«‹moved|h›»())\n",
        "M3101",
        &["moved"],
    );
    says(
        &value,
        "Cannot use h after it was moved",
        "An earlier pass through the loop called h, and its type allows one call.",
        &["Use the result of the first call again, or give h a new value."],
    );
}

/// One M3101 at the «second» use.
fn gone(input: &str) {
    let program = ownership::marked(input);
    let (plain, values) = report(&program.source, 1);
    assert_eq!(
        values[0]["code"], "M3101",
        "{plain}\nin\n{}",
        program.source
    );
    assert_eq!(
        span(&values[0]["span"]),
        program.primary[0],
        "{plain}\nin\n{}",
        program.source
    );
}

#[test]
fn an_owned_callable_is_used_up_by_its_first_call() {
    let mut cases = Cases::default();
    for (params, lines) in [
        ("h: owned fn() -> int", "_ = h()\n_ = «h»()"),
        ("owned h: owned fn() -> int", "_ = h()\n_ = «h»()"),
        ("h: owned fn() -> int", "_ = h()\ng = «h»"),
        ("h: owned fn() -> int", "_ = h()\nonce(move «h»)"),
        ("h: owned fn() -> int", "once(move h)\n_ = «h»()"),
        ("h: owned fn() -> int", "g = h\n_ = «h»()"),
        (
            "h: owned fn() -> int, c: bool",
            "if c:\n    _ = h()\n_ = «h»()",
        ),
        ("h: owned fn() -> int, c: bool", "while c:\n    _ = «h»()"),
        ("h: owned fn(int) -> int", "_ = «h»(h(1))"),
        ("owned p: P", "_ = p.h()\n_ = «p.h»()"),
        ("owned p: P, c: bool", "if c:\n    _ = p.h()\n_ = «p.h»()"),
        (
            "h: owned fn() -> int",
            "t = (move h, 1)\n_ = t[0]()\n_ = «t[0]»()",
        ),
        ("h: owned fn() -> int", "g = h\n_ = g()\n_ = «g»()"),
        (TWO, "_ = (g if c else h)()\n_ = «g»()"),
        (TWO, "_ = (g if c else h)()\n_ = «h»()"),
        (TWO, "_ = g()\n_ = (h if c else «g»)()"),
    ] {
        cases.case(format!("{params}: {lines}"), || {
            gone(&program(params, lines));
        });
    }
    cases.case(
        "one call is fine, and a new value may be called again",
        || {
            passes(&program("h: owned fn() -> int", "_ = h()"));
            passes(&program("owned h: owned fn() -> int", "_ = h()"));
            passes(&program("owned p: P", "_ = p.h()\nprint(p.n)"));
            passes(&program(
                "h: owned fn() -> int, c: bool",
                "if c:\n    _ = h()\nelse:\n    _ = h()",
            ));
            passes(&program(
                "owned h: owned fn() -> int, k: owned fn() -> int",
                "_ = h()\nh = k\n_ = h()",
            ));
            passes(&program("h: owned fn() -> int", "_ = (move h)()"));
            passes(&program(TWO, "_ = (g if c else h)()"));
        },
    );
    cases.finish();
}

#[test]
fn what_cannot_be_taken_cannot_be_called() {
    let mut cases = Cases::default();
    cases.case("a read parameter", || {
        let source = program("read h: owned fn() -> int", "_ = h()");
        let (plain, values) = report(&source, 1);
        assert_eq!(values[0]["code"], "M3107", "{plain}\nin\n{source}");
    });
    // Taking a part never makes a parameter `owned` (D-49), and the call takes the field.
    cases.case("a field of a parameter without a word", || {
        let value = rejects(
            &format!("{DECLARED}fn f(‹parameter|p›: P):\n    _ = «p.h»()\n"),
            "M3107",
            &["parameter"],
        );
        let helps = help(&value);
        assert!(helps.iter().any(|line| line.contains("owned p")), "{value}");
        assert!(
            helps.iter().all(|line| !line.contains(".copy()")),
            "{value}"
        );
    });
    for body in ["_ = h()", "_ = (h if c else h)()"] {
        cases.case(format!("captured: {body}"), || {
            let source = program(
                "h: owned fn() -> int, c: bool",
                &format!("g = fn () -> unit:\n    {body}\ng()"),
            );
            let (messages, left) = answer(&source);
            assert!(messages.is_empty(), "{messages:?} in\n{source}");
            assert_eq!(left.len(), 1, "{left:?} in\n{source}");
        });
    }
    cases.case("an element of a list", || {
        let value = rejects(
            "fn f(owned ‹collection|hs›: list[owned fn() -> int]):\n    _ = «hs[0]»()\n",
            "M3107",
            &["collection"],
        );
        says(
            &value,
            "Cannot call hs[0] inside hs",
            "The call uses the callable up, and indexing only lends it.",
            &["Use for h in move hs to call each one."],
        );
        let source = "fn f(hs: list[owned fn() -> int]):\n    _ = hs[0]()\n";
        let (plain, values) = report(source, 1);
        assert_eq!(values[0]["code"], "M3107", "{plain}");
        assert!(
            help(&values[0])
                .iter()
                .all(|line| !line.contains("move hs")),
            "{plain}"
        );
        passes(
            "fn f(owned hs: list[owned fn() -> int]):\n    for h in move hs:\n        _ = h()\n",
        );
    });
    cases.finish();
}

#[test]
fn a_call_of_a_writable_callable_changes_it() {
    let mut cases = Cases::default();
    cases.case("a parameter without a word", || {
        let source = program("h: write fn() -> int", "_ = h()");
        let (plain, values) = report(&source, 1);
        assert_eq!(values[0]["code"], "M3106", "{plain}\nin\n{source}");
        assert_eq!(values[0]["message"], "Cannot change parameter h", "{plain}");
    });
    cases.case("a read parameter", || {
        let source = program("read h: write fn() -> int", "_ = h()");
        let (plain, values) = report(&source, 1);
        assert_eq!(values[0]["code"], "M3106", "{plain}\nin\n{source}");
    });
    cases.case("write, owned and a local", || {
        passes(&program("write h: write fn() -> int", "_ = h()\n_ = h()"));
        passes(&program("owned h: write fn() -> int", "_ = h()\n_ = h()"));
        passes(&program(
            "owned h: write fn() -> int",
            "g = h\n_ = g()\n_ = g()",
        ));
    });
    cases.case("through arms", || {
        let source = program(
            "c: bool, g: write fn() -> int, h: write fn() -> int",
            "_ = (g if c else h)()",
        );
        let (plain, values) = report(&source, 2);
        for (value, name) in values.iter().zip(["g", "h"]) {
            assert_eq!(value["code"], "M3106", "{plain}\nin\n{source}");
            assert_eq!(
                value["message"],
                format!("Cannot change parameter {name}"),
                "{plain}"
            );
        }
        passes(&program(
            "c: bool, write g: write fn() -> int, write h: write fn() -> int",
            "_ = (g if c else h)()\n_ = g()\n_ = h()",
        ));
    });
    cases.case("captured", || {
        let source = program(
            "write h: write fn() -> int",
            "g = fn () -> unit:\n    _ = h()\ng()",
        );
        let (messages, left) = answer(&source);
        assert!(messages.is_empty(), "{messages:?} in\n{source}");
        assert_eq!(left.len(), 1, "{left:?} in\n{source}");
    });
    cases.finish();
}

#[test]
fn a_call_of_a_shared_callable_reads_it() {
    let mut cases = Cases::default();
    cases.case("again and again", || {
        passes(&program("h: fn() -> int", "_ = h()\n_ = h()"));
        passes(&program(
            "read h: fn() -> int",
            "for i in 0 to 2:\n    _ = h()",
        ));
        passes(&program(
            "c: bool, g: fn() -> int, h: fn() -> int",
            "_ = (g if c else h)()\n_ = g()\n_ = h()",
        ));
        passes(&program(
            "h: fn() -> int",
            "k = fn () -> int:\n    return h()\n_ = k()\n_ = h()",
        ));
    });
    cases.finish();
}

/// The access of the parameter `h` of `f`, and the kind of each access of it.
fn called_as(source: &str) -> (Option<&'static str>, Vec<&'static str>) {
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
    let head = source.find("fn f(").unwrap() + "fn f(".len();
    let name = head + source[head..].find("h:").unwrap();
    let kinds = checked
        .accesses()
        .into_iter()
        .filter(|a| a.range.start as usize > head && a.place == "h")
        .map(|a| a.kind)
        .collect();
    (checked.parameter_access(name as u32), kinds)
}

#[test]
fn the_access_of_a_call_follows_the_type() {
    let mut cases = Cases::default();
    for (params, access, kind) in [
        ("h: fn() -> int", "read", "read"),
        ("write h: write fn() -> int", "write", "change"),
        ("h: owned fn() -> int", "owned", "move"),
        ("owned h: owned fn() -> int", "owned", "move"),
    ] {
        cases.case(params, || {
            let (found, kinds) = called_as(&program(params, "_ = h()"));
            assert_eq!(found, Some(access));
            assert_eq!(kinds, [kind], "{params}");
        });
    }
    cases.case("the argument comes first", || {
        let source = program("h: owned fn(str) -> int", "a = \"a\"\n_ = h(a)");
        let file = Source::new("main.dusa", source.as_str());
        let parsed = syntax::parse(&file);
        let checked = check::check(&file, &parsed);
        assert!(checked.diagnostics.is_empty(), "{source}");
        let from = source.find("fn f(").unwrap() as u32;
        let order: Vec<_> = checked
            .accesses()
            .into_iter()
            .filter(|a| a.range.start > from)
            .map(|a| a.place.to_string())
            .collect();
        assert_eq!(order, ["a", "a", "h"], "{source}");
    });
    cases.finish();
}

/// The places that the end of `f` lists.
fn left_at_end(source: &str) -> Vec<String> {
    let file = Source::new("main.dusa", source);
    let parsed = syntax::parse(&file);
    assert!(parsed.diagnostics.is_empty(), "invalid fixture: {source}");
    let checked = check::check(&file, &parsed);
    assert!(checked.diagnostics.is_empty(), "messages in\n{source}");
    assert!(checked.left_out().is_empty(), "left out in\n{source}");
    let from = source.find("fn f(").unwrap() as u32;
    let last = checked
        .exits()
        .into_iter()
        .filter(|exit| exit.range.start >= from)
        .max_by_key(|exit| exit.range.start)
        .expect("an exit");
    last.owners
        .into_iter()
        .map(|(_, place, _)| place.to_string())
        .collect()
}

#[test]
fn a_called_callable_is_not_in_the_clean_up() {
    let mut cases = Cases::default();
    cases.case("a local", || {
        let kept = program("h: owned fn() -> int", "g = h\nn = 1\nprint(n)");
        let kept = kept.replace("fn f(h:", "fn f(owned h:");
        assert!(left_at_end(&kept).contains(&"g".to_owned()), "{kept}");
        let called = kept.replace("    n = 1", "    _ = g()\n    n = 1");
        assert!(!left_at_end(&called).contains(&"g".to_owned()), "{called}");
    });
    cases.case("a parameter", || {
        let called = program("owned h: owned fn() -> int", "_ = h()\nn = 1\nprint(n)");
        assert!(!left_at_end(&called).contains(&"h".to_owned()), "{called}");
    });
    cases.case("one of two", || {
        let source = program(
            "c: bool, owned g: owned fn() -> int, owned h: owned fn() -> int",
            "_ = (g if c else h)()\nn = 1\nprint(n)",
        );
        let file = Source::new("main.dusa", source.as_str());
        let parsed = syntax::parse(&file);
        let checked = check::check(&file, &parsed);
        assert!(checked.diagnostics.is_empty(), "{source}");
        let from = source.find("fn f(").unwrap() as u32;
        let last = checked
            .exits()
            .into_iter()
            .filter(|exit| exit.range.start >= from)
            .max_by_key(|exit| exit.range.start)
            .expect("an exit");
        let found: Vec<_> = last
            .owners
            .into_iter()
            .map(|(_, place, state)| (place.to_string(), state))
            .collect();
        assert_eq!(
            found,
            [("h".to_owned(), "maybe"), ("g".to_owned(), "maybe")],
            "{source}"
        );
    });
    cases.finish();
}
