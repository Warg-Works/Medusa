//! A crash of the native library is an internal fault that names the function.
//! @spec FR-35 (CLI16), NFR-2

mod support;

use support::{Folder, PROFILES, expect_caught, medusa, run_as, text};

#[test]
fn a_crash_names_the_function_and_the_signal() {
    for function in ["pick#0", "main#0"] {
        expect_caught(
            &format!("abort-in:{function}"),
            "M9001",
            3,
            &[function, "SIGABRT"],
        );
    }
}

#[test]
fn a_crash_names_the_pass() {
    for (profile, _) in PROFILES {
        let folder = Folder::new();
        let mut arguments = vec!["build", "--thin", "1"];
        arguments.extend(profile);
        let fault = Some("abort-in:pick#0");
        let output = run_as(&medusa(), &folder, &arguments, fault);
        let errors = text(&output.stderr);
        assert!(
            errors.contains("optimize") || errors.contains("emit"),
            "{errors}"
        );
    }
}
