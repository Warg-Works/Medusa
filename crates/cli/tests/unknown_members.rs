//! A member that a type does not have is reported at the member.
//! @spec FR-3, NFR-2
mod findings;
mod semantics;
mod support;
use findings::at;
use semantics::accepts;

#[test]
fn every_type_of_the_language_rejects_an_unknown_member() {
    for kind in [
        "int",
        "u8",
        "f32",
        "bool",
        "char",
        "unit",
        "str",
        "list[int]",
        "slice[int]",
        "array[int, 2]",
        "buffer[int]",
        "tuple[int, str]",
        "dict[str, int]",
        "set[int]",
        "int?",
        "result[int, str]",
        "fn(int) -> int",
        "Id",
    ] {
        let found = at(
            &format!("type Id = u8\nfn f(x: {kind}):\n    _ = x.«nope»\n    _ = x.«other»()\n"),
            &["M2009", "M2009"],
        );
        assert!(found[0].words().contains("nope"), "{kind}");
        assert!(found[1].words().contains("other"), "{kind}");
    }
}

#[test]
fn a_member_in_the_middle_of_a_chain_is_checked() {
    at(
        "fn f(xs: list[int], text: str):\n    _ = xs.copy().«nope»()\n    _ = len(xs).«nope»\n    _ = xs[0].«nope».other()\n    _ = text.copy().«nope»\n",
        &["M2009"; 4],
    );
}

#[test]
fn an_arithmetic_policy_has_only_its_operations() {
    at(
        "fn f(x: u8):\n    _ = wrapping.«nope»(x, 2)\n    _ = checked.«nope»(x, 2)\n    _ = saturating.«nope»(x, 2)\n",
        &["M2009"; 3],
    );
}

#[test]
fn the_names_of_the_library_are_known() {
    accepts(
        "fn less(a: int, b: int) -> bool = a < b\nfn double(n: int) -> int = n * 2\nfn lists(xs: list[int], ys: list[int]):\n    xs.sort()\n    xs.sort_by(less)\n    xs.append(1)\n    xs.insert(0, 1)\n    _ = xs.pop()\n    _ = xs.remove(0)\n    _ = xs.replace(0, 1)\n    xs.swap(0, 1)\n    xs.extend(ys)\n    xs.clear()\n    xs.reverse()\n    xs.reserve(1)\n    _ = xs.try_reserve(1)\n    _ = xs.copy()\n    _ = xs.is_empty()\n",
    );
    accepts(
        "fn texts(text: str, parts: list[str]):\n    _ = text.starts_with(\"a\")\n    _ = text.ends_with(\"a\")\n    _ = text.contains(\"a\")\n    _ = text.find(\"a\")\n    _ = text.byte_slice(0, 1)\n    _ = text.split(\",\")\n    _ = text.lines()\n    _ = text.strip()\n    _ = text.lower()\n    _ = text.upper()\n    _ = text.replace(\"a\", \"b\")\n    _ = text.join(parts)\n    _ = text.copy()\n    _ = text.is_empty()\n",
    );
    accepts(
        "fn maps(d: dict[str, int], s: set[int], t: set[int], sl: slice[int]):\n    _ = d.insert(\"a\", 1)\n    _ = d.remove(\"a\")\n    _ = d.keys()\n    _ = d.values()\n    _ = d.items()\n    d.clear()\n    _ = d.copy()\n    _ = s.add(1)\n    _ = s.remove(1)\n    _ = s.union(t)\n    _ = s.intersection(t)\n    _ = s.difference(t)\n    s.clear()\n    _ = sl.copy()\n    _ = sl.stride()\n",
    );
    accepts(
        "fn options(o: int?, r: result[int, str]):\n    _ = o.is_some()\n    _ = o.is_none()\n    _ = o.unwrap()\n    _ = o.ok_or(\"x\")\n    _ = r.is_ok()\n    _ = r.is_err()\n    _ = r.unwrap()\n    _ = r.ok()\n",
    );
    // Proof that the list is a list: a name of another type is unknown.
    at(
        "fn f(xs: list[int], text: str, o: int?):\n    _ = xs.«split»(\",\")\n    text.«append»(1)\n    o.«sort»()\n",
        &["M2009"; 3],
    );
}

#[test]
fn a_failed_receiver_gets_no_second_message() {
    at(
        "fn f():\n    _ = «missing».nope\n    _ = «absent».nope()\n",
        &["M2002", "M2002"],
    );
    at(
        "fn f():\n    x = «missing».step\n    x.nope()\n",
        &["M2002"],
    );
    at("fn f(x: int):\n    x.«nope».other()\n", &["M2009"]);
}
