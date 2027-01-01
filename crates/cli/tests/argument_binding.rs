//! Bind each supplied argument once to its permitted parameter.
//! @spec FR-3, NFR-2
mod semantics;
mod support;
use semantics::{accepts, rejects};

#[test]
fn positional_and_keyword_boundaries_survive_defaults_and_variadics() {
    accepts(
        "fn f(seed: int, /, n: int = 2, *values: int, enabled: bool, limit: int = 5):\n    pass\nfn main():\n    f(1, enabled=True)\n    f(1, 2, 3, 4, limit=8, enabled=False)\n    f(1, enabled=False, n=4)\n",
    );
    accepts("fn f(x: int, *, y: int):\n    pass\nfn main():\n    f(y=2, x=1)\n");
}

#[test]
fn a_bad_supply_names_the_conflicting_argument_or_parameter() {
    for (params, call, word) in [
        ("‹seed›: int, /", "f(«seed»=1)", "seed"),
        ("*, ‹count›: int", "f(«1»)", "count"),
        ("‹size›: int", "«f»()", "size"),
        ("x: int", "f(1, «wrong»=2)", "wrong"),
        ("x: int", "f(‹x›=1, «x»=2)", "x"),
        ("x: int", "f(‹1›, «x»=2)", "x"),
        ("x: int", "f(1, «2»)", "f"),
    ] {
        rejects(
            &format!("fn f({params}):\n    pass\nfn main():\n    {call}\n"),
            "M2024",
            &[word],
        );
    }
}
