//! Value names and initialization distinguish locals from module constants.
//! @spec FR-3, NFR-2
mod semantics;
mod support;
use semantics::{accepts, body, rejects};

#[test]
fn names_are_classified_after_leading_underscores() {
    accepts(
        "_MAX_2 = 4\nfn run(x: int):\n    _lower2 = x\n    __N2 = x\n    _ = _lower2\n    _ = __N2\n    slot: int\n    slot = x\n",
    );
    for name in ["Mixed", "__Mixed", "__", "_42"] {
        rejects(&body(&format!("«{name}» = 1")), "M2005", &[name]);
    }
    rejects("«local» = 1\n", "M2005", &["local"]);
}

#[test]
fn only_the_module_requires_compile_time_storage_without_mutation() {
    accepts("SIZE = 3 + 2\nfn run(x: int):\n    SIZE_HERE = x\n    VALUES = [SIZE_HERE]\n");
    rejects("VALUES = «[1, 2]»\n", "M2006", &["VALUES"]);
    rejects(
        "fn read_value() -> int = 1\nVALUE = «read_value()»\n",
        "M2006",
        &["VALUE"],
    );
    rejects("‹SIZE› = 1\n«SIZE» = 2\n", "M2003", &["SIZE"]);
}
