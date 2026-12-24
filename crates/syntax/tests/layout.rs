//! `medusa fmt` prints one layout: spaces, indentation and empty lines (D-31).
//! @spec FR-1

mod formatting;
mod support;

use formatting::{formatted, formatted_inside};
use report::Source;
use std::ops::Range;
use support::{parsed, samples};
use syntax::{Element, Node, NodeKind, Tree, format, parse};

/// The text of every token except spaces, line ends and commas.
fn words(tree: &Tree) -> Vec<String> {
    tree.tokens()
        .map(|token| token.text().replace("\r\n", "\n").trim().to_string())
        .filter(|text| !text.is_empty() && text != ",")
        .collect()
}

#[test]
fn the_annotation_colon() {
    for field in ["id:u32", "id :u32", "id: u32", "id : u32"] {
        assert_eq!(
            formatted(&format!("record R:\n    {field}\n")),
            "record R:\n    id: u32\n"
        );
    }
}

#[test]
fn spaces_between_tokens() {
    for (text, expected) in [
        ("x=a+b*c", "x = a + b * c"),
        ("x  =  - a ** - 2", "x = -a ** -2"),
        ("x=not a and~b", "x = not a and ~b"),
        ("x=f ( a,b = 1 , c ) [ 0 ] . d", "x = f(a, b=1, c)[0].d"),
        ("x = a ?. b ?? c", "x = a?.b ?? c"),
        ("x = [ a , b ]", "x = [a, b]"),
        ("x = { a : 1 , b:2 }", "x = {a: 1, b: 2}"),
        ("x = ( a , )", "x = (a,)"),
        ("x = ( )", "x = ()"),
        ("x = shared[1, 2]", "x = shared [1, 2]"),
        ("x = list[shared [Node]]()", "x = list[shared[Node]]()"),
        (
            "x = tensor [ f32,( rows :N , ? ) ]( )",
            "x = tensor[f32, (rows: N, ?)]()",
        ),
        ("x = v[to step-1]", "x = v[to step -1]"),
        ("x = v[1 to,to+3]", "x = v[1 to, to+ 3]"),
        ("x = a.to+1", "x = a.to + 1"),
        ("x = (a:int,write b)=>a", "x = (a: int, write b) => a"),
        ("x = $\"{ a+b :.2f} {c}\"", "x = $\"{ a+b :.2f} {c}\""),
        ("x+=1", "x += 1"),
        ("a,b=b,a", "a, b = b, a"),
        (
            "launch f( a )on gpu grid = (1,1,1)",
            "launch f(a) on gpu grid=(1, 1, 1)",
        ),
        ("return  a", "return a"),
        ("x = borrow  write a", "x = borrow write a"),
        ("x = a is  not b", "x = a is not b"),
        // Without the space these would be other operators.
        ("x = f()? .g", "x = f()? .g"),
        ("x = f()? ?", "x = f()? ?"),
        ("x = a to +b", "x = a to +b"),
    ] {
        assert_eq!(formatted_inside(text), format!("{expected}\n"), "{text}");
    }
}

#[test]
fn spaces_in_headers() {
    for (text, expected) in [
        (
            "parallel for i in a on gpu [0] reduce( t,add,0 ) :",
            "parallel for i in a on gpu[0] reduce(t, add, 0):",
        ),
        ("if(a) :", "if (a):"),
        ("while a<b :", "while a < b:"),
        ("with f ()as g :", "with f() as g:"),
        ("on dev . gpu [ 0 ]:", "on dev.gpu[0]:"),
        ("checked  borrow :", "checked borrow:"),
        ("Row ( gap = 1 ) :", "Row(gap=1):"),
    ] {
        assert_eq!(
            formatted_inside(&format!("{text}\n    pass\n")),
            format!("{expected}\n    pass\n")
        );
    }
    assert_eq!(
        formatted_inside("x=match a :\n    case P( x=-1,y )|1 to+3 if(b)=>2\n"),
        "x = match a:\n    case P(x=-1, y) | 1 to+ 3 if (b) => 2\n"
    );
}

