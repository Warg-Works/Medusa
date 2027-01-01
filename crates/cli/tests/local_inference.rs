//! Later evidence resolves independent empty lists without masking conflicts.
//! @spec FR-3, NFR-2
mod occurrences;
mod semantics;
mod support;
use occurrences::types;
use semantics::{body, rejects};

#[test]
fn evidence_reaches_back_to_the_original_binding() {
    types(
        &body(
            "«numbers» = []\n«flags» = []\nnumbers.append(1)\nflags.append(True)\nitem = «numbers»[0]\nother = «flags»[0]",
        ),
        &["list[i64]", "list[bool]", "list[i64]", "list[bool]"],
    );
    types(
        &body("«values»: list[u8] = []\nvalues.append(255)\nx = «values»[0]"),
        &["list[u8]", "list[u8]"],
    );
}

#[test]
fn missing_evidence_conflict_and_prior_error_are_distinct() {
    let missing = rejects(
        &body("«values» = []"),
        "M2007",
        &["Cannot infer the element type of values"],
    );
    assert!(!missing["help"].as_array().unwrap().is_empty());
    rejects(
        &body("items = []\nitems.append(‹1›)\nitems.append(«True»)"),
        "M2008",
        &["bool"],
    );
    rejects(
        &body("items = []\nitems.append(«missing»)"),
        "M2002",
        &["missing"],
    );
}
