//! Read one Medusa source file and report its syntax diagnostics.

use crate::{argument, usage};
use backend::Failure;
use report::Diagnostic;
use std::ffi::{OsStr, OsString};
use std::fs::{self, File};
use std::io::{self, Read};
use std::path::Path;

pub(super) fn is_source_path(arg: &OsStr) -> bool {
    !arg.as_encoded_bytes().starts_with(b"-")
        && Path::new(arg).extension() == Some(OsStr::new("med"))
}

pub(super) fn run(args: &[OsString], format: bool) -> Result<(u8, Vec<Diagnostic>), Failure> {
    let mut path = None;
    let mut json = false;
    let mut check = false;
    for arg in args {
        match arg.to_str() {
            Some("--json") if !json => json = true,
            Some("--check") if format && !check => check = true,
            _ if path.is_none() && is_source_path(arg) => path = Some(Path::new(arg)),
            _ if path.is_none() && !arg.as_encoded_bytes().starts_with(b"-") => {
                return Err(usage(format!(
                    "Expected a .med source file, found {:?}",
                    arg.to_string_lossy()
                )));
            }
            _ => return Err(argument(arg)),
        }
    }
    let path = path.ok_or_else(|| usage("Expected one .med source file"))?;
    let name = path.to_string_lossy();
    let bytes = read_source(path).map_err(|error| Failure {
        diagnostic: Diagnostic::error("M8004", format!("Cannot read source file {name:?}"))
            .with_cause(error.to_string()),
        exit: 2,
    })?;
    let source = syntax::decode(&name, bytes).map_err(|diagnostic| Failure {
        diagnostic,
        exit: 1,
    })?;
    let parsed = syntax::parse(&source);
    Ok((u8::from(parsed.has_errors()), parsed.diagnostics))
}

fn read_source(path: &Path) -> io::Result<Vec<u8>> {
    if !fs::metadata(path)?.is_file() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "not a regular file",
        ));
    }
    let mut bytes = Vec::new();
    File::open(path)?
        .take((syntax::MAX_BYTES + 1) as u64)
        .read_to_end(&mut bytes)?;
    Ok(bytes)
}
