//! What the tests of the program medusa share: folders, installations and readers for messages.
#![allow(dead_code)] // each test uses its own part

use serde_json::{Value, json};
use std::ffi::OsStr;
use std::os::unix::fs::symlink;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::atomic::{AtomicU32, Ordering};
use std::{env, fs};

pub const SIGABRT: i32 = 6;
pub const DEV: &str = "target/dev/x86_64-linux";
pub const RELEASE: &str = "target/release/x86_64-linux";
pub const PROFILES: [(&[&str], &str); 2] = [(&[], DEV), (&["--release"], RELEASE)];

/// The program under test, inside the layout that tools/dev.py makes.
pub fn medusa() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_medusa"))
}

/// `lib` beside the folder of the program under test.
pub fn lib() -> PathBuf {
    medusa().parent().unwrap().parent().unwrap().join("lib")
}

/// An empty folder that is removed again when the test passes.
pub struct Folder(PathBuf);

impl Folder {
    pub fn new() -> Self {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let name = format!(
            "medusa-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        );
        let path = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
        let _ = fs::remove_dir_all(&path);
        fs::create_dir_all(&path).unwrap();
        Self(path)
    }

    pub fn path(&self) -> &Path {
        &self.0
    }

    /// Names in a folder below this one, sorted. A missing folder has none.
    pub fn names(&self, below: &str) -> Vec<String> {
        let Ok(entries) = fs::read_dir(self.0.join(below)) else {
            return Vec::new();
        };
        let mut names: Vec<String> = entries
            .map(|entry| entry.unwrap().file_name().into_string().unwrap())
            .collect();
        names.sort();
        names
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        if !std::thread::panicking() {
            let _ = fs::remove_dir_all(&self.0);
        }
    }
}

/// A copy of the installation in which a test can change one part.
pub struct Installation {
    folder: Folder,
}

impl Installation {
    pub fn new() -> Self {
        let folder = Folder::new();
        fs::create_dir(folder.path().join("bin")).unwrap();
        // Not a copy: a program started by another test meanwhile would hold the
        // file open for writing, and Linux refuses to run it then (ETXTBSY).
        fs::hard_link(medusa(), folder.path().join("bin/medusa")).unwrap();
        link_files(&lib(), &folder.path().join("lib"));
        Self { folder }
    }

    pub fn medusa(&self) -> PathBuf {
        self.folder.path().join("bin/medusa")
    }

    pub fn part(&self, name: &str) -> PathBuf {
        self.folder.path().join("lib").join(name)
    }

    pub fn replace(&self, name: &str, with: &Path) {
        assert!(with.exists(), "{} is missing", with.display());
        fs::remove_file(self.part(name)).unwrap();
        symlink(with, self.part(name)).unwrap();
    }
}

fn link_files(from: &Path, to: &Path) {
    fs::create_dir_all(to).unwrap();
    for entry in fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let target = to.join(entry.file_name());
        if entry.file_type().unwrap().is_dir() {
            link_files(&entry.path(), &target);
        } else {
            symlink(fs::canonicalize(entry.path()).unwrap(), target).unwrap();
        }
    }
}

pub fn run_as<S: AsRef<OsStr>>(
    program: &Path,
    folder: &Folder,
    arguments: &[S],
    fault: Option<&str>,
) -> Output {
    let mut command = Command::new(program);
    command
        .args(arguments)
        .current_dir(folder.path())
        .env_remove("MEDUSA_TEST_FAULT");
    if let Some(fault) = fault {
        command.env("MEDUSA_TEST_FAULT", fault);
    }
    command.output().unwrap()
}

pub fn run<S: AsRef<OsStr>>(folder: &Folder, arguments: &[S]) -> Output {
    run_as(&medusa(), folder, arguments, None)
}

pub fn text(bytes: &[u8]) -> &str {
    std::str::from_utf8(bytes).unwrap()
}

/// Expects this one error in text form, with each of `named` in it.
pub fn expect_text(output: &Output, code: &str, exit: i32, named: &[&str]) {
    let errors = text(&output.stderr);
    assert_eq!(output.status.code(), Some(exit), "{errors}");
    assert_eq!(text(&output.stdout), "", "{errors}");
    assert!(errors.starts_with(&format!("error[{code}]: ")), "{errors}");
    assert_eq!(errors.matches("error[").count(), 1, "{errors}");
    assert!(!errors.contains('\u{1b}'), "{errors}");
    for name in named {
        assert!(errors.contains(name), "no {name} in {errors}");
    }
}

/// Reads JSON Lines and returns the diagnostics before the summary.
pub fn diagnostics(lines: &str, exit: i32) -> Vec<Value> {
    let mut values: Vec<Value> = lines
        .lines()
        .map(|line| serde_json::from_str(line).unwrap_or_else(|_| panic!("no JSON: {line}")))
        .collect();
    let summary = values.pop().expect("a summary");
    assert_eq!(
        summary,
        json!({"schema": 1, "kind": "summary", "errors": values.len(), "warnings": 0, "exit": exit})
    );
    values
}

/// Expects this one error as JSON, with each of `named` in its message, cause or help.
pub fn expect_json(output: &Output, code: &str, exit: i32, named: &[&str]) {
    let errors = text(&output.stderr);
    assert_eq!(output.status.code(), Some(exit), "{errors}");
    assert_eq!(text(&output.stdout), "", "{errors}");
    let found = diagnostics(errors, exit);
    assert_eq!(found.len(), 1, "{errors}");
    expect_diagnostic(&found[0], code, named);
}

pub fn expect_diagnostic(diagnostic: &Value, code: &str, named: &[&str]) {
    assert_eq!(diagnostic["schema"], 1);
    assert_eq!(diagnostic["kind"], "diagnostic");
    assert_eq!(diagnostic["code"], code);
    assert_eq!(diagnostic["severity"], "error");
    assert_eq!(diagnostic["span"], Value::Null);
    assert_eq!(diagnostic["related"], json!([]));
    let mut said = diagnostic["message"].as_str().unwrap().to_string();
    assert!(!said.is_empty());
    said += "\n";
    said += diagnostic["cause"].as_str().unwrap_or_default();
    for help in diagnostic["help"].as_array().unwrap() {
        said += "\n";
        said += help["message"].as_str().unwrap();
    }
    for name in named {
        assert!(said.contains(name), "no {name} in {said}");
    }
}

/// Builds and runs with a planted fault, in both profiles and both forms. Each
/// has to fail with this error, and leave an older program and nothing else.
pub fn expect_caught(fault: &str, code: &str, exit: i32, named: &[&str]) {
    for (profile, place) in PROFILES {
        let folder = Folder::new();
        for command in ["build", "run"] {
            let mut arguments = vec![command, "--thin", "1"];
            arguments.extend(profile);
            let output = run_as(&medusa(), &folder, &arguments, Some(fault));
            expect_text(&output, code, exit, named);
            arguments.push("--json");
            let output = run_as(&medusa(), &folder, &arguments, Some(fault));
            expect_json(&output, code, exit, named);
            assert_eq!(folder.names(place), [""; 0], "{fault} left something");
        }

        let program = folder.path().join(place).join("thin");
        fs::create_dir_all(program.parent().unwrap()).unwrap();
        fs::write(&program, "older").unwrap();
        let mut arguments = vec!["build", "--thin", "1"];
        arguments.extend(profile);
        let output = run_as(&medusa(), &folder, &arguments, Some(fault));
        expect_text(&output, code, exit, named);
        assert_eq!(folder.names(place), ["thin"]);
        assert_eq!(fs::read(&program).unwrap(), b"older");
    }
}
