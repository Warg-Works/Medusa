//! M26.12.3: an index cannot begin with `write`.
//! @spec FR-1, FR-3, NFR-2
mod every;
mod semantics;
mod support;
use every::{Cases, answer, function, within};
use semantics::Example;

const HEAD: &str = "record R:\n    x: int\nrecord G[T]:\n    v: T\n";

/// A collection `t` that is indexed, by its parameter or its first lines, and whether an
/// element of it can be written.
const COLLECTIONS: [(&str, &str, bool); 9] = [
    ("write t: list[int]", "", true),
    ("write t: slice[int]", "", true),
    ("write t: array[int, 3]", "", true),
    ("write t: tuple[int, int]", "", false),
    ("write t: dict[int, int]", "", true),
    ("write t: str", "", false),
    ("write t: tensor[f32, (3,)]", "", true),
    ("write t: G[int]", "", true),
    ("write u: list[int]", "t = []\nt.append(1)", true),
];

/// Collections whose element at `0` is indexed again.
const NESTED: [(&str, &str); 5] = [
    ("write t: list[list[int]]", ""),
    ("write t: dict[int, list[int]]", ""),
    ("write t: list[str]", ""),
    ("write t: tuple[list[int], int]", ""),
    ("write u: list[int]", "t = []\nt.append([1])"),
];

/// A line that reaches an index which begins with `write`, with `@` for the word and what
/// follows it, and whether its one fault is that index.
fn accesses() -> Vec<(&'static str, &'static str, &'static str, bool)> {
    let mut all = Vec::new();
    for (params, first, writable) in COLLECTIONS {
        all.push((params, first, "_ = t[@]", true));
        all.push((params, first, "t[@] = 1", writable));
        all.push((params, first, "t[@] += 1", writable));
        // Two indices are one more fault where the value takes one.
        all.push((params, first, "_ = t[@, 0]", false));
    }
    for (params, first) in NESTED {
        all.push((params, first, "_ = t[0][@]", true));
    }
    let matrix = "write t: tensor[f32, (3, 3)]";
    for line in ["_ = t[@, 0]", "_ = t[0, @]", "t[0, @] = 1"] {
        all.push((matrix, "", line, true));
    }
    all
}

fn program(params: &str, first: &str, line: &str) -> String {
    let lines = if first.is_empty() {
        line.to_owned()
    } else {
        format!("{first}\n{line}")
    };
    format!(
        "{HEAD}{}",
        function(&format!("{params}, write s: str"), &lines)
    )
}

/// One message with this code at the mark. Where the line has another fault, only this code
/// is counted.
fn refused(source: &str, code: &str, alone: bool) {
    if alone {
        within(source, &[code]);
        return;
    }
    let example = Example::new(source);
    let found = answer(&example.source);
    let named: Vec<_> = found
        .messages
        .iter()
        .filter(|(other, ..)| *other == code)
        .collect();
    assert_eq!(named.len(), 1, "{:?}", found.messages);
    let mark = &example.primary[0];
    assert!(
        mark.start <= named[0].1.start && named[0].1.end <= mark.end,
        "{:?}",
        found.messages
    );
    assert!(!found.modules().contains("none"), "{:?}", found.undecided);
}

#[test]
fn a_type_behind_write_is_no_value() {
    let mut cases = Cases::default();
    for (params, first, access, alone) in accesses() {
        for ty in ["int", "R", "int?"] {
            let line = access.replace('@', &format!("write «{ty}»"));
            let source = program(params, first, &line);
            cases.case(format!("{params}: {line}"), || {
                refused(&source, "M2035", alone);
            });
        }
    }
    cases.finish();
}

#[test]
fn a_value_behind_write_is_refused() {
    let mut cases = Cases::default();
    for (params, first, access, alone) in accesses() {
        let line = access.replace('@', "«write s»");
        let source = program(params, first, &line);
        cases.case(format!("{params}: {line}"), || {
            refused(&source, "M2018", alone);
            let example = Example::new(&source);
            let found = answer(&example.source);
            assert!(
                found
                    .messages
                    .iter()
                    .any(|(.., said)| said == "An index cannot begin with write"),
                "{:?}",
                found.messages
            );
        });
    }
    cases.finish();
}

#[test]
fn an_unknown_name_behind_write_has_one_message() {
    let mut cases = Cases::default();
    for (params, first, access, alone) in accesses() {
        let line = access.replace('@', "write «missing»");
        let source = program(params, first, &line);
        cases.case(format!("{params}: {line}"), || {
            refused(&source, "M2002", alone);
        });
    }
    cases.finish();
}

#[test]
fn type_arguments_may_begin_with_write() {
    let mut cases = Cases::default();
    let head = format!("{HEAD}fn id[T](v: T) -> T = v\n");
    for source in [
        format!("{head}fn f(g: G[write int]):\n    pass\n"),
        format!("{head}fn f[T](s: slice[write T]):\n    pass\n"),
        format!("{head}fn f(x: int):\n    _ = id[write int](x)\n"),
    ] {
        cases.case(&source, || {
            let found = answer(&source);
            assert!(
                !found
                    .codes()
                    .iter()
                    .any(|code| matches!(*code, "M2002" | "M2018" | "M2035")),
                "{:?}",
                found.messages
            );
        });
    }
    cases.finish();
}

#[test]
fn an_index_without_write_stays() {
    let mut cases = Cases::default();
    for (params, first, _) in COLLECTIONS {
        if params.contains("G[") || params.contains("str") {
            continue;
        }
        let source = program(params, first, "_ = t[0]");
        cases.case(params, || {
            assert_eq!(answer(&source).codes(), [""; 0], "{source}");
        });
    }
    cases.finish();
}
