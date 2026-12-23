//! Smoke tests for the headless CLI and its exit status.

use std::process::Command;

#[test]
fn reports_workspace_version() {
    let output = Command::new(env!("CARGO_BIN_EXE_medusa"))
        .arg("--version")
        .output()
        .unwrap();
    assert!(output.status.success());
    assert_eq!(
        output.stdout,
        concat!("medusa ", env!("CARGO_PKG_VERSION"), "\n").as_bytes()
    );
    assert!(output.stderr.is_empty());
}
