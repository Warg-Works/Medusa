//! M26.10.2: a dictionary or a function type over 1,024 bytes gives its parts, as a shorter one.
//! @spec FR-3, NFR-2
mod every;
mod semantics;
mod support;
use every::{Cases, answer, function, within, words};
use semantics::accepts;

/// `A0 = int`, and `A1` to `A7` each a pair of the one before.
fn doubled() -> String {
    let mut header = String::from("alias A0 = int\n");
    for level in 1..=7 {
        let below = level - 1;
        header.push_str(&format!("alias A{level} = tuple[A{below}, A{below}]\n"));
    }
    header
}

/// Accepted without a message, and nothing is left to a later module.
fn clean(source: &str) {
    let found = answer(source);
    assert!(
        found.messages.is_empty() && found.undecided.is_empty(),
        "{:?} {:?}",
        found.messages,
        found.undecided
    );
    accepts(source);
}

/// One case for each line, which has to give this one message at its mark.
fn refused(cases: &mut Cases, header: &str, params: &str, lines: &[(&str, &str)]) {
    for (line, code) in lines {
        let source = format!("{header}{}", function(params, line));
        cases.case(format!("{line} with {params}"), || {
            within(&source, &[code]);
        });
    }
}

#[test]
fn a_dictionary_over_the_limit_takes_its_key_and_gives_its_value() {
    let header = doubled();
    let mut cases = Cases::default();
    // Written out, `dict[A5, A5]` has under 1,024 bytes: the control. The others have more,
    // and with `A7` so do the key and the value.
    for part in ["A5", "A6", "A7"] {
        let params = format!("d: dict[{part}, {part}], k: {part}");
        for source in [
            format!("{header}fn f({params}) -> {part} = d[k]\n"),
            format!("{header}{}", function(&params, "d[k] = k")),
            format!(
                "{header}{}",
                function(
                    &format!("k: {part}"),
                    &format!("m = {{k: k}}\nv: {part} = m[k]")
                )
            ),
        ] {
            cases.case(&source, || clean(&source));
        }
        // The message names the value as it does for an element of that type.
        cases.case(format!("d[k] of {params} is no int"), || {
            let read = |params: &str| {
                let source = format!("{header}{}", function(params, "«wrong: int = d[k]»"));
                words(&within(&source, &["M2030"]))
            };
            assert_eq!(read(&params), read(&format!("d: list[{part}], k: int")));
        });
        refused(
            &mut cases,
            &header,
            &params,
            &[
                ("«d[k] = 1»", "M2030"),
                ("_ = d[«1»]", "M2018"),
                ("_ = d[«k[0]»]", "M2018"),
                ("d[«1»] = k", "M2018"),
            ],
        );
        refused(
            &mut cases,
            &header,
            &format!("k: {part}"),
            &[
                ("m = {k: k}\n«wrong: int = m[k]»", "M2030"),
                ("m = {k: k}\n_ = m[«1»]", "M2018"),
            ],
        );
    }
    cases.finish();
}

#[test]
fn a_function_value_over_the_limit_takes_its_arguments_and_gives_its_result() {
    let header = doubled();
    let mut cases = Cases::default();
    // Written out, `fn(A4, A4) -> A4` has under 1,024 bytes: the control. The others have
    // more, and with `A7` so do the parameters and the result.
    for part in ["A4", "A6", "A7"] {
        let shape = format!("fn({part}, {part}) -> {part}");
        let params = format!("g: {shape}, x: {part}");
        for source in [
            format!("{header}fn f({params}) -> {part} = g(x, x)\n"),
            format!("{header}fn f(gs: list[{shape}], x: {part}) -> {part} = gs[0](x, x)\n"),
            // The type of `h` comes from a declaration, not from an annotation.
            format!(
                "{header}fn one(a: {part}, b: {part}) -> {part} = a\nfn f(x: {part}) -> {part}:\n    h = one\n    return h(x, x)\n"
            ),
        ] {
            cases.case(&source, || clean(&source));
        }
        refused(
            &mut cases,
            &header,
            &params,
            &[
                ("«wrong: int = g(x, x)»", "M2030"),
                ("_ = g(«1», x)", "M2025"),
                ("_ = g(x, «1»)", "M2025"),
                ("_ = g(x, «x[0]»)", "M2025"),
            ],
        );
    }
    // A literal argument takes the type of its parameter, here the third one of a long shape.
    for part in ["A4", "A6"] {
        let params = format!("g: fn({part}, {part}, u8) -> u8, x: {part}");
        let source = format!("{header}{}", function(&params, "v: u8 = g(x, x, 255)"));
        cases.case(&source, || clean(&source));
        refused(
            &mut cases,
            &header,
            &params,
            &[("_ = g(x, x, «300»)", "M2010")],
        );
    }
    cases.finish();
}
