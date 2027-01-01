//! `medusa fmt` leaves a file alone that the user may not write (D-39).
//! @spec FR-1, NFR-2

mod support;

use std::fs::{self, OpenOptions, Permissions};
use std::os::unix::fs::{MetadataExt, PermissionsExt, symlink};
use std::path::Path;
use std::process::Output;
use support::{Folder, expect_json, expect_text, run, text};

const UGLY: &str = "X=1\nfn main( ):\n    pass\n";
const TIDY: &str = "X = 1\n\nfn main():\n    pass\n";

fn set_mode(path: &Path, mode: u32) {
    fs::set_permissions(path, Permissions::from_mode(mode)).unwrap();
}

/// A file with this mode, which this user must not be able to write.
fn protected(path: &Path, content: &str, mode: u32) {
    fs::write(path, content).unwrap();
    set_mode(path, mode);
    assert!(
        OpenOptions::new().write(true).open(path).is_err(),
        "this test needs a user who cannot write a file of mode {mode:o}"
    );
}

/// What must not change: the content, the mode and the identity of the file.
fn state(path: &Path) -> (String, u32, u64, i64, i64) {
    let facts = fs::metadata(path).unwrap();
    (
        fs::read_to_string(path).unwrap(),
        facts.mode(),
        facts.ino(),
        facts.mtime(),
        facts.mtime_nsec(),
    )
}

fn expect_silence(output: &Output) {
    let errors = text(&output.stderr);
    assert_eq!(output.status.code(), Some(0), "{errors}");
    assert_eq!((text(&output.stdout), errors), ("", ""));
}

/// `fmt` refuses the file, in text and in JSON, with the path as entered and the reason.
fn expect_refused(folder: &Folder, path: &str) {
    let named = [path, "Permission denied"];
    expect_text(&run(folder, &["fmt", path]), "M8003", 2, &named);
    expect_json(&run(folder, &["fmt", path, "--json"]), "M8003", 2, &named);
}

#[test]
fn a_file_that_may_not_be_written_stays_as_it_is() {
    // Also when only others may write it.
    for mode in [0o444, 0o400, 0o440, 0o466] {
        let folder = Folder::new();
        let file = folder.path().join("main.dusa");
        protected(&file, UGLY, mode);
        let before = state(&file);
        expect_refused(&folder, "main.dusa");
        assert_eq!(state(&file), before, "{mode:o}");
        assert_eq!(folder.names("."), ["main.dusa"]);

        // With the right to write it is formatted.
        set_mode(&file, 0o644);
        expect_silence(&run(&folder, &["fmt", "main.dusa"]));
        assert_eq!(fs::read_to_string(&file).unwrap(), TIDY);
    }
}

#[test]
fn through_a_symbolic_link_the_same_holds_for_the_real_file() {
    let folder = Folder::new();
    fs::create_dir(folder.path().join("sub")).unwrap();
    let real = folder.path().join("real.dusa");
    protected(&real, UGLY, 0o444);
    let link = folder.path().join("sub/link.dusa");
    symlink("../real.dusa", &link).unwrap();
    let before = state(&real);
    expect_refused(&folder, "sub/link.dusa");
    assert_eq!(state(&real), before);
    assert!(fs::symlink_metadata(&link).unwrap().is_symlink());
    assert_eq!(folder.names("."), ["real.dusa", "sub"]);
    assert_eq!(folder.names("sub"), ["link.dusa"]);
}

#[test]
fn reading_commands_work_on_it_as_before() {
    let folder = Folder::new();
    let file = folder.path().join("main.dusa");
    protected(&file, UGLY, 0o444);
    let before = state(&file);
    let output = run(&folder, &["fmt", "--check", "main.dusa"]);
    assert_eq!(output.status.code(), Some(1));
    let errors = text(&output.stderr);
    assert!(errors.starts_with("error[M1019]: "), "{errors}");
    assert!(!errors.contains("M8003"), "{errors}");
    expect_silence(&run(&folder, &["check", "main.dusa"]));
    // A file that cannot be read as a program is reported as ever.
    let broken = folder.path().join("broken.dusa");
    protected(&broken, "Y = (\n", 0o444);
    let output = run(&folder, &["fmt", "broken.dusa"]);
    assert_eq!(output.status.code(), Some(1));
    assert!(text(&output.stderr).starts_with("error[M1011]: "));
    assert_eq!(state(&file), before);
}

#[test]
fn a_file_that_has_the_layout_needs_no_write() {
    let folder = Folder::new();
    let file = folder.path().join("main.dusa");
    protected(&file, TIDY, 0o444);
    let before = state(&file);
    expect_silence(&run(&folder, &["fmt", "main.dusa"]));
    expect_silence(&run(&folder, &["fmt", "--check", "main.dusa"]));
    assert_eq!(state(&file), before);
}

#[test]
fn hard_links() {
    // A file that may be written is replaced, and the other link keeps the old text.
    let folder = Folder::new();
    let file = folder.path().join("main.dusa");
    let other = folder.path().join("other.dusa");
    fs::write(&file, UGLY).unwrap();
    fs::hard_link(&file, &other).unwrap();
    expect_silence(&run(&folder, &["fmt", "main.dusa"]));
    assert_eq!(fs::read_to_string(&file).unwrap(), TIDY);
    assert_eq!(fs::read_to_string(&other).unwrap(), UGLY);

    // One that may not be written stays, and stays linked.
    protected(&other, UGLY, 0o444);
    let second = folder.path().join("second.dusa");
    fs::hard_link(&other, &second).unwrap();
    let before = state(&other);
    expect_refused(&folder, "second.dusa");
    assert_eq!(state(&other), before);
    assert_eq!(state(&second), before);
    assert_eq!(
        folder.names("."),
        ["main.dusa", "other.dusa", "second.dusa"]
    );
}
