//! Check marker order after parsing the complete unused signature.
//! @spec FR-1, NFR-2
mod semantics;
mod support;
use report::Source;
use semantics::{Example, FILE, accepts, rejects};

#[test]
fn each_marker_has_one_slot_even_when_the_star_collects_arguments() {
    for params in [
        "a: int, /, *, b: int",
        "a: int, /, *rest: int, b: int",
        "a: int, *rest: int",
    ] {
        accepts(&format!("fn f({params}):\n    pass\n"));
    }
}

#[test]
fn the_later_marker_is_wrong_and_the_earlier_one_explains_why() {
    for params in [
        "a: int, ‹*›, b: int, «/»",
        "a: int, ‹*›xs: int, «/»",
        "a: int, ‹/›, b: int, «/»",
        "a: int, ‹*›, b: int, «*»",
        "‹*›xs: int, «*»ys: int",
        "‹*›, «*»xs: int",
        "‹*›xs: int, «*»",
    ] {
        let marked = format!("fn f({params}, last: int):\n    pass\n");
        let source = Example::new(&marked).source;
        let parsed = syntax::parse(&Source::new(FILE, &source));
        assert!(parsed.diagnostics.is_empty(), "{source}");
        assert!(format!("{:?}", parsed.tree).contains("(Parameter last : int)"));
        assert_eq!(
            parsed
                .tree
                .tokens()
                .map(|token| token.text().to_owned())
                .collect::<String>(),
            source
        );
        let error = rejects(&marked, "M1012", &[]);
        if params.contains("‹*›") && params.contains("«/»") {
            assert_eq!(error["message"], "Place / before *");
        }
    }
}
