//! The Medusa CLI entry point for the driver and its isolated compiler child.

use std::ffi::{OsStr, OsString};
use std::process::ExitCode;
use std::{env, io};

use backend::Failure;
use plan::{Profile, thin};
use report::{Diagnostic, summary_json};

fn main() -> ExitCode {
    let args: Vec<_> = env::args_os().skip(1).collect();
    if args == ["--version"] {
        println!("medusa {}", env!("CARGO_PKG_VERSION"));
        return ExitCode::SUCCESS;
    }
    if args == ["__lower"] {
        return match env::current_exe()
            .and_then(|exe| backend::lower_child(&exe, cfg!(feature = "testing")))
        {
            Ok(()) => ExitCode::SUCCESS,
            Err(_) => ExitCode::from(3),
        };
    }
    let json = args.iter().any(|arg| arg == "--json");
    match build(&args) {
        Ok(()) => finish(json, 0, None),
        Err(Failure { diagnostic, exit }) => finish(json, exit, Some(diagnostic)),
    }
}

fn finish(json: bool, exit: u8, diagnostic: Option<Diagnostic>) -> ExitCode {
    let errors = usize::from(diagnostic.is_some());
    if let Some(diagnostic) = diagnostic {
        eprintln!(
            "{}",
            if json {
                diagnostic.json()
            } else {
                diagnostic.text()
            }
        );
    }
    if json {
        eprintln!("{}", summary_json(errors, 0, i32::from(exit)));
    }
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
            _ => return Err(argument(arg)),
        }
    }
    index.map(|index| (index, profile)).ok_or_else(|| {
        usage("Medusa cannot compile source yet; use --thin INDEX to compile the fixed program")
    })
}

fn no_executable(error: io::Error) -> Failure {
    Failure {
        diagnostic: Diagnostic::error("M6003", "Cannot locate the medusa executable")
            .with_cause(error.to_string()),
        exit: 2,
    }
}

fn build(args: &[OsString]) -> Result<(), Failure> {
    let (command, options) = args
        .split_first()
        .ok_or_else(|| usage("Use medusa build --thin INDEX or medusa --version"))?;
    if command != "build" {
        return Err(argument(
            options
                .first()
                .filter(|_| command == "--version")
                .unwrap_or(command),
        ));
    }
    let (index, profile) = parse_options(options)?;
    let exe = env::current_exe().map_err(no_executable)?;
    backend::build(&exe, &thin(index, profile), profile).map(|_| ())
}
