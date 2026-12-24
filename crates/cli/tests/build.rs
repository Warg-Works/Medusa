//! `medusa build` makes a working program in both profiles.
//! @spec FR-35

mod support;

use std::os::unix::process::ExitStatusExt;
use std::process::Command;
use support::{DEV, Folder, PROFILES, RELEASE, SIGABRT, diagnostics, run, text};

fn build(folder: &Folder, index: &str, profile: &[&str]) {
    let mut arguments = vec!["build", "--thin", index];
    arguments.extend(profile);
    let output = run(folder, &arguments);
    assert!(output.status.success(), "{}", text(&output.stderr));
    assert_eq!(text(&output.stdout), "");
    assert_eq!(text(&output.stderr), "");
}

#[test]
fn an_index_inside_gives_its_value() {
    for (profile, place) in PROFILES {
        let folder = Folder::new();
        for (index, status) in [
            ("0", 7),
            ("1", 42),
            ("2", 9),
            ("-1", 9),
            ("-2", 42),
            ("-3", 7),
        ] {
            build(&folder, index, profile);
            // The temporary folder is gone, and the program was replaced.
            assert_eq!(folder.names(place), ["thin"]);
            let output = Command::new(folder.path().join(place).join("thin"))
                .output()
                .unwrap();
            assert_eq!(output.status.code(), Some(status), "{index} {profile:?}");
            assert_eq!(text(&output.stdout), "picked\n");
            assert_eq!(text(&output.stderr), "");
        }
    }
}

#[test]
fn an_index_outside_traps_before_the_access() {
    for (profile, place) in PROFILES {
        let folder = Folder::new();
        for index in ["3", "-4", "9223372036854775807", "-9223372036854775808"] {
            build(&folder, index, profile);
            let output = Command::new(folder.path().join(place).join("thin"))
                .output()
                .unwrap();
            assert_eq!(output.status.signal(), Some(SIGABRT), "{index} {profile:?}");
            assert_eq!(text(&output.stdout), "");
            assert_eq!(
                text(&output.stderr),
                format!(
                    "trap: index {index} is out of range for length 3, in values[index]\n  \
                     --> thin.dusa:2:12\n"
                )
            );
        }
    }
}

#[test]
fn each_profile_has_its_own_folder() {
    let folder = Folder::new();
    build(&folder, "1", &[]);
    assert_eq!(folder.names("target"), ["dev"]);
    build(&folder, "0", &["--release"]);
    assert_eq!(folder.names("target"), ["dev", "release"]);
    for (place, status) in [(DEV, 42), (RELEASE, 7)] {
        let program = folder.path().join(place).join("thin");
        let output = Command::new(program).output().unwrap();
        assert_eq!(output.status.code(), Some(status));
    }
}

#[test]
fn json_ends_with_a_summary() {
    let folder = Folder::new();
    let output = run(&folder, &["build", "--thin", "1", "--json"]);
    assert!(output.status.success(), "{}", text(&output.stderr));
    assert_eq!(text(&output.stdout), "");
    assert!(diagnostics(text(&output.stderr), 0).is_empty());
}
