//! Each `medusa run` starts its own build, also while others build in the same folder.
//! @spec FR-35

mod support;

use std::fs;
use std::path::Path;
use std::process::{Command, Output};
use std::sync::Barrier;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use support::{Folder, PROFILES, run, text};

fn thin(folder: &Folder, command: &str, index: &str, profile: &[&str]) -> Output {
    let mut arguments = vec![command, "--thin", index];
    arguments.extend(profile);
    run(folder, &arguments)
}

fn expect_picked(output: &Output, status: i32) {
    assert_eq!(
        output.status.code(),
        Some(status),
        "{}",
        text(&output.stderr)
    );
    assert_eq!(text(&output.stdout), "picked\n");
    assert_eq!(text(&output.stderr), "");
}

/// Publishes `other` at `program` again and again, as builds that finish at any
/// moment would. Links and renames only, so no program is ever open for writing.
fn keep_publishing(other: &Path, program: &Path, stop: &AtomicBool) {
    let next = other.with_extension("next");
    while !stop.load(Ordering::Relaxed) {
        fs::hard_link(other, &next).unwrap();
        fs::rename(&next, program).unwrap();
        // Renaming onto a link of the same file does nothing and leaves the name.
        let _ = fs::remove_file(&next);
    }
}

#[test]
fn starts_its_own_build_when_another_replaces_the_program() {
    for (profile, place) in PROFILES {
        let folder = Folder::new();
        let program = folder.path().join(place).join("thin");
        let other = folder.path().join("other");
        assert!(thin(&folder, "build", "-1", profile).status.success());
        fs::hard_link(&program, &other).unwrap();

        let stop = AtomicBool::new(false);
        let outputs: Vec<Output> = thread::scope(|scope| {
            scope.spawn(|| keep_publishing(&other, &program, &stop));
            let outputs = (0..5).map(|_| thin(&folder, "run", "1", profile)).collect();
            stop.store(true, Ordering::Relaxed);
            outputs
        });
        for output in &outputs {
            expect_picked(output, 42);
        }

        // The program is still published for everyone, and nothing else is left.
        expect_picked(&thin(&folder, "run", "0", profile), 7);
        expect_picked(&Command::new(&program).output().unwrap(), 7);
        assert_eq!(folder.names(place), ["thin"]);
    }
}

#[test]
fn overlapping_runs_each_give_their_own_status() {
    for (profile, place) in PROFILES {
        let folder = Folder::new();
        let start = Barrier::new(3);
        thread::scope(|scope| {
            let runs = [("0", 7), ("1", 42), ("2", 9)].map(|(index, status)| {
                let (folder, start) = (&folder, &start);
                let outputs = scope.spawn(move || {
                    start.wait();
                    (0..8)
                        .map(|_| thin(folder, "run", index, profile))
                        .collect::<Vec<_>>()
                });
                (outputs, status)
            });
            for (outputs, status) in runs {
                for output in outputs.join().unwrap() {
                    expect_picked(&output, status);
                }
            }
        });
        assert_eq!(folder.names(place), ["thin"]);
    }
}
