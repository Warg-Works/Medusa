//! M26.11.3: two types stay two in what the ownership checker reads: each operation has an ID
//! of its type beside the text for people.
//! @spec FR-3
mod semantics;
use check::{Recorded, TypeId};
use report::Source;
use semantics::FILE;
use std::collections::HashSet;

// `semantics` needs it, though this test reads the checker alone.
mod support;

fn operations(text: &str) -> Vec<Recorded> {
    let source = Source::new(FILE, text);
    let parsed = syntax::parse(&source);
    assert!(parsed.diagnostics.is_empty(), "invalid fixture: {text}");
    check::check(&source, &parsed).operations()
}

/// `A6` has under 1,024 bytes, and `L` and `R` differ only in their middle element, which the
/// shortened text does not show.
fn header() -> String {
    let mut header = String::from("alias A0 = int\n");
    for level in 1..=6 {
        let below = level - 1;
        header.push_str(&format!("alias A{level} = tuple[A{below}, A{below}]\n"));
    }
    header.push_str("alias L = tuple[A6, int, A6]\nalias R = tuple[A6, str, A6]\n");
    header
}

/// A function over `L` and one over `R` with the same body. Each kind of operation that has a
/// type is in it: declaration, assignment, read, write, call, loop and join.
const BODY: &str = "    x = a
    x = a
    _ = x
    y = g{N}(x)
    w = [x]
    w[0] = a
    for q in [x, a]:
        _ = q
    if c:
        z = a
    else:
        z = x
    _ = z
";

fn both() -> String {
    let mut source = header();
    for (name, ty) in [("l", "L"), ("r", "R")] {
        source.push_str(&format!("fn g{name}(a: {ty}) -> {ty} = a\n"));
        source.push_str(&format!("fn f{name}(a: {ty}, c: bool):\n"));
        source.push_str(&BODY.replace("{N}", name));
    }
    source
}

/// The operations in the body of one of the two functions, in order.
fn inside<'a>(operations: &'a [Recorded], source: &str, name: &str) -> Vec<&'a Recorded> {
    let start = source.find(&format!("fn f{name}(")).unwrap();
    let end = source[start + 3..]
        .find("\nfn ")
        .map_or(source.len(), |at| start + 3 + at);
    operations
        .iter()
        .filter(|o| (start..end).contains(&(o.range.start as usize)))
        .collect()
}

/// Whether the type holds `L` or `R`: every other type of the body is a plain scalar.
fn large(o: &Recorded) -> bool {
    let ty = o.ty.as_deref().unwrap_or_default();
    !matches!(ty, "bool" | "i64" | "str" | "")
}

#[test]
fn two_types_with_the_same_text_have_two_ids() {
    let source = both();
    let found = operations(&source);
    let (left, right) = (inside(&found, &source, "l"), inside(&found, &source, "r"));
    assert!(left.len() >= 10, "{left:?}");
    assert_eq!(left.len(), right.len());
    let kinds: HashSet<_> = left.iter().map(|o| o.kind).collect();
    for kind in ["declare", "assign", "evaluate", "write"] {
        assert!(kinds.contains(kind), "no {kind} in {kinds:?}");
    }
    let mut same_text = 0;
    for (l, r) in left.iter().zip(&right) {
        assert_eq!(l.kind, r.kind);
        assert_eq!(l.id.is_some(), l.ty.is_some(), "{l:?}");
        assert_eq!(r.id.is_some(), r.ty.is_some(), "{r:?}");
        if large(l) {
            assert_ne!(
                l.id,
                r.id,
                "{} of {:?}",
                l.kind,
                &source[l.range.start as usize..l.range.end as usize]
            );
            same_text += usize::from(l.ty == r.ty);
        } else {
            assert_eq!(l.id, r.id, "{l:?} and {r:?}");
        }
    }
    // The text alone tells the two apart in none of the long ones.
    assert!(same_text > 0, "{left:?}");
}

#[test]
fn equal_types_within_one_result_have_equal_ids() {
    let source = both();
    let found = operations(&source);
    for name in ["l", "r"] {
        let body = inside(&found, &source, name);
        let start = source.find(&format!("fn f{name}(")).unwrap();
        let at = |needle: &str| {
            let offset = start + source[start..].find(needle).unwrap();
            body.iter()
                .find(|o| o.range.start as usize == offset && o.kind == "declare")
                .unwrap_or_else(|| panic!("no declaration at {needle}: {body:?}"))
        };
        // `x`, `y` and `z` all have the type of `a`, however they got it.
        assert_eq!(at("x = a").id, at("y = g").id);
        assert_eq!(at("x = a").id, at("z = a").id);
        assert_ne!(at("x = a").id, at("w = [x]").id);
    }
}

/// The ID of the declaration of each of these names, in one program.
fn declared(source: &str, names: &[&str]) -> Vec<TypeId> {
    let found = operations(source);
    names
        .iter()
        .map(|name| {
            let at = source.find(&format!("    {name} = ")).unwrap() + 4;
            found
                .iter()
                .find(|o| o.range.start as usize == at)
                .unwrap_or_else(|| panic!("no operation for {name}: {found:?}"))
                .id
                .unwrap_or_else(|| panic!("no ID for {name}: {found:?}"))
        })
        .collect()
}

#[test]
fn an_alias_and_its_written_form_have_one_id() {
    let source = format!(
        "{}alias Ints = list[int]\nfn f(a: Ints, b: list[int], c: list[i64], d: L, e: tuple[A6, int, A6], i: int, j: i64, o: int?, p: option[int], q: list[int?], s: list[option[int]], t: str, u: list[str]):\n    xa = a\n    xb = b\n    xc = c\n    xd = d\n    xe = e\n    xi = i\n    xj = j\n    xo = o\n    xp = p\n    xq = q\n    xs = s\n    xt = t\n    xu = u\n",
        header()
    );
    let names = [
        "xa", "xb", "xc", "xd", "xe", "xi", "xj", "xo", "xp", "xq", "xs", "xt", "xu",
    ];
    let [a, b, c, d, e, i, j, o, _, q, _, t, u] =
        <[TypeId; 13]>::try_from(declared(&source, &names))
            .ok()
            .unwrap();
    assert_eq!(a, b);
    assert_eq!(a, c);
    assert_eq!(d, e);
    assert_eq!(i, j);
    let different: HashSet<TypeId> = [a, d, i, o, q, t, u].into_iter().collect();
    assert_eq!(different.len(), 7);
}

#[test]
fn an_operation_has_an_id_exactly_when_it_has_a_text() {
    for source in [
        "fn f(c: bool):\n    x = []\n    y = x[0]\n    x.append(1)\n",
        "fn f():\n    x = missing\n    y = x\n    z: int = \"a\"\n    k = z\n",
        "fn f(o: int?, s: str):\n    x = o ?? 1\n    y = s.upper()\n    z = map([1], q => q)\n",
        "fn f():\n    x = []\n    _ = x\n",
        "fn f(a: tensor[f32, (2,)]):\n    x = a + a\n    y = 0 to 3\n",
    ] {
        for o in operations(source) {
            assert_eq!(o.id.is_some(), o.ty.is_some(), "{o:?} in {source}");
        }
    }
}

fn copies<T: Copy + Eq + std::hash::Hash>() {}

#[test]
fn an_id_is_a_small_value() {
    copies::<TypeId>();
}
