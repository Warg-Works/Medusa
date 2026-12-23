//! Load and validate complete conformance cases before executing any of them.

use serde::Deserialize;
use std::collections::BTreeMap;
use std::fs;
use std::path::{Component, Path, PathBuf};

/// The metadata and test steps of a single case directory.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Case {
    pub id: String,
    requirement: String,
    gate: u64,
    #[serde(rename = "level")]
    _level: String,
    pub test: Option<String>,
    #[serde(rename = "run", default)]
    pub runs: Vec<Run>,
}

/// Environment, input, and expected observations of one Medusa invocation.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Run {
    pub command: Vec<String>,
    #[serde(default)]
    pub exit: i32,
    pub codes: Option<Vec<String>>,
    pub at: Option<Vec<String>>,
    pub related: Option<Vec<Vec<String>>>,
    pub stdout: Option<String>,
    #[serde(default)]
    pub stderr: Vec<String>,
    pub machine: Option<String>,
    #[serde(default)]
    pub env: BTreeMap<String, String>,
    pub stdin: Option<String>,
    #[serde(default)]
    pub write: BTreeMap<String, String>,
    #[serde(default)]
    pub files: BTreeMap<String, String>,
    #[serde(default)]
    pub absent: Vec<String>,
    pub fault: Option<String>,
    pub trace: Option<String>,
}

pub(crate) fn load(
    root: &Path,
    ids: &[String],
    test_command: bool,
) -> Result<Vec<(PathBuf, Case)>, String> {
    let entries = fs::read_dir(root).map_err(|error| format!("{}: {error}", root.display()))?;
    let mut folders = BTreeMap::new();
    for entry in entries {
        let entry = entry.map_err(|error| error.to_string())?;
        if let Ok(id) = entry.file_name().into_string() {
            let kind = entry
                .file_type()
                .map_err(|error| format!("{id}: {error}"))?;
            if kind.is_dir() {
                folders.insert(id, entry.path());
            }
        }
    }
    if ids.is_empty() && folders.is_empty() {
        return Err(format!("No cases in {}", root.display()));
    }
    let selected: Vec<_> = if ids.is_empty() {
        folders.keys().collect()
    } else {
        ids.iter().collect()
    };
    selected
        .into_iter()
        .map(|id| {
            let folder = folders
                .get(id)
                .ok_or_else(|| format!("Unknown case {id}"))?;
            let manifest = folder.join("case.toml");
            let read = || -> Result<Case, String> {
                if !fs::symlink_metadata(&manifest)
                    .map_err(|error| error.to_string())?
                    .is_file()
                {
                    return Err("not a regular file".into());
                }
                let content = fs::read_to_string(&manifest).map_err(|error| error.to_string())?;
                toml::from_str(&content).map_err(|error| error.to_string())
            };
            let case = read().map_err(|error| format!("{id} case.toml: {error}"))?;
            if case.id != *id {
                return Err(format!(
                    "{id} case.toml: id {:?} does not match its folder",
                    case.id
                ));
            }
            case.validate(test_command)
                .map_err(|error| format!("{id} case.toml: {error}"))?;
            Ok((folder.clone(), case))
        })
        .collect()
}

impl Case {
    fn validate(&self, test_command: bool) -> Result<(), String> {
        if self.requirement.is_empty() || self.gate == 0 {
            return Err("a requirement and positive gate are needed".into());
        }
        if let Some(test) = &self.test {
            if !self.runs.is_empty()
                || test
                    .split_once("::")
                    .is_none_or(|(krate, name)| !test_name(krate) || !test_name(name))
            {
                return Err("test must be crate::name, in place of [[run]]".into());
            }
            if !test_command {
                return Err("test needs --test-command".into());
            }
        } else if self.runs.is_empty() {
            return Err("at least one [[run]] is needed".into());
        }
        for run in &self.runs {
            if run.command.is_empty() || run.command[0].is_empty() {
                return Err("command must not be empty".into());
            }
            if let Some(machine) = run.machine.as_deref()
                && !matches!(machine, "linux" | "windows-vm" | "fresh-fedora")
            {
                return Err(format!("unknown machine {machine:?}"));
            }
            for name in run
                .write
                .keys()
                .chain(run.files.keys())
                .chain(&run.absent)
                .chain(&run.trace)
            {
                if !relative(name) {
                    return Err(format!("path {name:?} must stay inside the case folder"));
                }
            }
        }
        Ok(())
    }
}

fn test_name(name: &str) -> bool {
    name.as_bytes()
        .first()
        .is_some_and(u8::is_ascii_alphanumeric)
        && name
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || b"-_".contains(&byte))
}

fn relative(name: &str) -> bool {
    !name.is_empty()
        && Path::new(name)
            .components()
            .all(|component| matches!(component, Component::Normal(_)))
}
