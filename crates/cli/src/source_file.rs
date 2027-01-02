//! Read and check one source file, or safely publish its canonical layout.

use crate::{argument, usage};
use backend::Failure;
use report::{Diagnostic, Span};
use std::ffi::{OsStr, OsString};
use std::fs::{self, File, Metadata};
use std::io::{self, Read};
use std::path::Path;

mod replace;

pub(super) fn is_source_path(arg: &OsStr) -> bool {
    !arg.as_encoded_bytes().starts_with(b"-")
        && Path::new(arg).extension() == Some(OsStr::new("dusa"))
}

pub(super) fn run(args: &[OsString], format: bool) -> Result<(u8, Vec<Diagnostic>), Failure> {
    let mut path = None;
    let mut json = false;
    let mut check = false;
    let mut release = false;
    for arg in args {
        match arg.to_str() {
            Some("--json") if !json => json = true,
            Some("--check") if format && !check => check = true,
            // A profile is accepted for check, but does not change source rules.
            Some("--release") if !format && !release => release = true,
            _ if path.is_none() && is_source_path(arg) => path = Some(Path::new(arg)),
            _ if path.is_none() && !arg.as_encoded_bytes().starts_with(b"-") => {
                return Err(usage(format!(
                    "Expected a .dusa source file, found {:?}",
                    arg.to_string_lossy()
                )));
            }
            _ => return Err(argument(arg)),
        }
    }
    let path = path.ok_or_else(|| usage("Expected one .dusa source file"))?;
    let name = path.to_string_lossy();
    let read_error = |error: io::Error| Failure {
        diagnostic: Diagnostic::error("M8004", format!("Cannot read source file {name:?}"))
            .with_cause(error.to_string()),
        exit: 2,
    };
    // In write mode keep the name of the actual file from the start, not the symlink.
    let real = if format && !check {
        Some(fs::canonicalize(path).map_err(read_error)?)
    } else {
        None
    };
    let (bytes, metadata) = read_source(real.as_deref().unwrap_or(path)).map_err(read_error)?;
    let source = syntax::decode(&name, bytes).map_err(|diagnostic| Failure {
        diagnostic,
        exit: 1,
    })?;
    let mut parsed = syntax::parse(&source);
    if !format {
        let checked = check::check_for_cli(&source, &parsed);
        let internal_fault = checked.has_internal_fault();
        parsed.diagnostics.extend(checked.diagnostics);
        if internal_fault {
            return Ok((3, parsed.diagnostics));
        }
    }
    if parsed.has_errors() {
        return Ok((1, parsed.diagnostics));
    }
    if format
        && let Some(output) = syntax::format(&parsed)
        && output != source.text()
    {
        if let Some(real) = real {
            if let Err(error) = replace::write(&real, &metadata, output.as_bytes()) {
                parsed.diagnostics.push(
                    Diagnostic::error("M8003", format!("Cannot write source file {name:?}"))
                        .with_cause(error.to_string()),
                );
                return Ok((2, parsed.diagnostics));
            }
        } else {
            let range = first_different_line(source.text(), &output);
            parsed.diagnostics.push(
                Diagnostic::error("M1019", "Source is not formatted")
                    .at(Span::new(&source, range))
                    .with_help(format!("Run medusa fmt {}", shell_word(&name))),
            );
            return Ok((1, parsed.diagnostics));
        }
    }
    Ok((0, parsed.diagnostics))
}

fn read_source(path: &Path) -> io::Result<(Vec<u8>, Metadata)> {
    if !fs::metadata(path)?.is_file() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "not a regular file",
        ));
    }
    let file = File::open(path)?;
    let metadata = file.metadata()?;
    let mut bytes = Vec::new();
    file.take((syntax::MAX_BYTES + 1) as u64)
        .read_to_end(&mut bytes)?;
    Ok((bytes, metadata))
}

fn first_different_line(before: &str, after: &str) -> std::ops::Range<u32> {
    let mut offset = 0;
    let mut formatted = after.split_inclusive('\n');
    for original in before.split_inclusive('\n') {
        if formatted.next() != Some(original) {
            let length = original.trim_end_matches(['\r', '\n']).len() as u32;
            return offset..offset + length;
        }
        offset += original.len() as u32;
    }
    offset..offset
}

fn shell_word(name: &str) -> String {
    if name
        .bytes()
        .all(|byte| byte.is_ascii_alphanumeric() || b"-_./".contains(&byte))
    {
        name.to_string()
    } else {
        format!("'{}'", name.replace('\'', "'\\''"))
    }
}
