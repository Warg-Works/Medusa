//! A value goes into a place of a later type without a message, and its module decides.
//! @spec FR-3, FR-54, NFR-2
mod findings;
mod places;
mod semantics;
mod support;
use findings::at;
use places::{later, waits_for};

const SMALL: &str = "type Small: int:\n    where 0 <= value < 10\n";

/// Each place that asks for an `int?`, with the value at `@`.
const OPTION: [&str; 10] = [
    "fn f():\n    x: int? = @\n",
    "fn f(y: int?):\n    x: int? = y\n    x = @\n",
    "fn g(x: int?):\n    pass\nfn f():\n    g(@)\n",
    "fn f() -> int? = @\n",
    "fn f() -> int?:\n    return @\n",
    "fn f():\n    x: list[int?] = [@]\n",
    "fn f():\n    x: tuple[int?, int] = (@, 2)\n",
    "fn f():\n    x: int? = loop:\n        break @\n",
    "fn f(y: int?):\n    x: int? = y\n    n = 0\n    x, n = @, 2\n",
    "fn f(x: int? = @):\n    pass\n",
];

#[test]
fn a_value_goes_into_every_place_of_an_option() {
    for place in OPTION {
        for value in ["1", "None"] {
            waits_for(&place.replace('@', value), &["M6"]);
        }
    }
    waits_for("fn f(c: bool) -> int? = 1 if c else 2\n", &["M6"]);
    waits_for("fn f() -> list[int?] = [1, None]\n", &["M6"]);
    waits_for("fn f() -> tuple[int?, int] = (1, 2)\n", &["M6"]);
    later("fn f():\n    x: int? = «1»\n", "M6");
}

#[test]
fn an_unrelated_value_stays_rejected_in_every_place() {
    for (source, code) in [
        ("fn f():\n    «x»: int? = \"a\"\n", "M2030"),
        (
            "fn f(y: int?):\n    x: int? = y\n    «x» = \"a\"\n",
            "M2030",
        ),
        (
            "fn g(x: int?):\n    pass\nfn f():\n    g(«\"a\"»)\n",
            "M2025",
        ),
        ("fn f() -> int? = «\"a\"»\n", "M2026"),
        ("fn f() -> int?:\n    return «\"a\"»\n", "M2026"),
        ("fn f():\n    x: list[int?] = [«\"a\"»]\n", "M2008"),
        ("fn f():\n    x: tuple[int?, int] = («\"a\"», 2)\n", "M2008"),
        (
            "fn f():\n    «x»: int? = loop:\n        break \"a\"\n",
            "M2030",
        ),
        (
            "fn f(y: int?):\n    x: int? = y\n    n = 0\n    «x», n = \"a\", 2\n",
            "M2030",
        ),
        ("fn f(x: int? = «\"a\"»):\n    pass\n", "M2023"),
    ] {
        at(source, &[code]);
    }
}

#[test]
fn an_option_goes_where_its_inner_type_is_asked_for() {
    waits_for(
        "fn f(o: int?) -> int:\n    if o is not None:\n        return o\n    return 0\n",
        &["M6"],
    );
    waits_for("fn f(o: int?):\n    x: int = o\n", &["M6"]);
    waits_for(
        "fn g(x: int):\n    pass\nfn f(o: int?):\n    g(o)\n",
        &["M6"],
    );
    at("fn f(o: str?) -> int:\n    return «o»\n", &["M2026"]);
}

#[test]
fn a_union_takes_its_members_and_gives_them_back() {
    waits_for("fn f():\n    x: int | str = 1\n", &["M6"]);
    waits_for(
        "fn g(x: int | str):\n    pass\nfn f():\n    g(\"a\")\n",
        &["M6"],
    );
    waits_for("fn f() -> int | str = 5\n", &["M6"]);
    waits_for("fn f(u: int | str):\n    x: int = u\n", &["M6"]);
    at(
        "fn g(x: int | u8):\n    pass\nfn f():\n    g(«\"a\"»)\n",
        &["M2025"],
    );
    at("fn f(u: int | str):\n    «x»: bool = u\n", &["M2030"]);
    at("fn f(a: list[int]):\n    «x»: list[int?] = a\n", &["M2030"]);
}

#[test]
fn a_refinement_and_its_base_go_into_each_other() {
    for line in [
        "fn g(x: int):\n    pass\nfn f(s: Small):\n    g(s)\n",
        "fn f(s: Small):\n    x: int = s\n",
        "fn f(s: Small) -> int = s\n",
        "fn f(n: int):\n    x: Small = n\n",
        "fn f():\n    x: Small = 5\n",
        "fn f() -> Small = 5\n",
        "fn g(s: Small):\n    pass\nfn f():\n    g(5)\n",
    ] {
        waits_for(&format!("{SMALL}{line}"), &["M6"]);
    }
    at(
        &format!("{SMALL}fn f():\n    «x»: Small = \"a\"\n"),
        &["M2030"],
    );
    at(
        &format!("{SMALL}fn f(s: Small):\n    «x»: str = s\n"),
        &["M2030"],
    );
}

#[test]
fn a_direct_literal_has_to_fit_the_inner_type_or_the_base() {
    let small = "type Small: u8:\n    where value < 10\n";
    for source in [
        "fn f():\n    x: u8? = «300»\n".to_owned(),
        "fn g(x: u8?):\n    pass\nfn f():\n    g(«300»)\n".to_owned(),
        "fn f() -> u8? = «300»\n".to_owned(),
        "fn f():\n    x: list[u8?] = [«300»]\n".to_owned(),
        "fn f():\n    x: int? = «99999999999999999999»\n".to_owned(),
        format!("{small}fn f():\n    x: Small = «300»\n"),
    ] {
        at(&source, &["M2010"]);
    }
    waits_for("fn f():\n    x: u8? = 255\n", &["M6"]);
}

#[test]
fn a_type_parameter_takes_only_a_literal_for_generics() {
    waits_for("fn f[T: Numeric]() -> T = 0\n", &["M7"]);
    waits_for("fn f[T: Numeric]():\n    x: T = 1\n", &["M7"]);
    at("fn f[T](a: T):\n    «x»: int = a\n", &["M2030"]);
    at(
        "fn g(x: int):\n    pass\nfn f[T](a: T):\n    g(«a»)\n",
        &["M2025"],
    );
    at("fn f[T](a: T) -> int = «a»\n", &["M2026"]);
}

#[test]
fn components_and_trait_objects_wait_for_traits() {
    waits_for(
        "trait T:\n    fn go()\n\ncomponent C implements T:\n    n: int\n    fn go():\n        pass\n\nfn g(t: dyn T):\n    pass\nfn f(c: C):\n    g(c)\n",
        &["M10"],
    );
}

#[test]
fn places_of_other_later_types_wait_for_the_same_module() {
    for (source, module) in [
        ("fn f(p: ptr[int]):\n    x: int = p\n", "M7"),
        ("fn f(s: shared[int]):\n    x: int = s\n", "M11"),
        ("fn f(a: atomic[int]):\n    x: int = a\n", "M14"),
        ("from lib import C\nfn f(c: C):\n    x: int = c\n", "M9"),
        ("from lib import C\nfn f():\n    x: C = 5\n", "M9"),
        (
            "fn g(a: tensor[f32, (4,)]):\n    pass\nfn f(t: tensor[f32, (8,)]):\n    g(t)\n",
            "M12",
        ),
    ] {
        waits_for(source, &[module]);
    }
    at("fn f(x: «Missing»):\n    y: int = x\n", &["M2002"]);
}
