//! Known scalar values decide which operations fail and which blocks are checked.
//! @spec FR-4, NFR-2
mod semantics;
mod support;
use semantics::{Example, FILE, accepts, body, observe, rejects, save};
use support::Folder;

const MAX: &str = "9223372036854775807";
const TOO_BIG: &str = "9223372036854775807 + 1 exceeds the i64 maximum of 9223372036854775807";

/// Each condition has to be known with the given value, because the block that
/// it does not select holds a failing operation. The one failure after them all
/// shows that such an operation is reported where it is reached.
fn known(head: &str, facts: &[(&str, bool)]) {
    let mut source = format!("{head}fn main():\n");
    for (condition, truth) in facts {
        source.push_str(&format!("    if {condition}:\n"));
        if *truth {
            source.push_str("        ok = 1\n    else:\n");
        }
        source.push_str(&format!("        bad = {MAX} + 1\n"));
    }
    source.push_str(&format!("    last = {MAX} «+» 1\n"));
    rejects(&source, "M2012", &[TOO_BIG]);
}

/// This program has one integer result outside its type, at the marked operator.
fn overflows(marked: &str, words: &[&str]) {
    rejects(marked, "M2012", words);
}

#[test]
fn only_literals_and_constants_are_known_not_variables() {
    accepts(&body(&format!("x = {MAX}\ny = x + 1")));
    accepts(&body(&format!("x = {MAX}\nx += 1")));
    accepts(&body(&format!("x = {MAX}\nLAST = x\ny = LAST + 1")));
    accepts(&format!("fn f(n: int):\n    N = n\n    y = N + {MAX}\n"));
    accepts(&format!("fn f(n: int):\n    y = {MAX} + n\n"));

    for source in [
        body(&format!("y = {MAX} «+» 1")),
        format!("LAST = {MAX}\nfn main():\n    y = LAST «+» 1\n"),
        body(&format!("LAST = {MAX}\ny = LAST «+» 1")),
        format!("ONE = 1\nLAST = 9223372036854775806 + ONE\nfn main():\n    y = LAST «+» 1\n"),
        body(&format!(
            "ONE = 1\nLAST = 9223372036854775806 + ONE\ny = LAST «+» ONE"
        )),
    ] {
        let error = rejects(&source, "M2012", &[]);
        assert_eq!(error["message"], TOO_BIG);
    }
    // An unknown operand does not hide a failure among the known ones.
    overflows(
        &format!("fn f(n: int):\n    y = n + ({MAX} «+» 1)\n"),
        &[TOO_BIG],
    );
}

#[test]
fn integer_results_are_exact_at_the_width_of_their_type() {
    for (ty, a, op, b) in [
        ("u8", "255", "+", "1"),
        ("u8", "0", "-", "1"),
        ("i8", "-128", "-", "1"),
        ("i8", "64", "*", "2"),
        ("i16", "32767", "+", "1"),
        ("u32", "65536", "*", "65536"),
        ("i64", "-9223372036854775808", "-", "1"),
        ("u64", "18446744073709551615", "*", "18446744073709551615"),
        ("i128", "170141183460469231731687303715884105727", "+", "1"),
        ("i128", "-170141183460469231731687303715884105728", "-", "1"),
        ("u128", "340282366920938463463374607431768211455", "+", "1"),
        (
            "u128",
            "340282366920938463463374607431768211455",
            "*",
            "340282366920938463463374607431768211455",
        ),
    ] {
        overflows(
            &body(&format!("A: {ty} = {a}\nB: {ty} = {b}\nx = A «{op}» B")),
            &[a, b, ty],
        );
        // A literal beside the constant takes its type.
        overflows(
            &body(&format!("A: {ty} = {a}\nx = A «{op}» {b}")),
            &[a, b, ty],
        );
    }

    for (ty, value) in [
        ("i8", "-128"),
        ("i64", "-9223372036854775808"),
        ("i128", "-170141183460469231731687303715884105728"),
        ("u8", "1"),
        ("u128", "340282366920938463463374607431768211455"),
    ] {
        overflows(&body(&format!("A: {ty} = {value}\nx = «-»A")), &[ty]);
    }

    // The edges themselves are inside.
    accepts(&body(
        "A: u8 = 254\nB: i8 = -127\nC: i8 = -64\nD: i64 = -9223372036854775807\nE: u8 = 0\na = A + 1\nb = B - 1\nc = C * 2\nd = D - 1\ne = -E\nf = +A",
    ));
    known(
        "TOP: u128 = 340282366920938463463374607431768211454\nEND: u128 = 340282366920938463463374607431768211455\nLOW: i128 = -170141183460469231731687303715884105727\nBOTTOM: i128 = -170141183460469231731687303715884105728\nWIDE: u64 = 4294967295\nSQUARE: u64 = 18446744065119617025\n",
        &[
            ("TOP + 1 == END", true),
            ("END - 1 == TOP", true),
            ("END == TOP", false),
            ("LOW - 1 == BOTTOM", true),
            ("WIDE * WIDE == SQUARE", true),
        ],
    );
}

