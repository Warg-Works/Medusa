//! Every operator binds as the table of 1.9 says, and every form of an expression has its node.
//! @spec FR-1

mod support;

use support::{expression, problems, statement};

fn check(cases: &[(&str, &str)]) {
    for (text, outline) in cases {
        assert_eq!(expression(text), *outline, "{text}");
    }
}

#[test]
fn a_prefix_binds_weaker_than_a_power() {
    check(&[
        ("-2 ** 2", "(Prefix - (Binary 2 ** 2))"),
        ("(-2) ** 2", "(Binary (Paren ( (Prefix - 2) )) ** 2)"),
        ("2 ** 3 ** 4", "(Binary 2 ** (Binary 3 ** 4))"),
        ("2 ** -3 ** 4", "(Binary 2 ** (Prefix - (Binary 3 ** 4)))"),
        ("-a.b", "(Prefix - (Chain a (Member . b)))"),
        (
            "a[0] ** b()",
            "(Binary (Chain a (Brackets [ 0 ])) ** (Chain b (Arguments ( ))))",
        ),
    ]);
}

#[test]
fn binary_operators_of_one_rank_stand_in_one_node() {
    // They are read from the left. A long sum therefore does not make a deep tree.
    check(&[
        ("a - b + c", "(Binary a - b + c)"),
        ("a * b / c // d % e @ f", "(Binary a * b / c // d % e @ f)"),
        ("a + b * c", "(Binary a + (Binary b * c))"),
        ("a << b + c >> d", "(Binary a << (Binary b + c) >> d)"),
        (
            "a | b ^ c & d << e",
            "(Binary a | (Binary b ^ (Binary c & (Binary d << e))))",
        ),
        (
            "a or b and not c or d",
            "(Binary a or (Binary b and (Prefix not c)) or d)",
        ),
        ("a ?? b ?? c", "(Binary a ?? b ?? c)"),
        ("a ?? b or c", "(Binary a ?? (Binary b or c))"),
        ("-a * -b", "(Binary (Prefix - a) * (Prefix - b))"),
    ]);
}

#[test]
fn comparisons_chain() {
    check(&[
        ("0 <= x < n", "(Comparison 0 <= x < n)"),
        ("a == b != c > d >= e", "(Comparison a == b != c > d >= e)"),
        ("a is None", "(Comparison a is None)"),
        (
            "a is not b not in c in d",
            "(Comparison a is not b not in c in d)",
        ),
        ("not a == b", "(Prefix not (Comparison a == b))"),
        ("not not a", "(Prefix not (Prefix not a))"),
        ("a | b == c", "(Comparison (Binary a | b) == c)"),
    ]);
}

#[test]
fn a_range_stands_between_bits_and_comparison() {
    check(&[
        ("0 to 10", "(Range 0 to 10)"),
        ("0 to+ 10 step 2", "(Range 0 to+ 10 (Step step 2))"),
        (
            "len(xs) - 1 to+ 0 step -1",
            "(Range (Binary (Chain len (Arguments ( xs ))) - 1) to+ 0 (Step step (Prefix - 1)))",
        ),
        ("a | b to c", "(Range (Binary a | b) to c)"),
        ("x in 0 to 10", "(Comparison x in (Range 0 to 10))"),
        ("0 to (step)", "(Range 0 to (Paren ( step )))"),
        ("step + to_do", "(Binary step + to_do)"),
        (
            "x.to(device).step",
            "(Chain x (Member . to) (Arguments ( device )) (Member . step))",
        ),
    ]);
    assert_eq!(problems("X = 0 to 1 to 2\n"), ["M1018 1:12-1:14"]);
    assert_eq!(problems("X = 0 to\n"), ["M1012 1:9-1:9"]);
    assert_eq!(problems("X = 0 to+\n"), ["M1015 1:7-1:10"]);
}

