//! The Medusa CLI entry point for the driver and its isolated compiler child.

#![expect(
    clippy::result_large_err,
    reason = "Forward the backend's diagnostic and exit status together."
)]

use std::ffi::{OsStr, OsString};
use std::os::fd::AsRawFd as _;
use std::os::unix::process::{CommandExt as _, ExitStatusExt as _};
use std::process::{Command, ExitCode};
use std::{env, io};

use backend::{BuiltProgram, Failure};
use plan::{Profile, thin};
use report::Diagnostic;

mod source_file;

fn main() -> ExitCode {
    let args: Vec<_> = env::args_os().skip(1).collect();
    if args == ["--version"] {
        println!("medusa {}", env!("CARGO_PKG_VERSION"));
        return ExitCode::SUCCESS;
    }
    if args == ["__lower"] {
        return match env::current_exe().and_then(|exe| backend::lower_child(&exe)) {
            Ok(()) => ExitCode::SUCCESS,
            Err(_) => ExitCode::from(3),
        };
    }
    let json = args.iter().any(|arg| arg == "--json");
    let result = match args.first().and_then(|arg| arg.to_str()) {
        Some("check") => source_file::run(&args[1..], false),
        Some("fmt") => source_file::run(&args[1..], true),
        _ => dispatch(&args).map(|exit| (exit, Vec::new())),
    };
    match result {
        Ok((exit, diagnostics)) => finish(json, exit, diagnostics),
        Err(Failure { diagnostic, exit }) => finish(json, exit, vec![diagnostic]),
    }
}

fn finish(json: bool, exit: u8, diagnostics: Vec<Diagnostic>) -> ExitCode {
    // @spec NFR-2 — report the same rejection details in text and JSON, without color.
    let _ = report::write(diagnostics, json, i32::from(exit), &mut io::stderr().lock());
    ExitCode::from(exit)
}

fn usage(message: impl Into<String>) -> Failure {
    Failure {
        diagnostic: Diagnostic::error("M8002", message),
        exit: 2,
    }
}

fn argument(arg: &OsStr) -> Failure {
    usage(format!("Invalid argument {:?}", arg.to_string_lossy()))
}

fn parse_options(args: &[OsString]) -> Result<(i64, Profile), Failure> {
    let mut args = args.iter();
    let mut index = None;
    let mut profile = Profile::Dev;
    let mut json = false;
    while let Some(arg) = args.next() {
        match arg.to_str() {
            Some("--release") if profile == Profile::Dev => profile = Profile::Release,
            Some("--json") if !json => json = true,
            Some("--thin") if index.is_none() => {
                let value = args
                    .next()
                    .ok_or_else(|| usage("--thin needs an integer index"))?;
                if value.is_empty() {
                    return Err(usage("--thin needs an integer index"));
                }
                index = Some(
                    value
                        .to_str()
                        .and_then(|str| str.parse().ok())
                        .ok_or_else(|| argument(value))?,
                );
            }
            _ if source_file::is_source_path(arg) => return Err(source_not_compilable()),
            _ => return Err(argument(arg)),
        }
    }
    index
        .map(|index| (index, profile))
        .ok_or_else(source_not_compilable)
}

fn source_not_compilable() -> Failure {
    usage("Medusa cannot compile source yet; use --thin INDEX to compile the fixed program")
}

fn no_executable(error: io::Error) -> Failure {
    Failure {
        diagnostic: Diagnostic::error("M6003", "Cannot locate the medusa executable")
            .with_cause(error.to_string()),
        exit: 2,
    }
}

fn dispatch(args: &[OsString]) -> Result<u8, Failure> {
    let (command, options) = args
        .split_first()
        .ok_or_else(|| usage("Use medusa build --thin INDEX, run --thin INDEX, or --version"))?;
    let run = match command.to_str() {
        Some("build") => false,
        Some("run") => true,
        Some("--version") => return Err(argument(options.first().unwrap_or(command))),
        _ => return Err(argument(command)),
    };
    let (index, profile) = parse_options(options)?;
    let exe = env::current_exe().map_err(no_executable)?;
    let program = backend::build(&exe, &thin(index, profile), profile)?;
    if run { run_program(&program) } else { Ok(0) }
}

fn run_program(program: &BuiltProgram) -> Result<u8, Failure> {
    // Resolve the open file at exec, without inheriting the descriptor after exec.
    let status = Command::new(format!("/proc/self/fd/{}", program.file.as_raw_fd()))
        .arg0(&program.path)
        .status()
        .map_err(|error| Failure {
            diagnostic: Diagnostic::error(
                "M8003",
                format!("Cannot execute {}", program.path.display()),
            )
            .with_cause(error.to_string()),
            exit: 2,
        })?;
    if let Some(signal) = status.signal() {
        return Err(Failure {
            diagnostic: Diagnostic::error("M8001", format!("Program ended with {status}")),
            exit: (128 + signal) as u8,
        });
    }
    Ok(status.code().unwrap_or(1) as u8)
}
