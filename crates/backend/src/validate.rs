//! Validates the native ELF header and metadata against the independent Rust plan.

#![expect(
    clippy::result_large_err,
    reason = "Validation returns a diagnostic by value as specified by the backend interface."
)]

use std::collections::{BTreeMap, BTreeSet};

use plan::Plan;
use report::Diagnostic;
use serde::{Deserialize, de::DeserializeOwned};
use serde_json::value::RawValue;

pub(crate) const LLVM_MAJOR: u32 = 23;
pub(crate) const LLVM_MINOR: u32 = 1;

type Raw = Box<RawValue>;
type Checked<T> = Result<T, Diagnostic>;

/// Schema 1 uses raw fields so type errors can identify the field, not just a JSON offset.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Metadata {
    schema: Raw,
    kind: Raw,
    triple: Raw,
    llvm: Raw,
    entries: Raw,
    capabilities: Raw,
    guards: Raw,
    accesses: Raw,
    bindings: Raw,
}

/// A native entry record; duplicate fields are rejected by deserialization.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct EntryRecord {
    symbol: Raw,
    signature: Raw,
    mode: Raw,
}

/// A native access record, including the guard IDs observed at the instruction.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct AccessRecord {
    id: Raw,
    region: Raw,
    kind: Raw,
    guards: Raw,
}

/// Check an object and evidence before the driver can link or publish them.
pub fn validate(plan: &Plan, artifact: &[u8], metadata: &[u8]) -> Checked<()> {
    validate_for_llvm(plan, artifact, metadata, None)
}

pub(crate) fn validate_for_llvm(
    plan: &Plan,
    artifact: &[u8],
    metadata: &[u8],
    negotiated: Option<&str>,
) -> Checked<()> {
    if artifact.len() < 64
        || artifact[..7] != *b"\x7fELF\x02\x01\x01"
        || artifact[16..24] != [1, 0, 62, 0, 1, 0, 0, 0]
        || artifact[52..54] != [64, 0]
    {
        return Err(invalid(
            "Expected a 64-bit, little-endian x86-64 ELF relocatable object",
        ));
    }

    let text = std::str::from_utf8(metadata)
        .map_err(|error| invalid(format!("Metadata are not UTF-8: {error}")))?;
    let metadata: Metadata = record(text, "metadata")?;
    let schema: u32 = read(&metadata.schema, "schema")?;
    if schema != 1 {
        return Err(invalid(format!("Expected metadata schema 1, got {schema}")));
    }
    same_text(&metadata.kind, "kind", "object", "Metadata")?;
    same_text(
        &metadata.triple,
        "triple",
        &plan.contract.triple,
        "Metadata",
    )?;
    let version: String = read(&metadata.llvm, "llvm")?;
    if !compatible_llvm(&version) {
        return Err(invalid(format!(
            "Metadata llvm version {version:?} is not {LLVM_MAJOR}.{LLVM_MINOR}.x"
        )));
    }
    if let Some(negotiated) = negotiated
        && version != negotiated
    {
        return Err(invalid(format!(
            "Metadata llvm version {version:?} differs from the negotiated {negotiated:?}"
        )));
    }
    let bindings: Vec<Raw> = read(&metadata.bindings, "bindings")?;
    if !bindings.is_empty() {
        return Err(invalid("Unexpected bindings in a CPU object"));
    }

    let capabilities: Vec<String> = read(&metadata.capabilities, "capabilities")?;
    let capabilities = names(&capabilities, "capability", plan)?;
    same_names(
        &capabilities,
        &plan.contract.capabilities,
        "capability",
        plan,
    )?;

    let guards: Vec<String> = read(&metadata.guards, "guards")?;
    let guards = names(&guards, "guard", plan)?;
    same_names(&guards, &plan.contract.guards, "guard", plan)?;

    check_entries(plan, &metadata.entries)?;
    check_accesses(plan, &metadata.accesses, &guards)
}

fn invalid(message: impl Into<String>) -> Diagnostic {
    Diagnostic::error("M6002", message)
}

fn subject(plan: &Plan, kind: &str, id: &str) -> String {
    if let Some(place) = plan.places.get(id) {
        format!(
            "{kind} {id} at {}:{}:{}",
            place.file, place.line, place.column
        )
    } else {
        format!("{kind} {id}")
    }
}

fn record<T: DeserializeOwned>(text: &str, name: &str) -> Checked<T> {
    if !text.trim_start().starts_with('{') {
        return Err(invalid(format!("Expected {name} to be a JSON object")));
    }
    serde_json::from_str(text).map_err(|error| invalid(format!("Invalid {name}: {error}")))
}

