//! The values with an empty list and the places that use them, for M26.19.1 and M26.19.2.
#![allow(dead_code)] // each test uses its own part

/// What the programs declare in front of the function.
pub const HEAD: &str = "record R:
    x: int
fn gi(a: int) -> int = a
fn gs(a: str) -> str = a
fn gb(a: bool):
    pass
";

const PARAMS: &str = "c: bool, n: int, s: str, d: list[int], dd: list[list[int]], t: tuple[int, str], m: dict[int, int]";

/// A value with one empty list. `§` in `ty` is the type of the list's items, and each
/// evidence is a statement about `v` with the type that it shows.
pub struct Value {
    pub literal: &'static str,
    pub ty: &'static str,
    pub evidence: &'static [(&'static str, &'static str)],
}

/// The last one has no evidence here: M26.19.3 settles it.
pub const VALUES: [Value; 5] = [
    Value {
        literal: "[]",
        ty: "list[§]",
        evidence: &[
            ("v.append(1)", "int"),
            ("v.append(\"a\")", "str"),
            ("v.append(d)", "list[int]"),
        ],
    },
    Value {
        literal: "[[]]",
        ty: "list[list[§]]",
        evidence: &[("v[0].append(1)", "int"), ("v[0].append(\"a\")", "str")],
    },
    Value {
        literal: "([], 1)",
        ty: "tuple[list[§], int]",
        evidence: &[("v[0].append(1)", "int"), ("v[0].append(\"a\")", "str")],
    },
    Value {
        literal: "{1: []}",
        ty: "dict[int, list[§]]",
        evidence: &[("v[1].append(1)", "int"), ("v[1].append(\"a\")", "str")],
    },
    Value {
        literal: "[([], 1)]",
        ty: "list[tuple[list[§], int]]",
        evidence: &[],
    },
];

/// Item types that are tried to find one that makes a program right.
pub const ITEMS: [&str; 16] = [
    "int",
    "str",
    "bool",
    "f32",
    "float",
    "char",
    "u8",
    "unit",
    "list[int]",
    "list[str]",
    "list[list[int]]",
    "tuple[int, str]",
    "set[int]",
    "dict[str, int]",
    "int?",
    "R",
];

/// Lines that use `v`, and the result type of the function that holds them.
pub const USES: [(&str, &str); 82] = [
    ("_ = v", ""),
    ("_ = v + v", ""),
    ("_ = v + 1", ""),
    ("_ = 1 + v", ""),
    ("_ = v @ v", ""),
    ("_ = v << 1", ""),
    ("_ = -v", ""),
    ("_ = ~v", ""),
    ("_ = not v", ""),
    ("_ = v and c", ""),
    ("_ = c and v", ""),
    ("_ = v or c", ""),
    ("_ = c or v", ""),
    ("_ = v == v", ""),
    ("_ = v < v", ""),
    ("_ = v == 1", ""),
    ("_ = v is None", ""),
    ("_ = 1 if v else 2", ""),
    ("_ = v if c else 1", ""),
    ("_ = 1 if c else v", ""),
    ("_ = v(1)", ""),
    ("_ = v()", ""),
    ("_ = v(d)", ""),
    ("_ = v[0]", ""),
    ("_ = v[0][0]", ""),
    ("_ = v[0].nope", ""),
    ("_ = v.nope", ""),
    ("_ = v.n", ""),
    ("_ = v.copy()", ""),
    ("_ = f32(v)", ""),
    ("_ = u8(v)", ""),
    ("_ = int(v)", ""),
    ("_ = str(v)", ""),
    ("_ = bool(v)", ""),
    ("_ = len(v)", ""),
    ("_ = len(v, v)", ""),
    ("_ = byte_len(v)", ""),
    ("_ = min(v, v)", ""),
    ("_ = min(1, v)", ""),
    ("_ = max(v, 1)", ""),
    ("_ = max(v)", ""),
    ("_ = sum(v)", ""),
    ("_ = v in [1]", ""),
    ("_ = 1 in v", ""),
    ("_ = v in d", ""),
    ("_ = v in m", ""),
    ("_ = d in v", ""),
    ("_ = [q for q in v]", ""),
    ("for q in v:\n    pass", ""),
    ("_ = [v, 1]", ""),
    ("_ = gi(v)", ""),
    ("_ = gs(v)", ""),
    ("gb(v)", ""),
    ("_ = gi(v, 1)", ""),
    ("_ = v ?? 1", ""),
    ("if v:\n    pass", ""),
    ("while v:\n    pass", ""),
    ("assert(v)", ""),
    ("panic(v)", ""),
    ("_ = s[v]", ""),
    ("_ = d[v]", ""),
    ("_ = t[v]", ""),
    ("_ = m[v]", ""),
    ("d[v] = 1", ""),
    ("_ = d[v to 2]", ""),
    ("_ = d[0 to v]", ""),
    ("_ = 0 to v", ""),
    ("_ = v to 3", ""),
    ("_ = [0 to 3 step v]", ""),
    ("_ = checked.add(v, 1)", ""),
    ("_ = checked.add(1, v)", ""),
    (
        "match n:\n    case 1:\n        _ = v\n    case _:\n        pass",
        "",
    ),
    ("_ = match n:\n    case 1 => v\n    case _ => 1", ""),
    ("x = loop:\n    break v\nk: int = x", ""),
    ("n = v", ""),
    ("n += v", ""),
    ("k: int = v", ""),
    ("k: str = v", ""),
    ("a, b, e = v", ""),
    ("v.append()", ""),
    ("return v", "int"),
    ("return v", "str"),
];

/// `first` declares `v`, then come the lines of the use and one of evidence.
pub fn program(first: &str, (lines, result): (&str, &str), evidence: &str) -> String {
    let arrow = if result.is_empty() {
        String::new()
    } else {
        format!(" -> {result}")
    };
    let mut source = format!("{HEAD}fn f({PARAMS}){arrow}:\n");
    for line in first.lines().chain(lines.lines()).chain(evidence.lines()) {
        source.push_str(&format!("    {line}\n"));
    }
    source
}