#[test]
fn only_a_slice_omits_a_bound() {
    check(&[
        ("a[to]", "(Chain a (Brackets [ (Range to) ]))"),
        ("a[1 to]", "(Chain a (Brackets [ (Range 1 to) ]))"),
        ("a[to 1]", "(Chain a (Brackets [ (Range to 1) ]))"),
        ("a[to+ 1]", "(Chain a (Brackets [ (Range to+ 1) ]))"),
        (
            "a[to step -1]",
            "(Chain a (Brackets [ (Range to (Step step (Prefix - 1))) ]))",
        ),
        (
            "a[1 to step 2, to, 3]",
            "(Chain a (Brackets [ (Range 1 to (Step step 2)) , (Range to) , 3 ]))",
        ),
        ("a[]", "(Chain a (Brackets [ ]))"),
    ]);
    // An inclusive stop is always written.
    assert_eq!(problems("X = a[0 to+]\n"), ["M1015 1:9-1:12"]);
    assert_eq!(problems("X = a[to+ step 2]\n"), ["M1015 1:7-1:10"]);
    // A call and a list inside the brackets are no slice.
    assert_eq!(problems("X = a[f(1 to)]\n"), ["M1012 1:13-1:14"]);
    assert_eq!(problems("X = a[[1 to]]\n"), ["M1012 1:12-1:13"]);
}

#[test]
fn a_choice_reads_from_the_right() {
    check(&[
        (
            "a if b else c if d else e",
            "(Conditional a if b else (Conditional c if d else e))",
        ),
        (
            "a ?? b if c else d",
            "(Conditional (Binary a ?? b) if c else d)",
        ),
    ]);
    assert_eq!(problems("X = a if b\n"), ["M1012 1:11-1:11"]);
}

#[test]
fn what_follows_a_value_makes_a_chain() {
    check(&[
        (
            "a.b(c)[0]?.d?",
            "(Chain a (Member . b) (Arguments ( c )) (Brackets [ 0 ]) (Member ?. d) ?)",
        ),
        ("f()?", "(Chain f (Arguments ( )) ?)"),
        ("f()? ?", "(Chain f (Arguments ( )) ? ?)"),
        (
            "f(a, b=1, c = 2,)",
            "(Chain f (Arguments ( a , (Argument b = 1) , (Argument c = 2) , )))",
        ),
        ("\"a\".b", "(Chain \"a\" (Member . b))"),
        ("[1][0]", "(Chain (List [ 1 ]) (Brackets [ 0 ]))"),
        ("a\n", "a"),
    ]);
}

#[test]
fn collections_and_tuples() {
    check(&[
        ("()", "(Tuple ( ))"),
        ("(a)", "(Paren ( a ))"),
        ("(a,)", "(Tuple ( a , ))"),
        ("(a, b)", "(Tuple ( a , b ))"),
        ("[]", "(List [ ])"),
        ("[a, b,]", "(List [ a , b , ])"),
        ("{}", "(Dict { })"),
        ("{a}", "(Set { a })"),
        ("{a, b,}", "(Set { a , b , })"),
        ("{a: 1, b : 2,}", "(Dict { (Pair a : 1) , (Pair b : 2) , })"),
    ]);
}

#[test]
fn a_comprehension_is_a_generator_in_its_brackets() {
    check(&[
        (
            "[x ** 2 for x in 0 to 10 if x % 2 == 0]",
            "(List [ (Generator (Binary x ** 2) (Clause for x in (Range 0 to 10) \
             if (Comparison (Binary x % 2) == 0))) ])",
        ),
        (
            "{a for a in b for c in a if c if d}",
            "(Set { (Generator a (Clause for a in b) (Clause for c in a if c if d)) })",
        ),
        (
            "{k: v for (k, v) in a}",
            "(Dict { (Pair k : (Generator v (Clause for (Tuple ( k , v )) in a))) })",
        ),
        (
            "(x for x in a)",
            "(Paren ( (Generator x (Clause for x in a)) ))",
        ),
        (
            "f(x for x in a)",
            "(Chain f (Arguments ( (Generator x (Clause for x in a)) )))",
        ),
        (
            "[f(x) parallel for x in xs on gpu]",
            "(List [ (Generator (Chain f (Arguments ( x ))) \
             (Clause parallel for x in xs on (Path gpu))) ])",
        ),
        (
            "[x parallel for x in xs on dev.all[0]]",
            "(List [ (Generator x (Clause parallel for x in xs on \
             (Chain (Path dev . all) (Brackets [ 0 ])))) ])",
        ),
    ]);
}

