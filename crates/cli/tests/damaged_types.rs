//! M26.13.3: a damaged or undeclared type gives one message, also through another name.
//! @spec FR-3, NFR-2
mod every;
mod findings;
mod semantics;
mod support;
use every::Cases;
use findings::{at, report};

/// Only the messages of the parser.
fn only_the_syntax(cases: &mut Cases, source: &str) {
    cases.case(source, || {
        let found = report(source, 1);
        assert!(found[0].code().starts_with("M1"), "{}", found[0].words());
    });
}

#[test]
fn a_damaged_result() {
    let mut cases = Cases::default();
    for source in [
        "fn g(a: int) -> :\n    return 1\nfn h():\n    x: str = g(1)\n",
        "component C:\n    n: int\n    fn get() -> :\n        return 1\nfn h(c: C):\n    x: str = c.get()\n",
        "trait T:\n    fn go() -> :\nfn h(t: dyn T):\n    x: str = t.go()\n",
    ] {
        only_the_syntax(&mut cases, source);
    }
    cases.finish();
}

#[test]
fn a_damaged_alias_distinct_type_enum_or_refinement() {
    let mut cases = Cases::default();
    let uses = "fn f(a: A):\n    x: int = a\n    _ = A(1)\n";
    for declaration in ["alias A =\n", "type A =\n"] {
        only_the_syntax(&mut cases, &format!("{declaration}{uses}"));
    }
    only_the_syntax(
        &mut cases,
        "enum A as :\n    One\nfn f(a: A):\n    x: str = a\n    _ = A.One\n",
    );
    only_the_syntax(
        &mut cases,
        &format!("type A: :\n    where value > 0\n{uses}"),
    );
    cases.finish();
}

/// The declaration of `Q` from `Missing`, directly or over another alias.
const ALIASES: [&str; 2] = [
    "alias Q = «Missing»\n",
    "alias P = «Missing»\nalias Q = P\n",
];

/// Uses of `Q`, which get no message of their own.
const USES: [&str; 12] = [
    "record E inherit Q:\n    b: int\nfn f(e: E):\n    _ = e.a\n",
    "component C implements Q:\n    n: int\nfn f(c: C):\n    _ = c.n\n",
    "record E:\n    a: Q\nfn f(e: E):\n    x: int = e.a\n",
    "fn f(a: Q):\n    _ = [] == a\n",
    "fn f(a: Q):\n    _ = a == []\n",
    "fn f(a: Q):\n    _ = [a, 1]\n",
    "fn f(a: Q):\n    _ = a + 1\n",
    "fn f(a: Q):\n    _ = a()\n",
    "fn f(a: list[Q]):\n    x: int = a[0]\n",
    "type D = Q\nfn f(d: D):\n    x: int = d\n",
    "type N: Q:\n    where True\nfn f(n: N):\n    x: int = n\n",
    "fn f(a: Q):\n    x: str = a\n",
];

#[test]
fn an_alias_of_an_undeclared_type_gives_one_message() {
    let mut cases = Cases::default();
    for alias in ALIASES {
        for using in USES {
            let source = format!("{alias}{using}");
            cases.case(&source, || {
                at(&source, &["M2002"]);
            });
        }
    }
    cases.finish();
}

#[test]
fn an_unrelated_error_is_still_reported() {
    let mut cases = Cases::default();
    for alias in ALIASES {
        let source = format!("{alias}fn f(a: Q):\n    _ = a + 1\n    «s»: str = 1\n");
        cases.case(&source, || {
            at(&source, &["M2002", "M2030"]);
        });
    }
    let damaged = "alias A =\nfn f(a: A):\n    x: int = a\n    s: str = 1\n";
    cases.case(damaged, || {
        let found = report(damaged, 2);
        assert!(found[0].code().starts_with("M1"), "{}", found[0].words());
        assert_eq!(found[1].code(), "M2030", "{}", found[1].words());
    });
    cases.finish();
}
