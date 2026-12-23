//! Every declaration and every type of the grammar has its node.
//! @spec FR-1

mod support;

use support::{outline, problems, samples};
use syntax::parse;

fn check(cases: &[(&str, &str)]) {
    for (text, expected) in cases {
        assert_eq!(outline(text), *expected, "{text}");
    }
}

/// The outline of a type.
fn type_(text: &str) -> String {
    let outline = outline(&format!("alias A = {text}\n"));
    let outline = outline.strip_prefix("(Alias alias A = ").unwrap();
    outline.strip_suffix(')').unwrap().to_string()
}

#[test]
fn every_sample_of_the_specification_parses() {
    let samples = samples();
    assert!(samples.len() > 50, "only {} samples found", samples.len());
    for (name, text) in samples {
        let parsed = parse(&report::Source::new(name, text));
        let messages: Vec<String> = parsed.diagnostics.iter().map(|d| d.text()).collect();
        assert!(messages.is_empty(), "{}", messages.join("\n"));
    }
}

#[test]
fn imports_and_constants() {
    check(&[
        ("import std.math\n", "(Import import (Path std . math))"),
        (
            "import std.math as m\n",
            "(Import import (Path std . math) as m)",
        ),
        (
            "from std.ml import A, B\n",
            "(Import from (Path std . ml) import A , B)",
        ),
        ("LIMIT = 3\n", "(Constant LIMIT = 3)"),
        (
            "public LIMIT : int = 3\n",
            "(Constant (Modifier public) LIMIT : int = 3)",
        ),
    ]);
}

#[test]
fn functions() {
    check(&[
        (
            "fn main():\n    pass\n",
            "(Function fn main (Parameters ( )) (Suite : (Pass pass)))",
        ),
        (
            "fn main(target=gpu):\n    pass\n",
            "(Function fn main (Parameters ( target = gpu )) (Suite : (Pass pass)))",
        ),
        (
            "public async fn f[N: int = 2, *Ts](a: int, /, write b: T = 1, *, *c: *Ts, *d: U,) -> int? = a\n",
            "(Function (Modifier public) async fn f \
             (Generics [ (Generic N : int = 2) , (Generic * Ts) ]) \
             (Parameters ( (Parameter a : int) , (Parameter /) , (Parameter write b : T = 1) , \
             (Parameter *) , (Parameter * c : (Pack * Ts)) , (Parameter * d : U) , )) \
             -> (Chain int ?) = a)",
        ),
        (
            "fn read(read: int, copy c: T):\n    pass\n",
            "(Function fn read (Parameters ( (Parameter read : int) , (Parameter copy c : T) )) \
             (Suite : (Pass pass)))",
        ),
        (
            "fn to(a: int):\n    pass\n",
            "(Function fn to (Parameters ( (Parameter a : int) )) (Suite : (Pass pass)))",
        ),
        (
            "extern \"C\" fn puts(text: ptr[u8]) -> i32\n",
            "(Function extern \"C\" fn puts (Parameters ( (Parameter text : \
             (Chain ptr (Brackets [ u8 ]))) )) -> i32)",
        ),
        (
            "extern \"C\" fn one() -> i32:\n    return 1\n",
            "(Function extern \"C\" fn one (Parameters ( )) -> i32 (Suite : (Return return 1)))",
        ),
        (
            "fn vertex(@location(0) at: vec2) = at\n",
            "(Function fn vertex (Parameters ( (Parameter (Attribute @ (Path location) \
             (Arguments ( 0 ))) at : vec2) )) = at)",
        ),
    ]);
}

#[test]
fn contracts_stand_behind_a_signature_or_on_their_own_lines() {
    let expected = "(Function fn f (Parameters ( )) -> T \
         (Contract where return borrows (Path a) , (Path b . c)) \
         (Contract where effects none) \
         (Contract where (Path x) borrows (Path y)) \
         (Contract where (Comparison N > 0)) (Suite : (Pass pass)))";
    let same_line = "fn f() -> T where return borrows a, b.c where effects none where x borrows y \
                     where N > 0:\n    pass\n";
    assert_eq!(outline(same_line), expected);
    assert_eq!(outline(&same_line.replace(" where", "\nwhere")), expected);
}

#[test]
fn attributes_documentation_and_groups() {
    check(&[
        (
            "$[ Text ]$\n@test\n@inline(always)\npublic fn f() = 1\n",
            "(Function $[ Text ]$ (Attribute @ (Path test)) \
             (Attribute @ (Path inline) (Arguments ( always ))) (Modifier public) \
             fn f (Parameters ( )) = 1)",
        ),
        (
            "public:\n    fn f() = 1\n    LIMIT = 2\n",
            "(Group public (Suite : (Function fn f (Parameters ( )) = 1) (Constant LIMIT = 2)))",
        ),
    ]);
}

#[test]
fn types_and_refinements() {
    check(&[
        (
            "alias Row[T] = list[T]\n",
            "(Alias alias Row (Generics [ (Generic T) ]) = (Chain list (Brackets [ T ])))",
        ),
        ("type Id = u32\n", "(Type type Id = u32)"),
        (
            "type Grade: f64:\n    where 0.0 <= value <= 100.0\n    and value != 3.0\n",
            "(Type type Grade : f64 (Suite : (Predicate where (Comparison 0.0 <= value <= 100.0) \
             and (Comparison value != 3.0))))",
        ),
        (
            "enum Color as u8:\n    Red = 1\n    $[ Grass ]$\n    Green\n    Mix(a: int, b: int)\n",
            "(Enum enum Color as u8 (Suite : (Variant Red = 1) (Variant $[ Grass ]$ Green) \
             (Variant Mix (Parameters ( (Parameter a : int) , (Parameter b : int) )))))",
        ),
    ]);
}