#[test]
fn a_failed_operation_has_no_value_to_fail_with_again() {
    for uses in [
        "x = (9223372036854775807 «+» 1) * 2 + 9223372036854775807",
        "x = -(9223372036854775807 «+» 1) - 9223372036854775807",
        "BAD = 9223372036854775807 «+» 1\ny = BAD + 1\nz = BAD * BAD\nw = -BAD",
        "BAD = 9223372036854775807 «+» 1\nif BAD > 0:\n    y = BAD + 1",
    ] {
        overflows(&body(uses), &[TOO_BIG]);
    }
    overflows(
        &format!("BAD = {MAX} «+» 1\nNEXT = BAD + {MAX}\nfn main():\n    x = NEXT * {MAX}\n"),
        &[TOO_BIG],
    );
    overflows(
        &body("A: i8 = 127\nx = (A «+» 1) - 1"),
        &["127 + 1 exceeds the i8 maximum of 127"],
    );

    // Two failures that do not depend on each other are both reported.
    let example = Example::new(&body(&format!("x = {MAX} «+» 1\nA: u8 = 255\ny = A «+» 1")));
    let folder = Folder::new();
    save(&folder, &example.source);
    let (plain, values) = observe(&folder, &["check", FILE], 2, 0);
    for (index, value) in values.iter().enumerate() {
        example.compare(&plain, value, "M2012", index, &[]);
    }
    assert_eq!(values[0]["message"], TOO_BIG);
    assert_eq!(
        values[1]["message"],
        "255 + 1 exceeds the u8 maximum of 255"
    );
}

#[test]
fn an_expected_type_reaches_the_literals_inside_arithmetic() {
    accepts(&body(
        "x: u8 = 200 + 50\ny: u8 = +200 + 55\nz: i8 = -(64 + 63) - 1\nw: u16 = (200 + 100) * 2",
    ));
    for (lines, message) in [
        (
            "x: u8 = 200 «+» 100",
            "200 + 100 exceeds the u8 maximum of 255",
        ),
        (
            "x: u8 = (100 + 100) «+» 100",
            "200 + 100 exceeds the u8 maximum of 255",
        ),
        (
            "x: u8 = 1 + (200 «+» 100)",
            "200 + 100 exceeds the u8 maximum of 255",
        ),
        (
            "LIMIT: u8 = 200 «+» 100",
            "200 + 100 exceeds the u8 maximum of 255",
        ),
    ] {
        let error = rejects(&body(lines), "M2012", &[]);
        assert_eq!(error["message"], message);
    }
    overflows(&body("x: i8 = 64 «*» 2"), &["64", "2", "i8", "127"]);
    overflows(&body("x: u16 = 256 «*» 256"), &["256", "u16", "65535"]);
    overflows(
        "LIMIT: u8 = 200 «+» 100\nfn main():\n    x = LIMIT + 1\n",
        &["200 + 100 exceeds the u8 maximum of 255"],
    );
    overflows(
        &body("K: u8 = 200\nx = K «+» 56"),
        &["200 + 56 exceeds the u8 maximum of 255"],
    );
}

