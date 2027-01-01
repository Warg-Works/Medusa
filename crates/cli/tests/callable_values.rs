//! TYP06 resolves a call through the visible binding before the prelude.
//! @spec FR-3, NFR-2
mod semantics;
mod support;
use semantics::{accepts, body, rejects};

#[test]
fn a_local_function_value_can_hide_a_function_or_a_prelude_name() {
    accepts(
        "fn identity(n: int) -> int = n\nfn run() -> int:\n    sum = identity\n    return sum(4)\n",
    );
    accepts("fn run(f: fn(int) -> bool) -> bool = f(1)\n");
    accepts(&body("values = [1, 2]\ntotal = sum(values)"));
}

#[test]
fn typ06_the_non_callable_local_wins() {
    let error = rejects(
        &body("values = [1, 2]\n‹sum› = 0.0\nresult_value = «sum»(values)"),
        "M2021",
        &["Cannot call sum because its type is f64"],
    );
    assert!(error["cause"].as_str().unwrap().contains("prelude"));
    assert!(error["help"].as_array().unwrap().iter().any(|v| {
        v["message"]
            .as_str()
            .unwrap()
            .to_lowercase()
            .contains("renam")
    }));
    rejects("fn run(‹f›: int):\n    «f»()\n", "M2021", &["f"]);
}
