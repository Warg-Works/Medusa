//! Every statement and every pattern of the grammar has its node.
//! @spec FR-1

mod support;

use support::{problems_inside, statement};

fn check(cases: &[(&str, &str)]) {
    for (text, outline) in cases {
        assert_eq!(statement(text), *outline, "{text}");
    }
}

#[test]
fn simple_statements() {
    check(&[
        ("pass", "(Pass pass)"),
        ("continue", "(Continue continue)"),
        ("discard", "(Discard discard)"),
        ("break", "(Break break)"),
        ("break a", "(Break break a)"),
        ("return", "(Return return)"),
        (
            "return a if b else c",
            "(Return return (Conditional a if b else c))",
        ),
        ("defer f()", "(Defer defer (Chain f (Arguments ( ))))"),
        ("f()", "(Expression (Chain f (Arguments ( ))))"),
        ("a", "(Expression a)"),
        ("a == b", "(Expression (Comparison a == b))"),
    ]);
}

#[test]
fn assignments() {
    check(&[
        ("a = 1", "(Assignment a = 1)"),
        ("_ = 1", "(Assignment _ = 1)"),
        (
            "a.b[0].c = 1",
            "(Assignment (Chain a (Member . b) (Brackets [ 0 ]) (Member . c)) = 1)",
        ),
        ("a[] = 1", "(Assignment (Chain a (Brackets [ ])) = 1)"),
        ("a, b = b, a", "(Assignment a , b = b , a)"),
        ("a, (b, _) = c", "(Assignment a , (Tuple ( b , _ )) = c)"),
        (
            "Point(x=a, y) = p",
            "(Assignment (Chain Point (Arguments ( (Argument x = a) , y ))) = p)",
        ),
        ("a: int = 1", "(Field a : int = 1)"),
        ("a: int", "(Field a : int)"),
        ("step = a", "(Assignment step = a)"),
    ]);
    for operator in [
        "+=", "-=", "*=", "/=", "//=", "%=", "@=", "**=", "&=", "|=", "^=", "<<=", ">>=",
    ] {
        assert_eq!(
            statement(&format!("a.b{operator}c")),
            format!("(Assignment (Chain a (Member . b)) {operator} c)")
        );
    }
}

#[test]
fn only_a_place_can_be_assigned_to() {
    for (text, expected) in [
        ("1 = a", "M1016 2:5-2:6"),
        ("f().x = a", "M1016 2:5-2:10"),
        ("a?.b = c", "M1016 2:5-2:9"),
        ("a + b = c", "M1016 2:5-2:10"),
        ("a, 1 = c", "M1016 2:8-2:9"),
        ("(a, b) += c", "M1016 2:5-2:11"),
        ("f(a) += c", "M1016 2:5-2:9"),
        // A tuple of one value needs parentheses.
        ("a = 1,", "M1012 2:11-2:11"),
        ("return a, b", "M1012 2:13-2:14"),
        ("a, b", "M1012 2:9-2:9"),
        ("a = b = c", "M1012 2:11-2:12"),
    ] {
        assert_eq!(problems_inside(text), [expected], "{text}");
    }
}

#[test]
fn the_range_word_is_no_variable() {
    assert_eq!(problems_inside("step = to"), ["M1012 2:12-2:14"]);
    assert_eq!(problems_inside("to = 1"), ["M1012 2:5-2:7"]);
}

#[test]
fn conditions_and_loops() {
    check(&[
        (
            "if a:\n    pass\nelif b:\n    pass\nelif c:\n    pass\nelse:\n    pass",
            "(If if a (Suite : (Pass pass)) (ElseIf elif b (Suite : (Pass pass))) \
             (ElseIf elif c (Suite : (Pass pass))) (Else else (Suite : (Pass pass))))",
        ),
        ("loop:\n    break", "(Loop loop (Suite : (Break break)))"),
        (
            "while a < b:\n    pass",
            "(While while (Comparison a < b) (Suite : (Pass pass)))",
        ),
        (
            "for (i, x) in 0 to 3:\n    pass",
            "(For for (Tuple ( i , x )) in (Range 0 to 3) (Suite : (Pass pass)))",
        ),
        (
            "parallel for i in a on gpu[0] reduce(total, add, 0):\n    pass",
            "(For parallel for i in a on (Chain (Path gpu) (Brackets [ 0 ])) \
             (Reduction reduce ( total , (Path add) , 0 )) (Suite : (Pass pass)))",
        ),
    ]);
}

