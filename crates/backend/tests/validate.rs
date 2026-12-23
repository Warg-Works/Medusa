//! Metadata that differ from the contract or are damaged are rejected.
//! @spec FR-35 (ABI02), NFR-2

use backend::validate;
use plan::{Plan, Profile, thin};
use report::Diagnostic;
use serde_json::{Value, json};

/// The header of an object file for x86-64. The validator reads no further.
fn object() -> Vec<u8> {
    let mut header = vec![0u8; 64];
    header[..7].copy_from_slice(&[0x7f, b'E', b'L', b'F', 2, 1, 1]); // 64 bit, little endian
    header[16] = 1; // relocatable
    header[18] = 62; // x86-64
    header[20] = 1;
    header[52] = 64;
    header
}

/// The plan of the thin program with a second guard that its access does not need.
fn plan() -> Plan {
    let mut plan = thin(1, Profile::Dev);
    plan.contract.guards.push("pick#0/g1".to_string());
    let place = plan::Place {
        file: "thin.dusa".to_string(),
        line: 1,
        column: 9,
        text: "values".to_string(),
    };
    plan.places.insert("pick#0/g1".to_string(), place);
    plan
}

fn metadata() -> Value {
    json!({
        "schema": 1, "kind": "object", "triple": "x86_64-unknown-linux-gnu", "llvm": "23.1.8",
        "entries": [{"symbol": "main", "signature": "(i32, ptr) -> i32", "mode": "standard"}],
        "capabilities": ["x86-64-v2"],
        "guards": ["pick#0/g0", "pick#0/g1"],
        "accesses": [{"id": "pick#0/a0", "region": "values[]", "kind": "read",
                      "guards": ["pick#0/g0"]}],
        "bindings": []
    })
}

fn rejected(artifact: &[u8], metadata: &[u8], what: &str) -> Diagnostic {
    let Err(diagnostic) = validate(&plan(), artifact, metadata) else {
        panic!("accepted {what}");
    };
    assert_eq!(diagnostic.code, "M6002", "{what}: {}", diagnostic.text());
    diagnostic
}

/// Applies the change and expects a message that names each of `named`.
fn rejects(what: &str, change: impl FnOnce(&mut Value), named: &[&str]) {
    let mut wrong = metadata();
    change(&mut wrong);
    let text = rejected(&object(), wrong.to_string().as_bytes(), what).text();
    for name in named {
        assert!(text.contains(name), "{what}: no {name} in {text}");
    }
}

fn accepts(what: &str, change: impl FnOnce(&mut Value)) {
    let mut changed = metadata();
    change(&mut changed);
    if let Err(diagnostic) = validate(&plan(), &object(), changed.to_string().as_bytes()) {
        panic!("{what}: {}", diagnostic.text());
    }
}

#[test]
fn accepts_what_was_planned() {
    accepts("the planned metadata", |_| ());
    accepts("another order", |m| {
        m["guards"] = json!(["pick#0/g1", "pick#0/g0"]);
    });
    accepts("more guards for an access than planned", |m| {
        m["accesses"][0]["guards"] = json!(["pick#0/g1", "pick#0/g0"]);
    });
}

#[test]
fn rejects_another_set_of_guards() {
    rejects(
        "a dropped guard",
        |m| {
            m["guards"] = json!(["pick#0/g1"]);
            m["accesses"][0]["guards"] = json!([]);
        },
        &["pick#0/g0", "thin.dusa:2:12"],
    );
    rejects(
        "a dropped guard that no access needs",
        |m| m["guards"] = json!(["pick#0/g0"]),
        &["pick#0/g1", "thin.dusa:1:9"],
    );
    rejects(
        "a dropped guard that an access still names",
        |m| m["guards"] = json!(["pick#0/g1"]),
        &["pick#0/g0", "thin.dusa:2:12"],
    );
    rejects(
        "an unplanned guard",
        |m| m["guards"] = json!(["pick#0/g0", "pick#0/g1", "pick#0/g9"]),
        &["pick#0/g9"],
    );
}

#[test]
fn rejects_another_access() {
    rejects(
        "an access that lost its guard",
        |m| m["accesses"][0]["guards"] = json!([]),
        &["pick#0/a0", "pick#0/g0", "thin.dusa:2:12"],
    );
    rejects(
        "an access with another guard in place of its own",
        |m| m["accesses"][0]["guards"] = json!(["pick#0/g1"]),
        &["pick#0/a0", "pick#0/g0", "thin.dusa:2:12"],
    );
    rejects(
        "a missing access",
        |m| m["accesses"] = json!([]),
        &["pick#0/a0", "thin.dusa:2:12"],
    );
    rejects(
        "an unplanned access",
        |m| {
            let mut other = m["accesses"][0].clone();
            other["id"] = json!("pick#0/a7");
            m["accesses"].as_array_mut().unwrap().push(other);
        },
        &["pick#0/a7"],
    );
    rejects(
        "another kind",
        |m| m["accesses"][0]["kind"] = json!("write"),
        &["pick#0/a0", "read", "write", "thin.dusa:2:12"],
    );
    rejects(
        "another region",
        |m| m["accesses"][0]["region"] = json!("index"),
        &["pick#0/a0", "values[]", "index", "thin.dusa:2:12"],
    );
    // Whichever of the two a reader takes, the other one would go unseen.
    rejects(
        "one access twice, once without its guard",
        |m| {
            let mut other = m["accesses"][0].clone();
            other["guards"] = json!([]);
            m["accesses"].as_array_mut().unwrap().push(other);
        },
        &["pick#0/a0"],
    );
    rejects(
        "one access twice, first without its guard",
        |m| {
            let mut other = m["accesses"][0].clone();
            other["guards"] = json!([]);
            m["accesses"].as_array_mut().unwrap().insert(0, other);
        },
        &["pick#0/a0"],
    );
}