#[test]
fn operations_and_comparisons_give_known_values() {
    known(
        "TWO = 2\nSIX = TWO * 3\nON = TWO < SIX\nA: u8 = 200\nB: u8 = 7\nC: i8 = -100\nD: i8 = 7\nE: u64 = 18446744073709551615\nF: u64 = 1\n",
        &[
            ("SIX == 6", true),
            ("SIX == 7", false),
            ("2 + 3 * 4 == 14", true),
            ("(2 + 3) * 4 == 20", true),
            ("10 - 3 - 4 == 3", true),
            ("-(2 + 3) == -5", true),
            ("+5 == - -5", true),
            ("0xF_F + 0b1 + 0o7 == 263", true),
            ("1 == 1", true),
            ("1 == 2", false),
            ("1 != 2", true),
            ("1 != 1", false),
            ("1 < 2", true),
            ("1 < 1", false),
            ("2 < 1", false),
            ("1 <= 1", true),
            ("1 <= 2", true),
            ("2 <= 1", false),
            ("2 > 1", true),
            ("1 > 1", false),
            ("1 > 2", false),
            ("1 >= 1", true),
            ("2 >= 1", true),
            ("1 >= 2", false),
            ("A > B", true),
            ("A < B", false),
            ("C < D", true),
            ("C >= D", false),
            ("E > F", true),
            ("E <= F", false),
            ("True", true),
            ("False", false),
            ("ON", true),
            ("not ON", false),
            ("True == True", true),
            ("True == False", false),
            ("True != False", true),
            ("not True", false),
            ("not False", true),
            ("not not True", true),
            ("True and True", true),
            ("True and False", false),
            ("False and True", false),
            ("False and False", false),
            ("True or True", true),
            ("True or False", true),
            ("False or True", true),
            ("False or False", false),
            ("not (1 > 2) and (SIX == 6 or False)", true),
        ],
    );
}

#[test]
fn operands_of_different_types_are_computed_in_their_common_type() {
    known(
        "A: i8 = 127\nB: i16 = 1\nC: u8 = 200\nD: i8 = 100\nSUM: i16 = 128\nBOTH: i16 = 300\n",
        &[
            ("A + B == SUM", true),
            ("B + A == SUM", true),
            ("C + D == BOTH", true),
            ("C + D != BOTH", false),
        ],
    );
    overflows(
        &body("A: u8 = 255\nB: i8 = 127\nC: i16 = 32767\nx = A + B\ny = C «+» B"),
        &["32767 + 127 exceeds the i16 maximum of 32767"],
    );
}

#[test]
fn floating_results_round_once_in_their_own_type() {
    known(
        "A: f32 = 16777216.0\nB: f32 = 0.1\nC: f32 = 0.2\nD: f32 = 0.3\nE: f16 = 2048.0\nF: f16 = 2052.0\nG: bf16 = 256.0\nH: bf16 = 260.0\nI: f32 = 1.0\nJ: f32 = 3.0\nK: f32 = 0.33333334\n",
        &[
            // Ties go to even, after each operation.
            ("A + 1.0 == A", true),
            ("A + 1.0 + 1.0 == A", true),
            ("B + C == D", true),
            ("E + 1.0 == E", true),
            ("E + 3.0 == F", true),
            ("G + 1.0 == G", true),
            ("G + 3.0 == H", true),
            ("I / J == K", true),
            ("9007199254740992.0 + 1.0 == 9007199254740992.0", true),
            ("0.1 + 0.2 == 0.3", false),
            ("0.1 * 3.0 == 0.3", false),
            ("1.0 - 0.9 == 0.1", false),
            ("1.0 / 3.0 * 3.0 == 1.0", true),
        ],
    );
}

