//! `medusa fmt FILE` writes the one layout, and `fmt --check` only reports what differs.
//! @spec FR-1, NFR-2

mod support;

use serde_json::{Value, json};
use std::fs::{self, Permissions};
use std::os::unix::fs::{MetadataExt, PermissionsExt, symlink};
use std::process::Output;
use support::{Folder, expect_text, run, text};

const UGLY: &str = "X=1\nfn main( ):\n    pass\n";
const TIDY: &str = "X = 1\n\nfn main():\n    pass\n";

fn folder_with(content: &str) -> Folder {
    let folder = Folder::new();
    fs::write(folder.path().join("main.dusa"), content).unwrap();
    folder
}

fn content(folder: &Folder) -> String {
    fs::read_to_string(folder.path().join("main.dusa")).unwrap()
}

fn expect_silence(output: &Output) {
    let errors = text(&output.stderr);
    assert_eq!(output.status.code(), Some(0), "{errors}");
    assert_eq!((text(&output.stdout), errors), ("", ""));
}

#[test]
fn writes_the_layout_into_the_file() {
    let folder = folder_with(UGLY);
    expect_silence(&run(&folder, &["fmt", "main.dusa"]));
    assert_eq!(content(&folder), TIDY);
    assert_eq!(folder.names("."), ["main.dusa"]);
}

#[test]
fn a_tidy_file_is_not_written_again() {
    let folder = folder_with(TIDY);
    let before = fs::metadata(folder.path().join("main.dusa")).unwrap();
    expect_silence(&run(&folder, &["fmt", "main.dusa"]));
    let after = fs::metadata(folder.path().join("main.dusa")).unwrap();
    assert_eq!(
        (before.ino(), before.mtime(), before.mtime_nsec()),
        (after.ino(), after.mtime(), after.mtime_nsec())
    );
    expect_silence(&run(&folder, &["fmt", "--check", "main.dusa"]));
}

#[test]
fn check_names_the_first_line_that_differs_and_writes_nothing() {
    let folder = folder_with("X = 1\nY=2\nZ=3\n");
    let output = run(&folder, &["fmt", "--check", "main.dusa"]);
    assert_eq!(output.status.code(), Some(1));
    let errors = text(&output.stderr);
    assert!(errors.starts_with("error[M1019]: "), "{errors}");
    assert!(
        errors.contains("--> main.dusa:2:1\n   |\n 2 | Y=2\n   | ^^^\n"),
        "{errors}"
    );
    assert!(errors.contains("medusa fmt main.dusa"), "{errors}");
    assert_eq!(errors.matches("error[").count(), 1, "{errors}");
    assert_eq!(content(&folder), "X = 1\nY=2\nZ=3\n");

    let output = run(&folder, &["fmt", "main.dusa", "--check", "--json"]);
    assert_eq!(output.status.code(), Some(1));
    let mut lines = text(&output.stderr).lines();
    let found: Value = serde_json::from_str(lines.next().unwrap()).unwrap();
    assert_eq!(found["code"], "M1019");
    assert_eq!(
        found["span"]["start"],
        json!({"line": 2, "column": 1, "offset": 6})
    );
    let summary: Value = serde_json::from_str(lines.next().unwrap()).unwrap();
    assert_eq!(
        (&summary["errors"], &summary["exit"]),
        (&json!(1), &json!(1))
    );
}

#[test]
fn check_sees_what_a_line_does_not_show() {
    for text in ["X = 1", "X = 1\r\n", "X = 1\n\n", "X = 1 \n", "\nX = 1\n"] {
        let folder = folder_with(text);
        let output = run(&folder, &["fmt", "--check", "main.dusa"]);
        assert_eq!(output.status.code(), Some(1), "{text:?}");
        assert!(support::text(&output.stderr).starts_with("error[M1019]: "));
        expect_silence(&run(&folder, &["fmt", "main.dusa"]));
        assert_eq!(content(&folder), "X = 1\n");
    }
}

#[test]
fn a_file_with_mistakes_stays_as_it_is() {
    let broken = "X=1\nY = (\n";
    let folder = folder_with(broken);
    for arguments in [&["fmt", "main.dusa"][..], &["fmt", "--check", "main.dusa"]] {
        let output = run(&folder, arguments);
        assert_eq!(output.status.code(), Some(1));
        let errors = text(&output.stderr);
        assert!(errors.starts_with("error[M1011]: "), "{errors}");
        assert!(!errors.contains("M1019"), "{errors}");
        assert_eq!(content(&folder), broken);
        assert_eq!(folder.names("."), ["main.dusa"]);
    }
}

#[test]
fn a_warning_does_not_stop_it() {
    let folder = folder_with("$[ a ]$\n\nX=1\n");
    let output = run(&folder, &["fmt", "main.dusa"]);
    assert_eq!(output.status.code(), Some(0));
    assert!(text(&output.stderr).starts_with("warning[M1014]: "));
    assert_eq!(content(&folder), "$[ a ]$\n\nX = 1\n");
}

#[test]
fn permissions_and_a_link_to_the_file_stay() {
    let folder = Folder::new();
    let real = folder.path().join("real.dusa");
    fs::write(&real, UGLY).unwrap();
    fs::set_permissions(&real, Permissions::from_mode(0o640)).unwrap();
    let link = folder.path().join("main.dusa");
    symlink("real.dusa", &link).unwrap();
    expect_silence(&run(&folder, &["fmt", "main.dusa"]));
    assert!(fs::symlink_metadata(&link).unwrap().is_symlink());
    assert_eq!(fs::read_to_string(&real).unwrap(), TIDY);
    assert_eq!(
        fs::metadata(&real).unwrap().permissions().mode() & 0o777,
        0o640
    );
    assert_eq!(folder.names("."), ["main.dusa", "real.dusa"]);
}

/// The file is replaced as a whole. Where that is not possible, the old one stays.
#[test]
fn a_file_that_cannot_be_written_stays_whole() {
    let folder = folder_with(UGLY);
    fs::set_permissions(folder.path(), Permissions::from_mode(0o555)).unwrap();
    let output = run(&folder, &["fmt", "main.dusa"]);
    fs::set_permissions(folder.path(), Permissions::from_mode(0o755)).unwrap();
    expect_text(&output, "M8003", 2, &["main.dusa"]);
    assert_eq!(content(&folder), UGLY);
    assert_eq!(folder.names("."), ["main.dusa"]);
}