#[test]
fn rejects_another_entry() {
    rejects("no entry", |m| m["entries"] = json!([]), &["main"]);
    rejects(
        "an unplanned entry",
        |m| {
            let mut other = m["entries"][0].clone();
            other["symbol"] = json!("helper");
            m["entries"].as_array_mut().unwrap().push(other);
        },
        &["helper"],
    );
    rejects(
        "another signature",
        |m| m["entries"][0]["signature"] = json!("(i32, ptr) -> i64"),
        &["main", "(i32, ptr) -> i32", "(i32, ptr) -> i64"],
    );
    rejects(
        "another mode",
        |m| m["entries"][0]["mode"] = json!("fast"),
        &["main", "standard", "fast"],
    );
}

#[test]
fn rejects_another_target() {
    rejects(
        "an unplanned capability",
        |m| m["capabilities"] = json!(["x86-64-v2", "avx512f"]),
        &["avx512f"],
    );
    rejects(
        "a missing capability",
        |m| m["capabilities"] = json!([]),
        &["x86-64-v2"],
    );
    rejects(
        "another triple",
        |m| m["triple"] = json!("aarch64-unknown-linux-gnu"),
        &["x86_64-unknown-linux-gnu", "aarch64-unknown-linux-gnu"],
    );
    rejects(
        "another kind of artifact",
        |m| m["kind"] = json!("ptx"),
        &["kind", "ptx"],
    );
    rejects(
        "a binding",
        |m| {
            m["bindings"] =
                json!([{"slot": 0, "name": "x", "type": "f32", "rank": 1, "access": "write"}]);
        },
        &["bindings"],
    );
}

#[test]
fn rejects_another_schema() {
    rejects(
        "a later schema",
        |m| m["schema"] = json!(2),
        &["schema", "2"],
    );
}

#[test]
fn rejects_a_missing_field_or_one_of_another_type() {
    let fields: Vec<String> = metadata().as_object().unwrap().keys().cloned().collect();
    assert_eq!(fields.len(), 9);
    for field in &fields {
        rejects(
            &format!("no {field}"),
            |m| drop(m.as_object_mut().unwrap().remove(field)),
            &[field],
        );
        rejects(
            &format!("{field} as an object"),
            |m| m[field] = json!({}),
            &[field],
        );
    }
    for (list, field) in [
        ("entries", "symbol"),
        ("entries", "signature"),
        ("entries", "mode"),
        ("accesses", "id"),
        ("accesses", "region"),
        ("accesses", "kind"),
        ("accesses", "guards"),
    ] {
        rejects(
            &format!("no {field} in {list}"),
            |m| drop(m[list][0].as_object_mut().unwrap().remove(field)),
            &[field],
        );
        rejects(
            &format!("{field} in {list} as a number"),
            |m| m[list][0][field] = json!(7),
            &[field],
        );
    }
    rejects("a number as guard", |m| m["guards"][0] = json!(0), &[]);
}

#[test]
fn rejects_damaged_metadata() {
    let good = metadata().to_string();
    let mut not_text = good.clone().into_bytes();
    not_text[2] = 0xff;
    for (what, bytes) in [
        ("nothing", &b""[..]),
        ("half of the metadata", &good.as_bytes()[..good.len() / 2]),
        ("text that is not UTF-8", &not_text),
        ("a list", b"[]"),
        ("two objects", format!("{good}{good}").as_bytes()),
    ] {
        rejected(&object(), bytes, what);
    }
}

#[test]
fn rejects_an_artifact_that_is_no_object_file() {
    let good = metadata().to_string();
    let mut machine = object();
    machine[18] = 183; // aarch64
    let mut program = object();
    program[16] = 2;
    for (what, artifact) in [
        ("no artifact", Vec::new()),
        ("a cut off header", object()[..19].to_vec()),
        (
            "a text",
            b"; an object would begin with ELF, this text is long enough".to_vec(),
        ),
        ("an object for another processor", machine),
        ("a finished program", program),
    ] {
        rejected(&artifact, good.as_bytes(), what);
    }
}