#[test]
fn infinities_nan_and_signed_zeros_follow_ieee_754() {
    known(
        "UP = 1.0 / 0.0\nDOWN = -1.0 / 0.0\nUNDEFINED = 0.0 / 0.0\nMINUS = -0.0\nHUGE = 1e308\nONE: f32 = 1.0\nZERO: f32 = 0.0\nFAR = ONE / ZERO\nWIDE: f32 = 3e38\n",
        &[
            ("UP == UP", true),
            ("UP > 1.7976931348623157e308", true),
            ("DOWN < -1.7976931348623157e308", true),
            ("DOWN == -UP", true),
            ("HUGE * 10.0 == UP", true),
            ("HUGE + HUGE == UP", true),
            ("WIDE + WIDE == FAR", true),
            ("UNDEFINED == UNDEFINED", false),
            ("UNDEFINED != UNDEFINED", true),
            ("UNDEFINED < 1.0", false),
            ("UNDEFINED > 1.0", false),
            ("UNDEFINED <= UNDEFINED", false),
            ("UNDEFINED >= UNDEFINED", false),
            ("UP - UP == UP - UP", false),
            ("MINUS == 0.0", true),
            ("MINUS < 0.0", false),
            ("1.0 / MINUS == DOWN", true),
            ("1.0 / +MINUS == DOWN", true),
            ("1.0 / -MINUS == UP", true),
            ("1.0 / (-1.0 * 0.0) == DOWN", true),
            ("1.0 / (0.0 - 0.0) == UP", true),
        ],
    );
}

#[test]
fn a_known_condition_excludes_the_blocks_that_it_does_not_select() {
    let fail = format!("bad = {MAX} + 1");
    for lines in [
        format!("if False:\n    {fail}"),
        format!("if True:\n    ok = 1\nelse:\n    {fail}"),
        format!("if True:\n    ok = 1\nelif False:\n    {fail}\nelse:\n    {fail}"),
        format!("if False:\n    {fail}\nelif True:\n    ok = 1\nelse:\n    {fail}"),
        format!("if False:\n    if True:\n        {fail}"),
        format!("if False:\n    LAST = {MAX}\n    bad = LAST + 1"),
        format!("while False:\n    {fail}"),
        format!("while 2 < 1:\n    {fail}"),
    ] {
        // The same failure is reported once the block is left again.
        overflows(&body(&format!("{lines}\nlast = {MAX} «+» 1")), &[TOO_BIG]);
    }

    let fail = format!("bad = {MAX} «+» 1");
    for lines in [
        format!("if True:\n    {fail}"),
        format!("if 1 < 2:\n    {fail}"),
        format!("if False:\n    ok = 1\nelse:\n    {fail}"),
        format!("if False:\n    ok = 1\nelif True:\n    {fail}"),
        format!("while True:\n    {fail}"),
    ] {
        overflows(&body(&lines), &[TOO_BIG]);
    }

    // A variable or a parameter decides nothing.
    for lines in [
        format!("flag = False\nif flag:\n    {fail}"),
        format!("flag = True\nif flag:\n    ok = 1\nelse:\n    {fail}"),
        format!("flag = False\nwhile flag:\n    {fail}"),
    ] {
        overflows(&body(&lines), &[TOO_BIG]);
    }
    for lines in [
        format!("if flag:\n        {fail}"),
        format!("if flag:\n        ok = 1\n    else:\n        {fail}"),
        format!(
            "if flag:\n        ok = 1\n    elif False:\n        ok = 2\n    else:\n        {fail}"
        ),
        format!("while flag:\n        {fail}"),
        format!("if n == n:\n        ok = 1\n    else:\n        {fail}"),
        format!("if n * 0 != 0:\n        {fail}"),
        format!("if flag and True:\n        {fail}"),
        format!("if flag or False:\n        ok = 1\n    else:\n        {fail}"),
        format!("if not flag:\n        {fail}"),
    ] {
        overflows(
            &format!("fn f(flag: bool, n: int):\n    {lines}\n"),
            &[TOO_BIG],
        );
    }
    accepts(&format!(
        "fn f(flag: bool):\n    if flag:\n        ok = 1\n    elif False:\n        bad = {MAX} + 1\n"
    ));
}

