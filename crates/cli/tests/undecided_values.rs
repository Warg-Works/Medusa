//! A value without a type decides nothing: no type, no default and no path.
//! @spec FR-3, FR-4, NFR-2
mod findings;
mod occurrences;
mod places;
mod semantics;
mod support;
use findings::{at, report};
use occurrences::types;
use places::waits_for;
use semantics::accepts;

const ID: &str = "fn id[T](x: T) -> T = x\n";

fn body(lines: &str) -> String {
    let mut source = format!("{ID}fn f(c: bool, y: i64, xs: list[i64]):\n");
    for line in lines.lines() {
        source.push_str(&format!("    {line}\n"));
    }
    source
}

#[test]
fn a_binding_of_an_undecided_value_stays_undecided() {
    types(&body("v = id(u8(1))\nv = 5\nz: u8 = v\n_ = «v»"), &[""]);
}

#[test]
fn a_literal_beside_an_undecided_value_gets_no_type() {
    let huge = "99999999999999999999";
    for line in [
        "_ = id(u128(1)) + «@»",
        "_ = «@» - id(u128(1))",
        "_ = id(u128(1)) == «@»",
        "_ = «@» if c else id(u128(1))",
        "_ = id(u128(1)) if c else «@»",
        "_ = [id(u128(1)), «@»]",
        "_ = max(«@», id(u128(2)))",
    ] {
        types(&body(&line.replace('@', huge)), &[""]);
    }
    types(&body("_ = max(«1», id(2))"), &[""]);
    types(&body("_ = id(1) + «1»"), &[""]);
}

#[test]
fn a_failure_among_the_known_operands_is_still_reported() {
    for line in [
        "_ = id(1) + (1 «//» 0)",
        "_ = [id(1), 1 «//» 0]",
        "_ = id(1) == 1 «//» 0",
        "_ = max(id(1), 1 «//» 0)",
    ] {
        at(&body(line), &["M2015"]);
    }
    accepts(&body("_ = id(1) + 99999999999999999999"));
}

#[test]
fn a_panic_of_an_open_message_ends_its_path_at_once() {
    accepts(&body(
        "x = []\nn = 1\nif c:\n    n = f32(n)\n    panic(x[0])\nx.append(\"a\")\nm: int = n",
    ));
    accepts(
        "fn f(c: bool) -> int:\n    x = []\n    if c:\n        panic(x[0])\n    else:\n        x.append(\"a\")\n        return 1\n",
    );
    accepts(
        "fn f(c: bool) -> int:\n    x = []\n    if c:\n        x.append(\"a\")\n        return 1\n    panic(x[0])\n",
    );
    accepts("fn f() -> int:\n    x = []\n    panic(x[0])\n    x.append(\"a\")\n");
    let found = report(
        "fn f(c: bool) -> int:\n    x = []\n    if c:\n        panic(x[0])\n    else:\n        x.append(1)\n        return 1\n",
        1,
    );
    assert_eq!((found[0].code(), found[0].at.as_str()), ("M2025", "x[0]"));
}

#[test]
fn a_rejected_call_of_panic_ends_nothing() {
    at("fn «f»() -> int:\n    panic(«1»)\n", &["M2026", "M2025"]);
}

#[test]
fn a_function_of_the_library_gives_its_type() {
    for call in [
        "wrapping.neg(y)",
        "wrapping.add(y, 1)",
        "wrapping.sub(y, 1)",
        "wrapping.mul(y, 2)",
        "saturating.add(y, 1)",
        "checked.pow(y, 2)",
        "checked.add(y, 1)",
        "ceil_div(y, 2)",
        "trunc_div(y, 2)",
        "rem(y, 2)",
        "byte_len(\"a\")",
        "len(xs)",
    ] {
        at(&body(&format!("«s»: str = {call}")), &["M2030"]);
    }
    accepts(&body("n: int = wrapping.neg(y)\nm: int = ceil_div(y, 2)"));
    types(
        &body("«a» = wrapping.neg(y)\n«b» = trunc_div(y, 2)"),
        &["i64", "i64"],
    );
}

#[test]
fn a_reduction_of_a_later_module_stays_undecided() {
    waits_for(&body("s: str = sum(xs, axis=0)"), &["M12"]);
    waits_for(&body("s: str = mean(xs)"), &["M8"]);
    waits_for(&body("s: str = median(xs)"), &["M8"]);
}
