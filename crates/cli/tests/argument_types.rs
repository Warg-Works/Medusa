//! Matched parameters supply context even for variadic elements.
//! @spec FR-3, NFR-2
mod semantics;
mod support;
use semantics::{accepts, rejects};

#[test]
fn arguments_use_the_selected_parameter_instead_of_their_source_index() {
    accepts(
        "fn f(x: u8, *more: u8, flag: bool):\n    pass\nfn main():\n    f(255, 0, 1, flag=False)\n",
    );
    accepts("fn f(x: char, y: f32) -> char = x\nfn main():\n    a = f(y=0.1, x='z')\n");
    for (params, args) in [
        ("‹x›: int", "«True»"),
        ("a: int, *, ‹x›: int", "1, x=«True»"),
        ("*‹x›: int", "1, 2, «True»"),
    ] {
        let result = rejects(
            &format!("fn f({params}):\n    pass\nfn main():\n    f({args})\n"),
            "M2025",
            &["int", "bool"],
        );
        assert!(
            result["related"][0]["label"]
                .as_str()
                .unwrap()
                .contains("int")
        );
    }
}

#[test]
fn a_body_error_does_not_change_the_declared_result() {
    rejects(
        "fn bad() -> bool = «missing»\nfn use_result() -> bool = bad()\n",
        "M2002",
        &["missing"],
    );
    rejects(
        "fn f(‹n›: i8):\n    pass\nfn main():\n    f(«i64(1)»)\n",
        "M2025",
        &["i8", "i64"],
    );
}