#[test]
fn a_closure_takes_the_whole_expression() {
    check(&[
        ("x => x + 1", "(Closure x => (Binary x + 1))"),
        ("() => 1", "(Closure (Parameters ( )) => 1)"),
        (
            "(a, write b: int,) => a",
            "(Closure (Parameters ( (Parameter a) , (Parameter write b : int) , )) => a)",
        ),
        ("a => b => a", "(Closure a => (Closure b => a))"),
        (
            "async move (url: str) => await get(url)",
            "(Closure async move (Parameters ( (Parameter url : str) )) => \
             (Prefix await (Chain get (Arguments ( url )))))",
        ),
        (
            "f(x => x, 1)",
            "(Chain f (Arguments ( (Closure x => x) , 1 )))",
        ),
        ("(a)", "(Paren ( a ))"),
    ]);
}

#[test]
fn words_before_a_value() {
    check(&[
        ("shared [1, 2]", "(Prefix shared (List [ 1 , 2 ]))"),
        ("weak a", "(Prefix weak a)"),
        ("move a.b", "(Prefix move (Chain a (Member . b)))"),
        ("spawn f()", "(Prefix spawn (Chain f (Arguments ( ))))"),
        (
            "comptime f()",
            "(Prefix comptime (Chain f (Arguments ( ))))",
        ),
        ("borrow a", "(Prefix borrow a)"),
        ("borrow read a", "(Prefix borrow read a)"),
        (
            "borrow write a[0]",
            "(Prefix borrow write (Chain a (Brackets [ 0 ])))",
        ),
        ("await a ** b", "(Prefix await (Binary a ** b))"),
        ("read + write", "(Binary read + write)"),
    ]);
}

#[test]
fn types_stand_in_the_brackets_of_a_name() {
    check(&[
        (
            "tensor[f32, (N,)](x)",
            "(Chain tensor (Brackets [ f32 , (Tuple ( N , )) ]) (Arguments ( x )))",
        ),
        (
            "a[(rows: N, ?)]",
            "(Chain a (Brackets [ (Tuple ( (Dimension rows : N) , ? )) ]))",
        ),
        (
            "list[shared[Node]]()",
            "(Chain list (Brackets [ (Chain shared (Brackets [ Node ])) ]) (Arguments ( )))",
        ),
        ("a[int?]", "(Chain a (Brackets [ (Chain int ?) ]))"),
        ("a[int??]", "(Chain a (Brackets [ (Chain int ??) ]))"),
        ("a[x ?? y]", "(Chain a (Brackets [ (Binary x ?? y) ]))"),
        (
            "a[fn(int) -> int, K=dyn T]",
            "(Chain a (Brackets [ (FunctionType fn (Parameters ( int )) -> int) , \
             (Argument K = (DynType dyn T)) ]))",
        ),
        ("a[*Ts]", "(Chain a (Brackets [ (Pack * Ts) ]))"),
        ("a[write T]", "(Chain a (Brackets [ (Parameter write T) ]))"),
        ("a[write]", "(Chain a (Brackets [ write ]))"),
    ]);
}

#[test]
fn a_launch_names_place_and_grid() {
    assert_eq!(
        statement("launch scale(a, b) on gpu grid=(n, 1, 1)?"),
        "(Expression (Chain (Launch launch (Path scale) (Arguments ( a , b )) on (Path gpu) \
         grid = (Tuple ( n , 1 , 1 ))) ?))"
    );
    assert_eq!(problems("X = launch f() on gpu\n"), ["M1012 1:22-1:22"]);
}

#[test]
fn a_bracket_continues_the_line() {
    check(&[
        ("(a\n+ b)", "(Paren ( (Binary a + b) ))"),
        (
            "f(\n\n  a, # one\n#[ two ]#\nb)",
            "(Chain f (Arguments ( a , b )))",
        ),
    ]);
}
