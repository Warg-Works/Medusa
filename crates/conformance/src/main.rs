//! Run the selected Medusa cases in order and report what each invocation proved.

mod case;
mod observe;
mod process;
mod sandbox;

use case::{Case, Run};
use std::env;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};
use std::time::Duration;

/// The installed program, case selection and limits for a runner invocation.
struct Options {
    medusa: PathBuf,
    root: PathBuf,
    timeout: Duration,
    tests: Vec<String>,
    ids: Vec<String>,
}

impl Options {
    fn read(args: impl IntoIterator<Item = String>) -> Result<Self, String> {
        let mut args = args.into_iter();
        let mut medusa = None;
        let mut root = PathBuf::from("cases");
        let mut timeout = Duration::from_secs(60);
        let mut tests = Vec::new();
        let mut ids = Vec::new();
        while let Some(arg) = args.next() {
            let mut value = || {
                args.next()
                    .ok_or_else(|| format!("{arg} needs an argument"))
            };
            match arg.as_str() {
                "--medusa" if medusa.is_none() => medusa = Some(PathBuf::from(value()?)),
                "--cases" => root = PathBuf::from(value()?),
                "--timeout" => {
                    let seconds = value()?
                        .parse()
                        .ok()
                        .filter(|n| *n > 0)
                        .ok_or("--timeout needs a positive number of seconds")?;
                    timeout = Duration::from_secs(seconds);
                }
                "--test-command" => tests.push(value()?),
                "--" => {
                    ids.extend(args);
                    break;
                }
                _ if arg.starts_with('-') => return Err(format!("Unknown option {arg}")),
                _ => ids.push(arg),
            }
        }
        let medusa = medusa.ok_or("Specify the Medusa executable with --medusa PATH")?;
        let medusa = fs::canonicalize(&medusa)
            .map_err(|error| format!("Cannot locate {}: {error}", medusa.display()))?;
        Ok(Self {
            medusa,
            root,
            timeout,
            tests,
            ids,
        })
    }
}

fn main() -> ExitCode {
    match Options::read(env::args().skip(1)).and_then(run_all) {
        Ok(code) => ExitCode::from(code),
        Err(error) => {
            eprintln!("{error}");
            ExitCode::from(2)
        }
    }
}

fn run_all(options: Options) -> Result<u8, String> {
    let cases = case::load(&options.root, &options.ids, !options.tests.is_empty())?;
    let (mut passed, mut failed, mut skipped) = (0, 0, 0);
    for (folder, case) in cases {
        if let Some(machine) = case
            .runs
            .iter()
            .filter_map(|run| run.machine.as_deref())
            .find(|&machine| machine != "linux")
        {
            println!("{} skipped: needs {machine}", case.id);
            skipped += 1;
            continue;
        }
        let reasons = match run_case(&options, &folder, &case) {
            Ok(reasons) => reasons,
            Err(error) => vec![format!("cannot prepare the case: {error}")],
        };
        if reasons.is_empty() {
            println!("{} passed", case.id);
            passed += 1;
        } else {
            println!("{} failed", case.id);
            for reason in reasons {
                for line in reason.lines() {
                    println!("  {line}");
                }
            }
            failed += 1;
        }
    }
    println!("{passed} passed, {failed} failed, {skipped} skipped");
    Ok(u8::from(failed != 0))
}

fn run_case(options: &Options, folder: &Path, case: &Case) -> io::Result<Vec<String>> {
    let scratch = sandbox::Scratch::new()?;
    if let Some(test) = &case.test {
        let mut command = process::test_command(&options.tests, test);
        let result = process::capture(&mut command, scratch.path(), b"", options.timeout)?;
        let mut reasons = observe::status(&result, 0, options.timeout)
            .into_iter()
            .collect::<Vec<_>>();
        if !reasons.is_empty() {
            reasons.push(format!(
                "test {test} stdout: {}",
                String::from_utf8_lossy(&result.stdout)
            ));
            observe::include_stderr(&result, &mut reasons);
        }
        return Ok(reasons);
    }
    let work = scratch.path().join("work");
    sandbox::copy(folder, &work)?;
    for (index, run) in case.runs.iter().enumerate() {
        let reasons = match run_step(options, scratch.path(), &work, run) {
            Ok(reasons) => reasons,
            Err(error) => vec![error.to_string()],
        };
        if !reasons.is_empty() {
            return Ok(std::iter::once(format!("run {}:", index + 1))
                .chain(reasons)
                .collect());
        }
    }
    Ok(Vec::new())
}

fn run_step(options: &Options, scratch: &Path, work: &Path, run: &Run) -> io::Result<Vec<String>> {
    for (name, text) in &run.write {
        let path = sandbox::local(work, name)?;
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::write(path, text).map_err(|error| io::Error::other(format!("{name}: {error}")))?;
    }
    let mut command = Command::new(&options.medusa);
    command
        .current_dir(work)
        .args(&run.command)
        .env_remove("MEDUSA_TEST_FAULT")
        .env_remove("MEDUSA_TEST_TRACE")
        .envs(&run.env);
    if let Some(fault) = &run.fault {
        command.env("MEDUSA_TEST_FAULT", fault);
    }
    if let Some(trace) = &run.trace {
        command.env("MEDUSA_TEST_TRACE", sandbox::local(work, trace)?);
    }
    if run.codes.is_some() || run.at.is_some() || run.related.is_some() {
        command.arg("--json");
    }
    let result = process::capture(
        &mut command,
        scratch,
        run.stdin.as_deref().unwrap_or("").as_bytes(),
        options.timeout,
    )?;
    let mut reasons = observe::compare(&result, run, work, options.timeout);
    if !reasons.is_empty() {
        observe::include_stderr(&result, &mut reasons);
    }
    Ok(reasons)
}
