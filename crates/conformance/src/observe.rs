//! Compare only the observations named by a case and always compare its exit status.

use crate::{case::Run, process::Captured, sandbox};
use serde_json::Value;
use std::fs;
use std::{io, path::Path, time::Duration};

pub(crate) fn status(result: &Captured, expected: i32, timeout: Duration) -> Option<String> {
    match result.status {
        None => Some(format!("timed out after {} s", timeout.as_secs())),
        Some(actual) if actual != expected => {
            Some(format!("exit: expected {expected}, found {actual}"))
        }
        Some(_) => None,
    }
}

pub(crate) fn include_stderr(result: &Captured, reasons: &mut Vec<String>) {
    if !result.stderr.is_empty() {
        reasons.push(format!(
            "stderr: {}",
            String::from_utf8_lossy(&result.stderr)
        ));
    }
}

pub(crate) fn compare(result: &Captured, run: &Run, work: &Path, timeout: Duration) -> Vec<String> {
    let mut reasons: Vec<_> = status(result, run.exit, timeout).into_iter().collect();
    if let Some(expected) = &run.stdout
        && expected.as_bytes() != result.stdout
    {
        reasons.push(format!(
            "stdout: expected {expected:?}, found {:?}",
            String::from_utf8_lossy(&result.stdout)
        ));
    }
    let stderr = String::from_utf8_lossy(&result.stderr);
    let mut tail = stderr.as_ref();
    for text in &run.stderr {
        if let Some((_, rest)) = tail.split_once(text) {
            tail = rest;
        } else {
            reasons.push(format!("stderr does not contain {text:?} in order"));
            break;
        }
    }
    if run.codes.is_some() || run.at.is_some() || run.related.is_some() {
        match std::str::from_utf8(&result.stderr)
            .ok()
            .and_then(diagnostics)
        {
            Some(found) => compare_diagnostics(run, &found, &mut reasons),
            None => reasons.push("stderr is not a complete JSON diagnostic stream".into()),
        }
    }
    for (name, expected) in &run.files {
        let observed = sandbox::local(work, name).and_then(|path| {
            if !fs::metadata(&path)?.is_file() {
                return Err(io::Error::other("not a regular file"));
            }
            if expected == "*" {
                Ok(Vec::new())
            } else {
                fs::read(path)
            }
        });
        match observed {
            Ok(bytes) if expected != "*" && expected.as_bytes() != bytes => {
                reasons.push(format!(
                    "file {name:?}: expected {expected:?}, found {:?}",
                    String::from_utf8_lossy(&bytes)
                ));
            }
            Ok(_) => {}
            Err(error) => reasons.push(format!("file {name:?}: {error}")),
        }
    }
    for name in &run.absent {
        match sandbox::local(work, name).and_then(fs::symlink_metadata) {
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => reasons.push(format!("file {name:?}: {error}")),
            Ok(_) => reasons.push(format!("file {name:?} still exists")),
        }
    }
    reasons
}

fn diagnostics(stderr: &str) -> Option<Vec<Value>> {
    let mut messages: Vec<Value> = stderr
        .lines()
        .map(serde_json::from_str)
        .collect::<Result<_, _>>()
        .ok()?;
    let summary = messages.pop()?;
    (summary["kind"] == "summary"
        && summary["schema"] == 1
        && summary["errors"].is_u64()
        && summary["warnings"].is_u64()
        && summary["exit"].is_i64()
        && (!messages.is_empty() || (summary["errors"] == 0 && summary["warnings"] == 0))
        && messages.iter().all(|item| {
            item["kind"] == "diagnostic"
                && item["schema"] == 1
                && item["code"].is_string()
                && item["related"].is_array()
        }))
    .then_some(messages)
}

fn place(span: &Value) -> Option<String> {
    let file = span["file"].as_str()?;
    let line = span["start"]["line"].as_u64()?;
    let column = span["start"]["column"].as_u64()?;
    Some(format!("{file}:{line}:{column}"))
}

fn compare_diagnostics(run: &Run, found: &[Value], reasons: &mut Vec<String>) {
    if let Some(expected) = &run.codes {
        let codes: Vec<_> = found
            .iter()
            .filter_map(|item| item["code"].as_str())
            .collect();
        if *expected != codes {
            reasons.push(format!("codes: expected {expected:?}, found {codes:?}"));
        }
    }
    if let Some(expected) = &run.at {
        let at: Vec<_> = found
            .iter()
            .map(|item| place(&item["span"]).unwrap_or_default())
            .collect();
        if *expected != at {
            reasons.push(format!("places: expected {expected:?}, found {at:?}"));
        }
    }
    if let Some(expected) = &run.related {
        let related: Vec<Vec<_>> = found
            .iter()
            .map(|item| {
                item["related"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .map(|note| place(&note["span"]).unwrap_or_default())
                    .collect()
            })
            .collect();
        if *expected != related {
            reasons.push(format!(
                "related places: expected {expected:?}, found {related:?}"
            ));
        }
    }
}