#[test]
fn spaces_in_declarations() {
    for (text, expected) in [
        (
            "public async fn f [ N :int=2,* Ts ]( a:int,/,* ,write b :T=1,* c:* Ts )->int ? = a",
            "public async fn f[N: int = 2, *Ts](a: int, /, *, write b: T = 1, *c: *Ts) -> int? = a",
        ),
        ("fn main( target = gpu )=1", "fn main(target=gpu) = 1"),
        (
            "extern \"C\" fn f(a:fn( int )->int)->i32",
            "extern \"C\" fn f(a: fn(int) -> int) -> i32",
        ),
        ("alias A=dyn B+C|D", "alias A = dyn B + C | D"),
        ("from a . b import C,D", "from a.b import C, D"),
        ("@ inline( always )\nX=1", "@inline(always)\nX = 1"),
        ("X=1 # one", "X = 1  # one"),
        ("X=1#one", "X = 1  #one"),
    ] {
        assert_eq!(
            formatted(&format!("{text}\n")),
            format!("{expected}\n"),
            "{text}"
        );
    }
}

#[test]
fn a_declaration_with_a_block_has_an_empty_line_around_it() {
    let text = "import a\nimport b\nX = 1\nfn a():\n    pass\n# of b\n$[ b ]$\n@test\nfn b():\n    pass\nY = 1\nfn c() = 1\nfn d() = 1\n";
    let expected = "import a\nimport b\nX = 1\n\nfn a():\n    pass\n\n# of b\n$[ b ]$\n@test\nfn b():\n    pass\n\nY = 1\nfn c() = 1\nfn d() = 1\n";
    assert_eq!(formatted(text), expected);
}

#[test]
fn at_most_one_empty_line_stays() {
    let text = "\n\nimport a\n\n\n\nX = 1\n\n\n\nfn a():\n\n\n    x = 1\n\n\n    y = 2\n    if x:\n        pass\n\n\n    else:\n\n        pass\n\n\n\n";
    let expected = "import a\n\nX = 1\n\nfn a():\n    x = 1\n\n    y = 2\n    if x:\n        pass\n    else:\n        pass\n";
    assert_eq!(formatted(text), expected);
    assert_eq!(formatted(""), "");
    assert_eq!(formatted("\n\n"), "");
}

#[test]
fn members_keep_their_empty_lines() {
    let text = "component C:\n    a: int\n\n    public:\n        fn f() = 1\n        fn g():\n            pass\n\n        fn h():\n            pass\n";
    assert_eq!(formatted(text), text);
}

#[test]
fn contracts_stand_on_their_own_lines() {
    assert_eq!(
        formatted("fn f() -> T where return borrows a,b where effects none:\n    pass\n"),
        "fn f() -> T\nwhere return borrows a, b\nwhere effects none:\n    pass\n"
    );
}

#[test]
fn a_line_ends_with_a_line_feed() {
    assert_eq!(
        formatted("fn a():\r\n    x = \"\"\"b\r\n  c\"\"\"  \r\n\r\n    pass"),
        "fn a():\n    x = \"\"\"b\n  c\"\"\"\n\n    pass\n"
    );
}

#[test]
fn names_strings_and_numbers_stay_as_written() {
    let text = "fn a():\n    x = 'a' + \"b\" + 0xFf + 1E5 + 1_0\n    x = \"\"\"\n        deep\n shallow\n\"\"\"\n";
    assert_eq!(formatted(text), text);
}

#[test]
fn a_tree_with_errors_is_refused() {
    assert!(format(&parsed("X = \n")).is_none());
    // A warning is no error.
    assert_eq!(formatted("$[ a ]$\n\nX=1\n"), "$[ a ]$\n\nX = 1\n");
}

/// Formatting changes spaces, line ends and commas before a closing bracket, nothing else.
#[test]
fn every_sample_keeps_its_tokens() {
    for (name, text) in samples() {
        let before = parse(&Source::new(&name, text.clone()));
        let once = formatted(&text);
        let after = parse(&Source::new(&name, once.clone()));
        assert_eq!(words(&before.tree), words(&after.tree), "{name}");
        assert!(!once.lines().any(|line| line.ends_with(' ')), "{name}");
        assert_eq!(formatted(&text.replace('\n', "\r\n")), once, "{name}");
    }
}

