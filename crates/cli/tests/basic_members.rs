//! Track selected fields, slice copies, element types and elementary built-ins.
//! @spec FR-3, NFR-2
mod occurrences;
mod semantics;
mod support;
use occurrences::types;
use semantics::{accepts, body, rejects};

#[test]
fn the_receiver_and_signature_determine_result_types() {
    types(
        "record Walk:\n    step: int\n\nfn run(xs: list[u8]):\n    «walk» = Walk(step=3)\n    «value» = walk.step\n    «element» = xs[0]\n    «part» = xs[to step -1]\n    «copied» = part.copy()\n    «count» = len(copied)\n    print(count + value)\n",
        &["Walk", "i64", "u8", "slice[u8]", "list[u8]", "i64"],
    );
    accepts(&body("x = shared [1, 2]\nprint(len([1, 2]))"));
    types(
        &body("«text» = 'a'\n«letter»: char = 'a'\n«count» = byte_len(text)"),
        &["str", "char", "i64"],
    );
}

#[test]
fn an_unknown_member_does_not_get_an_invented_type() {
    rejects(
        "record Walk:\n    step: int\nfn read(w: Walk) -> int = w.«speed»\n",
        "M2009",
        &["Walk", "speed"],
    );
    rejects(&body("x = «missing».step"), "M2002", &["missing"]);
    rejects(&body("‹len› = 5\nx = «len»([1])"), "M2021", &["len"]);
}
