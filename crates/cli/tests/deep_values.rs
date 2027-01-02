//! M27.5.5: deep nesting takes time in proportion to its depth. The limits are those of
//! a debug build, which is what this test runs.
//! @spec FR-3, NFR-2
mod semantics;
mod support;
use semantics::{FILE, save};
use std::fmt::Write;
use std::io::Read;
use std::process::{Command, Stdio};
use std::sync::{Mutex, PoisonError};
use std::thread;
use std::time::{Duration, Instant};
use support::{Folder, medusa};

/// One timed check at a time, so that they do not slow each other down.
static CLOCK: Mutex<()> = Mutex::new(());

/// `x0 = []`, then each next value around the one before, as `around` writes it with `§`.
fn nested(levels: usize, around: &str, last: &str) -> String {
    let mut source = "fn f(d: list[int]):\n    x0 = []\n".to_owned();
    for level in 1..=levels {
        let value = around.replace('§', &format!("x{}", level - 1));
        writeln!(source, "    x{level} = {value}").unwrap();
    }
    source.push_str(last);
    source
}

/// Runs `check` and stops it at the time limit. Returns the exit status and the errors.
fn checked_within(source: &str, limit: Duration) -> (Option<i32>, String) {
    let _turn = CLOCK.lock().unwrap_or_else(PoisonError::into_inner);
    let folder = Folder::new();
    save(&folder, source);
    let start = Instant::now();
    let mut child = Command::new(medusa())
        .args(["check", FILE])
        .current_dir(folder.path())
        // This is about types: ownership has tests of its own.
        .env("MEDUSA_TEST_STAGE", "types")
        .env_remove("MEDUSA_TEST_FAULT")
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut errors = child.stderr.take().unwrap();
    let reader = thread::spawn(move || {
        let mut text = String::new();
        errors.read_to_string(&mut text).unwrap();
        text
    });
    let status = loop {
        if let Some(status) = child.try_wait().unwrap() {
            break status;
        }
        if start.elapsed() >= limit {
            child.kill().unwrap();
            child.wait().unwrap();
            panic!("check did not end within {limit:?}");
        }
        thread::sleep(Duration::from_millis(20));
    };
    (status.code(), reader.join().unwrap())
}

const APPEND: &str = "    x0.append(1)\n";

#[test]
fn ten_thousand_nested_lists_are_accepted() {
    let source = nested(10_000, "[§]", APPEND);
    let (status, errors) = checked_within(&source, Duration::from_secs(30));
    assert_eq!((status, errors.as_str()), (Some(0), ""));
}

#[test]
fn ten_thousand_nested_lists_without_a_type_ask_once() {
    let source = nested(10_000, "[§]", "");
    let (status, errors) = checked_within(&source, Duration::from_secs(30));
    assert_eq!(status, Some(1), "{errors}");
    let heads: Vec<_> = errors
        .lines()
        .filter(|line| line.starts_with("error["))
        .collect();
    assert_eq!(
        heads,
        ["error[M2007]: Cannot infer the element type of x0"],
        "{errors}"
    );
    assert!(errors.contains(&format!("{FILE}:2:5\n")), "{errors}");
}

fn accepted_in_five_seconds(around: &str) {
    let source = nested(2_000, around, APPEND);
    let (status, errors) = checked_within(&source, Duration::from_secs(5));
    assert_eq!((status, errors.as_str()), (Some(0), ""));
}

#[test]
fn two_thousand_nested_comprehensions() {
    accepted_in_five_seconds("[§ for q in d]");
}

#[test]
fn two_thousand_nested_tuples() {
    accepted_in_five_seconds("(§, 1)");
}

#[test]
fn two_thousand_nested_dictionaries() {
    accepted_in_five_seconds("{1: §}");
}