/// Where interpolated strings stand. Their text and fields stay as written.
fn strings(node: Node, out: &mut Vec<Range<u32>>) {
    if node.kind() == NodeKind::Interpolated {
        out.push(node.range());
        return;
    }
    for child in node.children() {
        if let Element::Node(child) = child {
            strings(child, out);
        }
    }
}

#[test]
fn the_layout_does_not_depend_on_the_spaces_before() {
    for (name, text) in samples() {
        let tree = parse(&Source::new(&name, text.clone())).tree;
        let mut kept = Vec::new();
        strings(tree.root(), &mut kept);
        let mut wide = String::new();
        let mut line_begins = true;
        for token in tree.tokens() {
            let start = token.range().start;
            wide += token.text();
            if token.text().starts_with(' ')
                && !line_begins
                && !kept.iter().any(|string| string.contains(&start))
            {
                wide += "   ";
            }
            line_begins = token.text().ends_with('\n') || (line_begins && token.text().is_empty());
        }
        assert_eq!(formatted(&wide), formatted(&text), "{name}");
    }
}

/// Expressions of every form inside each other, with spaces, line breaks and comments in between.
#[test]
fn any_mixture_of_expressions_keeps_its_tokens() {
    const FORMS: [&str; 24] = [
        "name",
        "1",
        "'text'",
        "a_longer_name.and_member",
        "( _ )",
        "( _ , )",
        "( _ , _ )",
        "[ _ , _ , _ ]",
        "{ _ : _ , _ : _ }",
        "{ _ }",
        "f( _ , b = _ )",
        "f( _ )[ _ ]? .c",
        "a[ _ to _ step _ ]",
        "a[ to , _ ]",
        "( _ + _ - _ )",
        "( _ * - _ )",
        "( _ if _ else _ )",
        "( _ and not _ or _ )",
        "( 1 < _ <= _ )",
        "[ _ for i in _ if _ ]",
        "( ( a , write b : int ) => _ )",
        "( await _ )",
        "( shared [ _ ] )",
        "( _ ?? _ )",
    ];
    // A fixed row of numbers, so that a failure comes again.
    let mut seed = 0x9e37_79b9_7f4a_7c15_u64;
    let mut next = |below: usize| {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        seed as usize % below
    };
    for _ in 0..5_000 {
        // Every "_" is a hole. Some get a form with more holes, the others a name or a number.
        let mut parts = vec!["(", "_", ",", "_", ")"];
        let mut forms = next(14);
        loop {
            let holes: Vec<usize> = (0..parts.len()).filter(|at| parts[*at] == "_").collect();
            if holes.is_empty() {
                break;
            }
            let form = FORMS[next(if forms > 0 { FORMS.len() } else { 4 })];
            forms = forms.saturating_sub(1);
            let hole = holes[next(holes.len())];
            parts.splice(hole..=hole, form.split(' '));
        }
        let mut spaced = String::from("X =");
        for part in parts {
            spaced += match next(30) {
                0 => "  # note\n ",
                1 => "\n\n   ",
                2 => " #[ note ]# ",
                _ => " ",
            };
            spaced += part;
        }
        // The first line has to reach the first bracket.
        let spaced = format!("X = ({})\n", &spaced[3..]);
        let before = parsed(&spaced);
        assert!(
            !before.has_errors(),
            "{:?} in\n{spaced}",
            support::problems(&spaced)
        );
        let once = formatted(&spaced);
        // A comment inside of an expression moves to the end of the line it lands on,
        // and two of them can become one there.
        let code = |tree: &Tree| -> Vec<String> {
            words(tree)
                .into_iter()
                .filter(|word| !word.starts_with('#'))
                .collect()
        };
        assert_eq!(
            code(&before.tree),
            code(&parsed(&once).tree),
            "{spaced}\nbecame\n{once}"
        );
        let notes = [&spaced, &once].map(|text| text.matches("note").count());
        assert_eq!(notes[0], notes[1], "{spaced}\nbecame\n{once}");
    }
}