#[test]
fn records_components_and_traits() {
    check(&[
        (
            "record P[T] inherit A, B[T]:\n    x: T = 0\n    step: int\n    where x > 1\n    include C\n",
            "(Record record P (Generics [ (Generic T) ]) inherit A , (Chain B (Brackets [ T ])) \
             (Suite : (Field x : T = 0) (Field step : int) (Predicate where (Comparison x > 1)) \
             (Include include (Path C))))",
        ),
        (
            "component C implements D:\n    a: int\n    public:\n        write fn add(x: int):\n            pass\n        static fn make() -> C = C()\n    private b: int\n",
            "(Component component C implements D (Suite : (Field a : int) \
             (Group public (Suite : \
             (Function (Modifier write) fn add (Parameters ( (Parameter x : int) )) (Suite : (Pass pass))) \
             (Function (Modifier static) fn make (Parameters ( )) -> C = (Chain C (Arguments ( )))))) \
             (Field (Modifier private) b : int)))",
        ),
        (
            "trait T requires U:\n    type Item: V\n    fn next() -> int\n    fn all() -> int\n    where effects none\n",
            "(Trait trait T requires U (Suite : (Type type Item : V) \
             (Function fn next (Parameters ( )) -> int) \
             (Function fn all (Parameters ( )) -> int (Contract where effects none))))",
        ),
        (
            "impl[T] Show for list[T] where T is Show:\n    Item = T\n    override fn show() = 1\n",
            "(Impl impl (Generics [ (Generic T) ]) Show for (Chain list (Brackets [ T ])) \
             (Predicate where (Comparison T is Show)) (Suite : (Binding Item = T) \
             (Function (Modifier override) fn show (Parameters ( )) = 1)))",
        ),
        (
            "component C:\n    Show:\n        fn show() = 1\n    use a.b\n    rename a.b as c\n    delegate d to e\n    delegate f as g\n    pass\n",
            "(Component component C (Suite : (Group Show (Suite : \
             (Function fn show (Parameters ( )) = 1))) (Use use (Path a . b)) \
             (Rename rename (Path a . b) as c) (Delegate delegate (Path d) to e) \
             (Delegate delegate (Path f) as g) (Pass pass)))",
        ),
    ]);
}

#[test]
fn a_contextual_word_can_name_a_field() {
    let words = [
        "read", "write", "owned", "step", "type", "include", "rename", "static", "target",
        "public", "effects", "override", "on", "grid",
    ];
    for word in words {
        assert_eq!(
            outline(&format!("record R:\n    {word}: int\n")),
            format!("(Record record R (Suite : (Field {word} : int)))")
        );
    }
}

#[test]
fn type_expressions() {
    for (text, expected) in [
        ("a.B", "(Chain a (Member . B))"),
        ("int | str | None_", "(Binary int | str | None_)"),
        ("dyn Draw + Send", "(Binary (DynType dyn Draw) + Send)"),
        (
            "(dyn Draw + Send)?",
            "(Chain (Paren ( (Binary (DynType dyn Draw) + Send) )) ?)",
        ),
        ("int??", "(Chain int ??)"),
        ("int???", "(Chain int ?? ?)"),
        ("shared[Node]", "(Chain shared (Brackets [ Node ]))"),
        ("weak[Node]?", "(Chain weak (Brackets [ Node ]) ?)"),
        (
            "fn() -> int?",
            "(FunctionType fn (Parameters ( )) -> (Chain int ?))",
        ),
        (
            "(fn(write T, copy U, *Ts) -> int)?",
            "(Chain (Paren ( (FunctionType fn (Parameters ( (Parameter write T) , \
             (Parameter copy U) , (Pack * Ts) )) -> int) )) ?)",
        ),
        (
            "owned fn(T) -> fn(U) -> V",
            "(FunctionType owned fn (Parameters ( T )) -> \
             (FunctionType fn (Parameters ( U )) -> V))",
        ),
        (
            "extern \"C\" fn(i32) -> i32",
            "(FunctionType extern \"C\" fn (Parameters ( i32 )) -> i32)",
        ),
        (
            "tensor[f32, (rows: N, ?), device=cpu]",
            "(Chain tensor (Brackets [ f32 , (Tuple ( (Dimension rows : N) , ? )) , \
             (Argument device = cpu) ]))",
        ),
        (
            "array[int, N * 2 + 1]",
            "(Chain array (Brackets [ int , (Binary (Binary N * 2) + 1) ]))",
        ),
    ] {
        assert_eq!(type_(text), expected, "{text}");
    }
}

#[test]
fn the_four_spacings_of_an_annotation_are_one() {
    let expected = "(Record record R (Suite : (Field id : u32)))";
    for field in ["id:u32", "id :u32", "id: u32", "id : u32"] {
        assert_eq!(outline(&format!("record R:\n    {field}\n")), expected);
    }
}

#[test]
fn a_reserved_word_is_no_name() {
    assert_eq!(problems("fn match():\n    pass\n"), ["M1017 1:4-1:9"]);
    assert_eq!(problems("record use:\n    a: int\n"), ["M1017 1:8-1:11"]);
    assert_eq!(problems("fn f(in: int):\n    pass\n"), ["M1017 1:6-1:8"]);
    assert_eq!(problems("import a.loop\n"), ["M1017 1:10-1:14"]);
    // Only a function can be named `to`.
    assert_eq!(problems("record R:\n    to: int\n"), ["M1017 2:5-2:7"]);
}
