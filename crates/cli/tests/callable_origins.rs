//! M26.15.2: a message about a call names the parameter of this function.
//! @spec FR-3, NFR-2
mod every;
mod findings;
mod semantics;
mod support;
use every::Cases;
use findings::report;

/// Two functions of one type, with the same name for their parameter.
fn pair(params: &str, first_first: bool) -> String {
    let one = format!("fn first({params}) -> int = 1\n");
    let two = format!("fn last({params}) -> int = 2\n");
    if first_first {
        format!("{one}{two}")
    } else {
        format!("{two}{one}")
    }
}

const PARAMS: [&str; 3] = ["*args: int", "args: int = 0", "args: int, c: int = 0"];

/// The ways to call the function `last` through a value.
const CALLS: [&str; 4] = [
    "h = last\n_ = h(True)",
    "h = [last]\n_ = h[0](True)",
    "h = last\nk = h\n_ = k(True)",
    "run(last)\nh = last\n_ = h(True)",
];

fn program(params: &str, first_first: bool, head: &str, lines: &str) -> String {
    format!(
        "{}{head}{}",
        pair(params, first_first),
        every::function("c: bool", lines)
    )
}

/// Each related place of the one message names `parameter` on the line of `function`.
fn names_the_parameter(source: &str, function: &str, parameter: &str) {
    let found = report(source, 1);
    assert_eq!(found[0].code(), "M2025", "{}", found[0].words());
    let related = found[0].value["related"].as_array().unwrap();
    assert!(
        !related.is_empty(),
        "no related place: {}",
        found[0].words()
    );
    let start = source.find(&format!("fn {function}(")).unwrap();
    let line = source[..start].matches('\n').count() + 1;
    for place in related {
        assert_eq!(place["span"]["start"]["line"], line, "{related:?}");
        let offset = |end: &str| place["span"][end]["offset"].as_u64().unwrap() as usize;
        let text = &source[offset("start")..offset("end")];
        assert!(text.contains(parameter), "{text:?} in {related:?}");
    }
}

#[test]
fn the_parameter_is_that_of_the_called_function() {
    let mut cases = Cases::default();
    for params in PARAMS {
        for first_first in [true, false] {
            for lines in CALLS {
                let head = "fn run(g: fn(int) -> int):\n    pass\n";
                let head = if lines.starts_with("run(") { head } else { "" };
                // A function with a default is not asked for as a plain function type here.
                if lines.starts_with("run(") && params != "*args: int" {
                    continue;
                }
                let source = program(params, first_first, head, lines);
                cases.case(&source, || names_the_parameter(&source, "last", "args"));
            }
        }
    }
    cases.finish();
}

#[test]
fn where_two_functions_can_be_meant_there_is_no_related_place() {
    let mut cases = Cases::default();
    for params in PARAMS {
        for first_first in [true, false] {
            for lines in [
                "h = first if c else last\n_ = h(True)",
                "h = last if c else first\n_ = h(True)",
                "h = first\nif c:\n    h = last\n_ = h(True)",
            ] {
                let source = program(params, first_first, "", lines);
                cases.case(&source, || {
                    let found = report(&source, 1);
                    assert_eq!(found[0].code(), "M2025", "{}", found[0].words());
                    let related = found[0].value["related"].as_array().unwrap();
                    assert!(related.is_empty(), "{related:?}");
                });
            }
        }
    }
    cases.finish();
}

#[test]
fn a_call_by_name_keeps_its_related_place() {
    let source = "fn last(*args: int) -> int = 2\nfn f():\n    _ = last(True)\n";
    names_the_parameter(source, "last", "args");
}