#[test]
fn an_excluded_block_still_has_its_names_and_types_checked() {
    // The failing operation beside each mistake is not reported.
    let fail = format!("{MAX} + 1");
    for (lines, code) in [
        (
            format!("if False:\n    bad = {fail}\n    x = «missing» + 1"),
            "M2002",
        ),
        (
            format!("while False:\n    bad = {fail}\n    x = «missing»"),
            "M2002",
        ),
        (
            format!("if True:\n    ok = 1\nelse:\n    bad = {fail}\n    x = «missing»"),
            "M2002",
        ),
        (format!("x = False and {fail} > 0 and «missing»"), "M2002"),
        (format!("x = True or {fail} > 0 or «missing»"), "M2002"),
        (
            format!("if False:\n    bad = {fail}\n    x: u8 = «300»"),
            "M2010",
        ),
    ] {
        rejects(&body(&lines), code, &[]);
    }
    rejects(
        &format!(
            "fn f(‹a›: i64, ‹b›: f32):\n    if False:\n        bad = {fail}\n        c = a «+» b\n"
        ),
        "M2011",
        &["i64", "f32"],
    );
}

#[test]
fn a_known_left_operand_excludes_the_right_one() {
    let fail = format!("{MAX} + 1 > 0");
    for expression in [
        format!("False and {fail}"),
        format!("True or {fail}"),
        format!("1 > 2 and {fail}"),
        format!("not (1 > 2) or {fail}"),
        format!("False and True and {fail}"),
        format!("False or True or {fail}"),
    ] {
        overflows(
            &body(&format!("x = {expression}\nlast = {MAX} «+» 1")),
            &[TOO_BIG],
        );
    }

    let fail = format!("{MAX} «+» 1 > 0");
    for expression in [
        format!("True and {fail}"),
        format!("False or {fail}"),
        format!("{fail} or True"),
        format!("{fail} and False"),
    ] {
        overflows(&body(&format!("x = {expression}")), &[TOO_BIG]);
    }
    for operator in ["and", "or"] {
        overflows(
            &format!("fn f(flag: bool):\n    x = flag {operator} {fail}\n"),
            &[TOO_BIG],
        );
    }

    // A left operand that decides also decides the whole value, known or not.
    known(
        "",
        &[
            ("False and 9223372036854775807 + 1 > 0", false),
            ("True or 9223372036854775807 + 1 > 0", true),
        ],
    );
    overflows(
        &format!(
            "fn f(flag: bool):\n    if False and flag:\n        bad = {MAX} + 1\n    if True or flag:\n        ok = 1\n    else:\n        bad = {MAX} + 1\n    last = {MAX} «+» 1\n"
        ),
        &[TOO_BIG],
    );
}

#[test]
fn a_flat_expression_with_ten_thousand_operators_is_followed_to_its_end() {
    known(
        &format!("TOTAL = 1{}\n", " + 1".repeat(10000)),
        &[("TOTAL == 10001", true), ("TOTAL == 10000", false)],
    );
    known(
        "",
        &[
            (&format!("True{}", " and True".repeat(10000)), true),
            (&format!("False{}", " or False".repeat(10000)), false),
        ],
    );
    // The last of the 10,000 additions is the first one past the maximum.
    overflows(
        &body(&format!(
            "x = 9223372036854765808{} «+» 1",
            " + 1".repeat(9999)
        )),
        &[TOO_BIG],
    );
}
