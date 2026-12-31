//! A type atom permits one list of arguments before optional suffixes.
//! @spec FR-1, NFR-2
mod support;
mod type_errors;
use support::{expression, outline};
use type_errors::invalid;

#[test]
fn only_a_name_can_take_arguments_and_only_once() {
    for ty in [
        "list[int]«[»3]",
        "int?«[»3]",
        "a[«]»",
        "(int)«.»x",
        "(A)«[»T]",
        "A[T]«.»B",
        "dyn «dyn» T",
        "dyn «fn»() -> int",
        "dyn «(»T)",
        "dyn A[B]«[»C]",
    ] {
        invalid(ty);
    }
}

#[test]
fn paths_shapes_and_unresolved_arguments_are_still_possible() {
    for ty in [
        "pkg.Name[T,]???",
        "dyn pkg.Name[T]?",
        "(A | B)?",
        "fn(A) -> B | C",
        "array[int, N + 1]",
        "tensor[f32, (rows: N, ?)]",
        "G[a[0]]",
        "G[write (T)]",
        "list[int??]",
    ] {
        outline(&format!("alias A = {ty}\n"));
    }
    assert_eq!(expression("a[]"), "(Chain a (Brackets [ ]))");
    assert_eq!(
        expression("a[0][1]"),
        "(Chain a (Brackets [ 0 ]) (Brackets [ 1 ]))"
    );
    assert_eq!(
        expression("a[b + c]"),
        "(Chain a (Brackets [ (Binary b + c) ]))"
    );
}
