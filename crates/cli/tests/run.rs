//! `medusa run` passes on the exit status and reports a signal.
//! @spec FR-35, NFR-2

mod support;

use support::{Folder, PROFILES, diagnostics, expect_diagnostic, run, text};

const TRAP: &str =
    "trap: index 3 is out of range for length 3, in values[index]\n  --> thin.dusa:2:12\n";

#[test]
fn passes_on_output_and_exit_status() {
    for (profile, place) in PROFILES {
        let folder = Folder::new();
        for (index, status) in [("1", 42), ("-1", 9)] {
            let mut arguments = vec!["run", "--thin", index];
            arguments.extend(profile);
            let output = run(&folder, &arguments);
            assert_eq!(
                output.status.code(),
                Some(status),
                "{}",
                text(&output.stderr)
            );
            assert_eq!(text(&output.stdout), "picked\n");
            assert_eq!(text(&output.stderr), "");
            assert_eq!(folder.names(place), ["thin"]);
        }
    }
}

#[test]
fn a_status_other_than_zero_is_no_error_of_medusa() {
    let folder = Folder::new();
    let output = run(&folder, &["run", "--thin", "1", "--json"]);
    assert_eq!(output.status.code(), Some(42));
    assert_eq!(text(&output.stdout), "picked\n");
    assert!(diagnostics(text(&output.stderr), 42).is_empty());
}

#[test]
fn reports_the_signal_after_the_message_of_the_trap() {
    for (profile, _) in PROFILES {
        let folder = Folder::new();
        let mut arguments = vec!["run", "--thin", "3"];
        arguments.extend(profile);
        let output = run(&folder, &arguments);
        assert_eq!(output.status.code(), Some(134));
        assert_eq!(text(&output.stdout), "");
        let message = text(&output.stderr).strip_prefix(TRAP).unwrap();
        assert!(message.starts_with("error[M8001]: "), "{message}");
        assert!(message.contains("SIGABRT"), "{message}");

        arguments.push("--json");
        let output = run(&folder, &arguments);
        assert_eq!(output.status.code(), Some(134));
        assert_eq!(text(&output.stdout), "");
        let lines = text(&output.stderr).strip_prefix(TRAP).unwrap();
        let found = diagnostics(lines, 134);
        assert_eq!(found.len(), 1);
        expect_diagnostic(&found[0], "M8001", &["SIGABRT"]);
    }
}