fn read<T: DeserializeOwned>(raw: &RawValue, name: &str) -> Checked<T> {
    serde_json::from_str(raw.get()).map_err(|error| invalid(format!("Invalid {name}: {error}")))
}

fn same_text(raw: &RawValue, field: &str, expected: &str, subject: &str) -> Checked<()> {
    let found: String = read(raw, field)?;
    if found == expected {
        Ok(())
    } else {
        Err(invalid(format!(
            "{subject}: expected {field} {expected:?}, got {found:?}"
        )))
    }
}

fn compatible_llvm(version: &str) -> bool {
    let mut parts = version.split('.');
    let mut number = || parts.next()?.parse::<u32>().ok();
    number() == Some(LLVM_MAJOR)
        && number() == Some(LLVM_MINOR)
        && number().is_some()
        && parts.next().is_none()
}

fn names<'a>(items: &'a [String], kind: &str, plan: &Plan) -> Checked<BTreeSet<&'a str>> {
    let mut set = BTreeSet::new();
    for id in items {
        if id.is_empty() || !set.insert(id.as_str()) {
            return Err(invalid(format!(
                "Empty or duplicate {}",
                subject(plan, kind, id)
            )));
        }
    }
    Ok(set)
}

fn same_names(found: &BTreeSet<&str>, expected: &[String], kind: &str, plan: &Plan) -> Checked<()> {
    for id in expected {
        if !found.contains(id.as_str()) {
            return Err(invalid(format!("Missing {}", subject(plan, kind, id))));
        }
    }
    let expected: BTreeSet<_> = expected.iter().map(String::as_str).collect();
    if let Some(id) = found.difference(&expected).next() {
        return Err(invalid(format!("Unexpected {}", subject(plan, kind, id))));
    }
    Ok(())
}

fn check_entries(plan: &Plan, raw: &RawValue) -> Checked<()> {
    let mut found = BTreeMap::new();
    for value in read::<Vec<Raw>>(raw, "entries")? {
        let entry: EntryRecord = record(value.get(), "entry")?;
        let symbol: String = read(&entry.symbol, "entry symbol")?;
        if found.insert(symbol.clone(), entry).is_some() {
            return Err(invalid(format!("Duplicate entry {symbol}")));
        }
    }
    for entry in &plan.contract.entries {
        let Some(actual) = found.remove(&entry.symbol) else {
            return Err(invalid(format!("Missing entry {}", entry.symbol)));
        };
        let context = format!("Entry {}", entry.symbol);
        same_text(&actual.signature, "signature", &entry.signature, &context)?;
        same_text(&actual.mode, "mode", &entry.mode, &context)?;
    }
    if let Some((symbol, _)) = found.first_key_value() {
        return Err(invalid(format!("Unexpected entry {symbol}")));
    }
    Ok(())
}

fn check_accesses(plan: &Plan, raw: &RawValue, guards: &BTreeSet<&str>) -> Checked<()> {
    let mut found = BTreeMap::new();
    for value in read::<Vec<Raw>>(raw, "accesses")? {
        let access: AccessRecord = record(value.get(), "access")?;
        let id: String = read(&access.id, "access id")?;
        if found.insert(id.clone(), access).is_some() {
            return Err(invalid(format!(
                "Duplicate {}",
                subject(plan, "access", &id)
            )));
        }
    }
    for access in &plan.contract.accesses {
        let context = subject(plan, "access", &access.id);
        let Some(actual) = found.remove(&access.id) else {
            return Err(invalid(format!("Missing {context}")));
        };
        same_text(&actual.region, "region", &access.region, &context)?;
        same_text(&actual.kind, "kind", &access.kind, &context)?;
        let listed: Vec<String> = read(&actual.guards, "access guards")?;
        let listed = names(&listed, "guard", plan)?;
        for required in &access.guards {
            if !listed.contains(required.as_str()) {
                return Err(invalid(format!(
                    "The {context} lost required guard {required}"
                )));
            }
        }
        if let Some(unknown) = listed.difference(guards).next() {
            return Err(invalid(format!(
                "The {context} lists unknown guard {unknown}"
            )));
        }
    }
    if let Some((id, _)) = found.first_key_value() {
        return Err(invalid(format!(
            "Unexpected {}",
            subject(plan, "access", id)
        )));
    }
    Ok(())
}
