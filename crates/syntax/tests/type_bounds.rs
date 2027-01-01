//! Addition in an expression stays distinct from a bound on a type.
//! @spec FR-1, NFR-2
mod support;
mod type_errors;
use support::{expression, outline};
use type_errors::invalid;

#[test]
fn an_ordinary_type_cannot_add_another() {
    assert_eq!(invalid("B «+» C"), "Expected the end of the type, found +");
    for ty in ["(B) «+» C", "B | C «+» D", "fn() -> B «+» C", "B[T] «+» C"] {
        invalid(ty);
    }
}

#[test]
fn a_bound_is_allowed_in_a_constraint_on_dyn_or_after_a_grouped_callable() {
    outline("fn f[T: A + B](x: T) -> T = x\n");
    outline("alias A = dyn Draw + pkg.Send[T] + Sync\n");
    outline("alias A = (fn(int) -> int) + Send\n");
    assert_eq!(
        outline("alias A = fn() -> dyn Draw + Send\n"),
        "(Alias alias A = (FunctionType fn (Parameters ( )) -> (Binary (DynType dyn Draw) + Send)))"
    );
    assert_eq!(expression("a + b"), "(Binary a + b)");
}