#[test]
fn scopes() {
    check(&[
        ("unsafe:\n    pass", "(Scope unsafe (Suite : (Pass pass)))"),
        (
            "task_group:\n    pass",
            "(Scope task_group (Suite : (Pass pass)))",
        ),
        (
            "parallel:\n    pass",
            "(Scope parallel (Suite : (Pass pass)))",
        ),
        (
            "checked borrow:\n    pass",
            "(Scope checked borrow (Suite : (Pass pass)))",
        ),
        (
            "on gpu:\n    pass",
            "(Scope on (Path gpu) (Suite : (Pass pass)))",
        ),
        (
            "with open(a) as b:\n    pass",
            "(Scope with (Chain open (Arguments ( a ))) as b (Suite : (Pass pass)))",
        ),
        (
            "async with a as b:\n    pass",
            "(Scope async with a as b (Suite : (Pass pass)))",
        ),
    ]);
}

#[test]
fn matches_and_their_patterns() {
    assert_eq!(
        statement(
            "match a:\n    case Some(x) if x > 1:\n        pass\n    case Color.Red | -1 to+ 3 | \"a\":\n        pass\n    case (a, _):\n        pass\n    case P(x=1, y):\n        pass"
        ),
        "(Match match a (Suite : \
         (Arm case (Destructure (Path Some) (Arguments ( x ))) if (Comparison x > 1) (Suite : (Pass pass))) \
         (Arm case (Alternatives (Path Color . Red) | (Range (Prefix - 1) to+ 3) | \"a\") (Suite : (Pass pass))) \
         (Arm case (Tuple ( a , _ )) (Suite : (Pass pass))) \
         (Arm case (Destructure (Path P) (Arguments ( (Argument x = 1) , y ))) (Suite : (Pass pass)))))"
    );
}

#[test]
fn a_block_can_be_a_value() {
    check(&[
        (
            "a = loop:\n    break 1",
            "(Assignment a = (Loop loop (Suite : (Break break 1))))",
        ),
        (
            "a: int = match b:\n    case 1 if c => 2\n    case _ => x => 3",
            "(Field a : int = (Match match b (Suite : (Arm case 1 if c => 2) \
             (Arm case _ => (Closure x => 3)))))",
        ),
        (
            "return match b:\n    case _ => 3",
            "(Return return (Match match b (Suite : (Arm case _ => 3))))",
        ),
        (
            "f = async move fn(a, b: int) -> int:\n    return a",
            "(Assignment f = (Function async move fn (Parameters ( (Parameter a) , \
             (Parameter b : int) )) -> int (Suite : (Return return a))))",
        ),
        (
            "Row(gap=1):\n    Text(\"a\")",
            "(Builder (Chain Row (Arguments ( (Argument gap = 1) ))) (Suite : \
             (Expression (Chain Text (Arguments ( \"a\" ))))))",
        ),
        (
            "a = ui.Row[int]():\n    pass",
            "(Assignment a = (Builder (Chain ui (Member . Row) (Brackets [ int ]) \
             (Arguments ( ))) (Suite : (Pass pass))))",
        ),
    ]);
}

#[test]
fn a_block_belongs_to_the_nearest_word() {
    // Not a declarative block of ready().
    assert_eq!(
        statement("if ready():\n    pass"),
        "(If if (Chain ready (Arguments ( ))) (Suite : (Pass pass)))"
    );
}

#[test]
fn declarations_stay_outside_of_functions() {
    assert_eq!(problems_inside("import a"), ["M1012 2:5-2:11"]);
    assert_eq!(problems_inside("$[ a ]$\nx = 1"), ["M1012 2:5-2:12"]);
}
