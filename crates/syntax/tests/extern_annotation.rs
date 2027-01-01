//! Context distinguishes a type named extern from an ABI on a callable.
//! @spec FR-1, NFR-2
mod support;
mod type_errors;
use support::{outline, parsed, statement};

#[test]
fn extern_ends_before_an_initializer_or_delimiter() {
    assert_eq!(statement("x: extern = value"), "(Field x : extern = value)");
    assert_eq!(
        outline("fn take(x: extern) -> extern = x\n"),
        "(Function fn take (Parameters ( (Parameter x : extern) )) -> extern = x)"
    );
    assert_eq!(outline("X: extern = 1\n"), "(Constant X : extern = 1)");
}

#[test]
fn both_forms_in_one_declaration_keep_all_their_tokens() {
    let source = "extern \"C\" fn call(f: extern \"C\" fn(i32) -> i32, x: extern) -> extern\n";
    assert_eq!(
        outline(source),
        "(Function extern \"C\" fn call (Parameters ( (Parameter f : \
        (FunctionType extern \"C\" fn (Parameters ( i32 )) -> i32)) , (Parameter x : extern) )) -> extern)"
    );
    let tree = parsed(source).tree;
    assert_eq!(
        tree.tokens()
            .map(|token| token.text().to_owned())
            .collect::<String>(),
        source
    );
}

#[test]
fn only_an_abi_string_introduces_a_foreign_signature() {
    // Parsing precedes the check that module values use constant names.
    assert_eq!(
        outline("extern: extern = value\n"),
        "(Constant extern : extern = value)"
    );
    assert_eq!(
        outline("alias T = extern.Name[extern]?\n"),
        "(Alias alias T = (Chain extern (Member . Name) (Brackets [ extern ]) ?))"
    );
    assert_eq!(statement("x: extern = \"C\""), "(Field x : extern = \"C\")");
}

#[test]
fn a_foreign_callable_can_be_an_argument_beside_a_type_named_extern() {
    let ty = outline("alias Pair = tuple[extern, extern \"C\" fn(extern) -> extern]\n");
    assert_eq!(
        ty,
        "(Alias alias Pair = (Chain tuple (Brackets [ extern , \
        (FunctionType extern \"C\" fn (Parameters ( extern )) -> extern) ])))"
    );
    assert_eq!(
        statement("x: extern \"C\" fn() -> extern = foreign"),
        "(Field x : (FunctionType extern \"C\" fn (Parameters ( )) -> extern) = foreign)"
    );
}

#[test]
fn an_abi_belongs_to_a_function_type_and_cannot_be_combined_with_access() {
    for ty in [
        "extern «fn»(int) -> int",
        "extern \"C\" «int»",
        "extern \"C\" «read» fn(int) -> int",
        "extern \"C\" «extern» \"C\" fn(int) -> int",
    ] {
        type_errors::invalid(ty);
    }
}
