//! M27.1.2: a comprehension over an open list has the type of its written form.
//! @spec FR-3, NFR-2
mod every;
mod semantics;
mod support;
use every::{Cases, answer, at_line};
use report::Source;
use semantics::FILE;

const HEAD: &str = "fn gl(a: list[int]) -> int = 0\nfn gen[T](x: T) -> T = x\n";

/// `first` declares `x`, then come the lines.
fn function(first: &str, lines: &str) -> String {
    let mut source = format!("{HEAD}fn f(d: list[int], o: int?):\n    {first}\n");
    for line in lines.lines() {
        source.push_str(&format!("    {line}\n"));
    }
    source
}

/// Code, line, column and words of each message.
fn said(source: &str) -> Vec<(&'static str, usize, usize, String)> {
    let found = answer(source);
    assert!(!found.modules().contains("none"), "{:?}", found.undecided);
    let mut said: Vec<_> = found
        .messages
        .into_iter()
        .map(|(code, range, words)| {
            let (line, column) = at_line(source, range.start);
            (code, line, column, words)
        })
        .collect();
    said.sort();
    said
}

/// Line, kind and type of each operation.
fn recorded(text: &str) -> Vec<(usize, &'static str, Option<String>)> {
    let source = Source::new(FILE, text);
    let parsed = syntax::parse(&source);
    let mut found: Vec<_> = check::check(&source, &parsed)
        .operations()
        .into_iter()
        .map(|o| (at_line(text, o.range.start as usize).0, o.kind, o.ty))
        .collect();
    found.sort();
    found
}

/// Programs that the written form accepts: no message, and the same types.
fn like_the_written(ty: &str, value: &str, forms: &[&str]) {
    let mut cases = Cases::default();
    for lines in forms {
        let open = function(&format!("x = {value}"), lines);
        let written = function(&format!("x: {ty} = {value}"), lines);
        cases.case(&open, || {
            assert_eq!(said(&written), [], "the written form:\n{written}");
            assert_eq!(said(&open), []);
            assert_eq!(recorded(&open), recorded(&written), "{written}");
        });
    }
    cases.finish();
}

#[test]
fn a_list_of_the_items_is_a_list_of_numbers() {
    like_the_written(
        "list[int]",
        "[]",
        &[
            "y = [a for a in x]\nx.append(1)",
            "y = [a for a in x]\nx.append(1)\nz: list[int] = y",
            "for q in d:\n    y = [a for a in x]\n    z: list[int] = y\n    x.append(q)",
            "z: list[int] = [a for a in x]\nx.append(1)",
            "for a in [b for b in x]:\n    k: int = a\nx.append(1)",
            "_ = sum([a for a in x])\nx.append(1)",
            "y = [a for a in x]\n_ = y == d\nx.append(1)",
            "_ = sum(a for a in [b for b in x])\nx.append(1)",
            "y = [a for a in x]\ny.append(2)\nx.append(1)",
            "_ = [[b for b in x] for a in d]\nx.append(1)",
            "_ = [a for a in x if a > 0][0] + 1\nx.append(1)",
        ],
    );
}

#[test]
fn a_set_a_filter_two_clauses_and_a_comprehension_inside() {
    like_the_written(
        "list[int]",
        "[]",
        &[
            "z: set[int] = {a for a in x}\nx.append(1)",
            "y = {a for a in x}\n_ = 1 in y\nx.append(1)",
            "y = [a for a in x if a > 0]\nz: list[int] = y\nx.append(1)",
            "y = [a + b for a in x for b in x]\nz: list[int] = y\nx.append(1)",
            "y = [b for a in x for b in [a]]\nz: list[int] = y\nx.append(1)",
            "y = [[b for b in x] for a in x]\nz: list[list[int]] = y\nx.append(1)",
            "z: tuple[list[int], int] = ([a for a in x], 1)\nx.append(1)",
            "_ = gl([a for a in x])\nx.append(1)",
        ],
    );
}

#[test]
fn a_list_of_lists_passes_its_items_on() {
    like_the_written(
        "list[list[int]]",
        "[]",
        &[
            "y = [a for a in x]\ny[0].append(1)\nx.append(d)",
            "y = [a for a in x]\nx.append(d)\ny[0].append(1)",
        ],
    );
    like_the_written(
        "list[list[int]]",
        "[[]]",
        &["y = [a for a in x]\nx[0].append(1)"],
    );
}

#[test]
fn a_refused_use_has_the_words_of_the_written_form() {
    let mut cases = Cases::default();
    for lines in [
        "y = [a * 2 for a in x]\nk: str = y\nx.append(1)",
        "y = [a for a in x]\nk: str = y\nx.append(1)",
        "y = [a for a in x if a > 0]\ny.append(\"a\")\nx.append(1)",
    ] {
        let open = function("x = []", lines);
        let written = function("x: list[int] = []", lines);
        cases.case(&open, || {
            let expected = said(&written);
            assert_eq!(expected.len(), 1, "{written}");
            assert_eq!(said(&open), expected);
        });
    }
    cases.finish();
}

#[test]
fn a_generic_source_or_item_asks_for_no_annotation() {
    let mut cases = Cases::default();
    for lines in ["_ = [q for q in gen([])]", "_ = [gen([]) for q in d]"] {
        let source = function("pass", lines);
        cases.case(&source, || {
            assert_eq!(said(&source), []);
        });
    }
    cases.finish();
}

#[test]
fn sum_min_and_max_take_a_generator() {
    let mut forms = Vec::new();
    for head in ["sum", "min", "max"] {
        forms.push(format!("_ = {head}(a for a in x)\nx.append(1)"));
        forms.push(format!(
            "_ = {head}(a * 2 for a in x if a > 0)\nx.append(1)"
        ));
        forms.push(format!("w = (a for a in x)\n_ = {head}(w)\nx.append(1)"));
    }
    forms.push("t = 0\nfor q in d:\n    t += sum(a for a in x)\n    x.append(q)".to_owned());
    let forms: Vec<_> = forms.iter().map(String::as_str).collect();
    like_the_written("list[int]", "[]", &forms);
}

#[test]
fn a_parameter_that_cannot_be_named_is_refused() {
    let mut cases = Cases::default();
    for item in ["a", "a + 1"] {
        for (evidence, ty) in [("", "int"), ("x.append(1)", "int"), ("x.append(o)", "int?")] {
            let lines = format!("_ = sum(values=({item} for a in x))\n{evidence}");
            let open = function("x = []", &lines);
            let written = function(&format!("x: list[{ty}] = []"), &lines);
            cases.case(&open, || {
                let expected = said(&written);
                assert!(
                    expected.iter().any(|one| one.0 == "M2024"),
                    "{expected:?}\n{written}"
                );
                assert_eq!(said(&open), expected, "{written}");
            });
        }
    }
    cases.finish();
}
