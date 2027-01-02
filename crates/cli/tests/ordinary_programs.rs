//! M4.5.1: ordinary programs need no extra word (NFR-1).
//! The programs stand in `cases/ordinary/`, as somebody writes them who comes from Python.
//! @spec FR-11, FR-12, NFR-1
mod ownership;
mod semantics;
mod support;

use semantics::FILE;
use std::fs;
use std::path::PathBuf;

/// Each program with what it costs: how often it says `.copy()`, and how many of its
/// parameters say `copy`. A second value is wanted at each of these places (D-48, D-49).
const COPIES: [(&str, usize, usize); 8] = [
    ("common_divisor", 0, 2),
    ("count_words", 1, 0),
    ("group_words", 2, 0),
    ("longest_word", 1, 0),
    ("merge_sorted", 2, 0),
    ("transpose", 1, 0),
    ("tuple_rows", 1, 0),
    ("votes", 2, 0),
];

fn programs() -> Vec<(String, String)> {
    let folder: PathBuf = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../cases/ordinary");
    let mut found: Vec<_> = fs::read_dir(folder)
        .unwrap()
        .map(|entry| {
            let path = entry.unwrap().path();
            let name = path.file_stem().unwrap().to_str().unwrap().to_owned();
            assert_eq!(path.extension().unwrap(), "dusa", "{name}");
            (name, fs::read_to_string(path).unwrap())
        })
        .collect();
    found.sort();
    found
}

#[test]
fn there_are_thirty_programs_of_ten_to_forty_lines() {
    let programs = programs();
    assert!(programs.len() >= 30, "{}", programs.len());
    for (name, source) in &programs {
        let lines = source.lines().count();
        assert!((10..=40).contains(&lines), "{name} has {lines} lines");
        assert!(
            source.contains("\nfn main():\n") || source.starts_with("fn main():\n"),
            "{name}"
        );
        for word in ["borrow", "where", "match"] {
            assert!(
                !source
                    .split(|c: char| !c.is_alphanumeric())
                    .any(|one| one == word),
                "{word} in {name}"
            );
        }
    }
}

#[test]
fn the_words_that_the_programs_cost_are_counted() {
    for (name, source) in programs() {
        let copies = source.matches(".copy()").count();
        let words = source
            .lines()
            .filter(|line| line.starts_with("fn "))
            .map(|line| line.matches("(copy ").count() + line.matches(", copy ").count())
            .sum::<usize>();
        let (copies_expected, words_expected) = COPIES
            .iter()
            .find(|(listed, ..)| *listed == name)
            .map_or((0, 0), |(_, a, b)| (*a, *b));
        assert_eq!((copies, words), (copies_expected, words_expected), "{name}");
    }
}

#[test]
fn each_program_passes_and_all_of_it_is_checked() {
    let mut failed = Vec::new();
    for (name, source) in programs() {
        let result = std::panic::catch_unwind(|| {
            ownership::passes(&source);
            let file = report::Source::new(FILE, source.as_str());
            let checked = check::check(&file, &syntax::parse(&file));
            assert!(checked.undecided().is_empty(), "{:?}", checked.undecided());
        });
        if result.is_err() {
            failed.push(name);
        }
    }
    assert!(failed.is_empty(), "{failed:?}");
}

#[test]
fn medusa_check_says_nothing_of_them() {
    for (_, source) in programs() {
        ownership::report(&source, 0);
    }
}
