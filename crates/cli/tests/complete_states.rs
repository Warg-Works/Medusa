//! Every expression of an accepted program has a type or a named reason for none.
//! @spec FR-3, FR-54
mod places;
mod semantics;
mod support;
use places::{later, nothing, undecided};
use report::Source;
use semantics::{Example, FILE};
use std::fs;
use std::path::{Path, PathBuf};

const ID: &str = "fn id[T](x: T) -> T = x\n";

#[test]
fn a_member_of_a_union_waits_for_aggregates() {
    later(
        "record A:\n    n: int\nrecord B:\n    n: int\nfn f(u: A | B):\n    _ = «u.n»\n",
        "M6",
    );
}

#[test]
fn the_parts_of_a_vector_wait_for_tensors() {
    later("fn f(v: vec[f32, 4]):\n    _ = «v[0]»\n", "M12");
    later("fn f(v: vec[f32, 4]):\n    _ = «v.x»\n", "M12");
}

#[test]
fn a_variant_waits_for_aggregates() {
    let e = "enum E:\n    A\n    B(n: int)\n";
    later(&format!("{e}fn f():\n    _ = «E.A»\n"), "M6");
    later(&format!("{e}fn f():\n    _ = «E.B(1)»\n"), "M6");
}

#[test]
fn an_absent_value_waits_for_aggregates() {
    later("fn f():\n    _ = «None»\n", "M6");
    later("fn f(c: bool):\n    _ = «1 if c else None»\n", "M6");
}

#[test]
fn calls_of_later_forms_wait_for_their_module() {
    later(
        "trait T:\n    fn go() -> int\nfn f(t: dyn T):\n    _ = «t.go()»\n",
        "M10",
    );
    later("fn f():\n    _ = «linspace(0.0, 1.0, 5)»\n", "M12");
    later("fn f():\n    _ = «fma(1.0, 2.0, 3.0)»\n", "M12");
    later(
        "from std.math import sin\nfn f():\n    _ = «sin(1.0)»\n",
        "M9",
    );
    later("fn f():\n    h = «len»\n", "M10");
}

#[test]
fn what_follows_from_an_undecided_value_is_listed_too() {
    later(
        &format!("{ID}fn f():\n    (a, b) = id((1, 2))\n    _ = «a»\n    _ = «b»\n"),
        "M7",
    );
    later(
        &format!("{ID}fn f():\n    _ = «u8.try_from(id(3))»\n"),
        "M7",
    );
    later(&format!("{ID}fn f():\n    _ = «id(3).name»\n"), "M7");
    later("fn f(xs: list[float]):\n    _ = «mean(xs) + 1.0»\n", "M8");
    later("fn f(s: set[int]):\n    _ = «s.union(s).copy()»\n", "M11");
    nothing("fn f(text: str):\n    _ = text.split(\",\")[0]\n");
}

#[test]
fn a_value_for_an_option_is_listed_and_the_annotation_is_not() {
    let example = Example::new("fn f():\n    x: ‹int?› = «1»\n");
    let found = undecided(&example.source);
    assert!(
        found.contains(&(example.primary[0].clone(), "M6")),
        "{found:?}"
    );
    let annotation = &example.related[0];
    assert!(
        found
            .iter()
            .all(|(range, _)| range.end <= annotation.start || range.start >= annotation.end),
        "{found:?}"
    );
}

#[test]
fn what_has_no_value_is_not_listed() {
    nothing(
        "fn g(n: int):\n    pass\nfn f(xs: list[int]):\n    for i in 0 to 10:\n        match i:\n            case 0:\n                print(len(xs))\n            case _:\n                g(i)\n    n: u8 = u8(1)\n",
    );
}

/// The code blocks of a Markdown file that start with one of these fences.
fn blocks(text: &str, fences: &[&str]) -> Vec<String> {
    let mut found = Vec::new();
    let mut block: Option<(bool, String)> = None;
    for line in text.lines() {
        let fence = line.trim_start();
        match &mut block {
            None if fence.starts_with("```") => {
                block = Some((fences.contains(&fence.trim_end()), String::new()));
            }
            None => {}
            Some((wanted, code)) if fence.starts_with("```") => {
                if *wanted {
                    found.push(std::mem::take(code));
                }
                block = None;
            }
            Some((_, code)) => {
                code.push_str(line);
                code.push('\n');
            }
        }
    }
    found
}

/// Every file below a folder with this extension.
fn files(folder: &Path, extension: &str) -> Vec<PathBuf> {
    let mut found = Vec::new();
    for entry in fs::read_dir(folder).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            found.extend(files(&path, extension));
        } else if path.extension().is_some_and(|e| e == extension) {
            found.push(path);
        }
    }
    found.sort();
    found
}

/// Checks a program that the grammar accepts, and says whether it did. The
/// checker asserts in this build that no expression is without a state.
fn listed(origin: &str, text: &str) -> bool {
    let source = Source::new(FILE, text);
    let parsed = syntax::parse(&source);
    if parsed.diagnostics.iter().any(|d| d.code.starts_with("M1")) {
        return false;
    }
    println!("checking {origin}");
    let checked = check::check(&source, &parsed);
    for place in checked.undecided() {
        assert_ne!(
            place.module,
            "none",
            "{:?} in {origin}",
            &text[place.range.start as usize..place.range.end as usize]
        );
    }
    true
}

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

#[test]
fn no_example_and_no_case_has_an_expression_without_a_state() {
    let mut markdown = files(&root().join("docs/specification"), "md");
    markdown.push(root().join("README.md"));
    let mut checked = 0;
    for path in markdown {
        let text = fs::read_to_string(&path).unwrap();
        for (index, block) in blocks(&text, &["```medusa", "```text"]).iter().enumerate() {
            let origin = format!("{} block {index}", path.display());
            checked += usize::from(listed(&origin, block));
        }
    }
    assert!(checked > 30, "only {checked} examples were checked");
    let programs = files(&root().join("cases"), "dusa");
    assert!(programs.len() > 10, "{programs:?}");
    for path in programs {
        let text = fs::read_to_string(&path).unwrap();
        listed(&path.display().to_string(), &text);
    }
}

#[test]
fn the_linear_regression_of_the_specification_passes() {
    let text = fs::read_to_string(root().join("docs/specification/programs.md")).unwrap();
    let after = &text[text.find("#### B.2").unwrap()..];
    let program = blocks(after, &["```medusa"]).remove(0);
    for (range, module) in undecided(&program) {
        assert!(
            ["M6", "M7", "M12"].contains(&module),
            "{:?} left to {module}",
            &program[range]
        );
    }
    let source = Source::new(FILE, &program);
    let checked = check::check(&source, &syntax::parse(&source));
    let type_at = |before: &str, name: &str| {
        let offset = program.find(&format!("{before}{name}")).unwrap() + before.len();
        checked.type_at(offset as u32)
    };
    assert_eq!(type_at("for ", "epoch"), Some("i64"));
    assert_eq!(type_at("-= ", "RATE"), Some("f64"));
    // A member has no type at its name, so its type shows in what it refuses.
    let wrong = program.replacen(
        "p.slope -= RATE * ds\n",
        "p.slope -= RATE * ds\n        wrong: str = p.slope\n",
        1,
    );
    assert_ne!(wrong, program);
    let source = Source::new(FILE, &wrong);
    let checked = check::check(&source, &syntax::parse(&source));
    let found: Vec<_> = checked
        .diagnostics
        .iter()
        .map(|d| (d.code, d.message.to_string()))
        .collect();
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(
        found[0].0 == "M2030" && found[0].1.contains("f64"),
        "{found:?}"
    );
}
