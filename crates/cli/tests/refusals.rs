//! A wrong command line and a missing part of the installation are named.
//! @spec FR-35, NFR-2

mod support;

use std::ffi::{OsStr, OsString};
use std::fs;
use std::os::unix::ffi::OsStrExt;
use support::{
    DEV, Folder, Installation, PROFILES, expect_json, expect_text, medusa, run, run_as, text,
};

#[test]
fn names_the_wrong_argument() {
    let folder = Folder::new();
    for (arguments, named) in [
        (&["fly"][..], "fly"),
        (&["--version", "extra"], "extra"),
        (&["build", "--thin"], "--thin"),
        (&["build", "--thin", "one"], "one"),
        (&["build", "--thin", "1.5"], "1.5"),
        (&["build", "--thin", ""], "--thin"),
        (
            &["build", "--thin", "9223372036854775808"],
            "9223372036854775808",
        ),
        (&["build", "--thin", "1", "--fast"], "--fast"),
        (&["build", "--thin", "1", "extra"], "extra"),
        (&["run", "--thin", "1", "--fast"], "--fast"),
        (&["run", "--thin", "one"], "one"),
    ] {
        expect_text(&run(&folder, arguments), "M8002", 2, &[named]);
        let mut json = arguments.to_vec();
        json.insert(1, "--json");
        if arguments[0].starts_with("build") || arguments[0].starts_with("run") {
            expect_json(&run(&folder, &json), "M8002", 2, &[named]);
        }
    }
    let not_text = [OsStr::new("build"), OsStr::from_bytes(b"--\xff")].map(OsString::from);
    expect_text(&run(&folder, &not_text), "M8002", 2, &["--"]);
    assert_eq!(folder.names("."), [""; 0]);
}

#[test]
fn says_what_to_type_while_source_cannot_be_compiled() {
    let folder = Folder::new();
    for command in ["build", "run"] {
        let output = run(&folder, &[command]);
        expect_text(&output, "M8002", 2, &["source", "--thin"]);
        let output = run(&folder, &[command, "--json"]);
        expect_json(&output, "M8002", 2, &["source", "--thin"]);
    }
    assert_eq!(folder.names("."), [""; 0]);
}

#[test]
fn names_a_missing_part_of_the_installation() {
    for part in [
        "libmedusa_backend_testing.so",
        "ld.lld",
        "medusa/libruntime.a",
        "sysroot/x86_64-linux/Scrt1.o",
        "sysroot/x86_64-linux/crti.o",
        "sysroot/x86_64-linux/crtn.o",
        "sysroot/x86_64-linux/libc.so.6",
        "sysroot/x86_64-linux/libc_nonshared.a",
        "sysroot/x86_64-linux/libgcc_s.so.1",
    ] {
        let installation = Installation::new();
        fs::remove_file(installation.part(part)).unwrap();
        let folder = Folder::new();
        let named = format!("lib/{part}");
        for command in ["build", "run"] {
            let arguments = [command, "--thin", "1"];
            let output = run_as(&installation.medusa(), &folder, &arguments, None);
            expect_text(&output, "M6003", 2, &[&named]);
        }
        let arguments = ["build", "--thin", "1", "--json"];
        let output = run_as(&installation.medusa(), &folder, &arguments, None);
        expect_json(&output, "M6003", 2, &[&named]);
        assert_eq!(folder.names(DEV), [""; 0], "without {part}");

        let output = run_as(&installation.medusa(), &folder, &["--version"], None);
        assert!(output.status.success(), "--version needs no {part}");
    }
}

#[test]
fn a_complete_copy_of_the_installation_works_elsewhere() {
    let installation = Installation::new();
    let folder = Folder::new();
    let output = run_as(
        &installation.medusa(),
        &folder,
        &["run", "--thin", "1"],
        None,
    );
    assert_eq!(output.status.code(), Some(42), "{}", text(&output.stderr));
}

#[test]
fn passes_on_the_message_of_the_linker() {
    let installation = Installation::new();
    let empty = Folder::new();
    let archive = empty.path().join("libruntime.a");
    fs::write(&archive, "!<arch>\n").unwrap();
    installation.replace("medusa/libruntime.a", &archive);

    for (profile, place) in PROFILES {
        let folder = Folder::new();
        let mut arguments = vec!["build", "--thin", "1"];
        arguments.extend(profile);
        // A runtime of another version fails in the same way, at this symbol.
        let named = ["ld.lld", "undefined symbol", "md_rt_version_1"];
        let output = run_as(&installation.medusa(), &folder, &arguments, None);
        expect_text(&output, "M6004", 3, &named);
        arguments.push("--json");
        let output = run_as(&installation.medusa(), &folder, &arguments, None);
        expect_json(&output, "M6004", 3, &named);
        assert_eq!(folder.names(place), [""; 0]);
    }
}

#[test]
fn passes_on_the_message_of_the_native_library() {
    let installation = Installation::new();
    let stand_in = support::lib().join("stand-ins/refusing.so");
    installation.replace("libmedusa_backend_testing.so", &stand_in);

    let folder = Folder::new();
    let named = ["the stand-in refuses \"pick#0\""];
    let arguments = ["build", "--thin", "1"];
    let output = run_as(&installation.medusa(), &folder, &arguments, None);
    expect_text(&output, "M6005", 3, &named);
    let arguments = ["run", "--thin", "1", "--json"];
    let output = run_as(&installation.medusa(), &folder, &arguments, None);
    expect_json(&output, "M6005", 3, &named);
    assert_eq!(folder.names(DEV), [""; 0]);
}

#[test]
fn names_a_folder_that_cannot_be_written() {
    let folder = Folder::new();
    fs::write(folder.path().join("target"), "a file").unwrap();
    let output = run(&folder, &["build", "--thin", "1"]);
    expect_text(&output, "M8003", 2, &["target"]);
    let output = run_as(&medusa(), &folder, &["run", "--thin", "1", "--json"], None);
    expect_json(&output, "M8003", 2, &["target"]);
    assert_eq!(fs::read(folder.path().join("target")).unwrap(), b"a file");
}
