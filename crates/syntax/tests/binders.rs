//! `read`, `write`, `owned` and `copy` are names where nothing follows that they describe (Appendix A).
//! @spec FR-1

mod support;

use support::{expression, problems_inside, statement};

const WORDS: [&str; 4] = ["read", "write", "owned", "copy"];

#[test]
fn a_closure_parameter_can_have_the_name_of_an_access_word() {
    for word in WORDS {
        for (text, parameters) in [
            ("(@) => 1", "(Parameter @)"),
            ("(@,) => 1", "(Parameter @) ,"),
            ("(@, a) => 1", "(Parameter @) , (Parameter a)"),
            ("(a, @) => 1", "(Parameter a) , (Parameter @)"),
            ("(a, @,) => 1", "(Parameter a) , (Parameter @) ,"),
            ("(@: int, a) => 1", "(Parameter @ : int) , (Parameter a)"),
            // What follows can stand on the next line.
            ("(\n    @\n) => 1", "(Parameter @)"),
            (
                "(\n    @  # note\n    , a\n) => 1",
                "(Parameter @) , (Parameter a)",
            ),
        ] {
            let text = text.replace('@', word);
            let parameters = parameters.replace('@', word);
            assert_eq!(
                expression(&text),
                format!("(Closure (Parameters ( {parameters} )) => 1)"),
                "{text}"
            );
        }
    }
    assert_eq!(
        expression("(read, write) => read + write"),
        "(Closure (Parameters ( (Parameter read) , (Parameter write) )) => (Binary read + write))"
    );
}

#[test]
fn before_a_name_the_word_states_the_access() {
    for word in WORDS {
        for (text, parameters) in [
            ("(@ a) => 1", "(Parameter @ a)"),
            (
                "(@ a: int, b) => 1",
                "(Parameter @ a : int) , (Parameter b)",
            ),
            ("(\n    @\n    a\n) => 1", "(Parameter @ a)"),
            // The second one is the name.
            ("(@ @) => 1", "(Parameter @ @)"),
            (
                "(@ @: int, b) => 1",
                "(Parameter @ @ : int) , (Parameter b)",
            ),
        ] {
            let text = text.replace('@', word);
            let parameters = parameters.replace('@', word);
            assert_eq!(
                expression(&text),
                format!("(Closure (Parameters ( {parameters} )) => 1)"),
                "{text}"
            );
        }
        let text = format!("x = ({word} 1) => 1");
        let start = 11 + word.len();
        assert_eq!(
            problems_inside(&text),
            [format!("M1012 2:{start}-2:{}", start + 1)],
            "{text}"
        );
    }
}

#[test]
fn an_anonymous_function_reads_its_parameters_the_same_way() {
    for word in WORDS {
        assert_eq!(
            statement(&format!(
                "x = fn({word}, {word} a: int) -> int:\n    return a"
            )),
            format!(
                "(Assignment x = (Function fn (Parameters ( (Parameter {word}) , \
                 (Parameter {word} a : int) )) -> int (Suite : (Return return a))))"
            )
        );
    }
}

#[test]
fn an_index_can_begin_with_a_variable_named_write() {
    for (text, expected) in [
        ("a[write to n]", "(Range write to n)"),
        ("a[write to]", "(Range write to)"),
        ("a[write to+ n]", "(Range write to+ n)"),
        ("a[write is None]", "(Comparison write is None)"),
        ("a[write in b]", "(Comparison write in b)"),
        ("a[write not in b]", "(Comparison write not in b)"),
        ("a[write and b]", "(Binary write and b)"),
        ("a[write or b]", "(Binary write or b)"),
        ("a[write if b else c]", "(Conditional write if b else c)"),
        // Before a type it still states the access.
        ("a[write T]", "(Parameter write T)"),
        ("a[write dyn T]", "(Parameter write (DynType dyn T))"),
        (
            "a[write shared[T]]",
            "(Parameter write (Chain shared (Brackets [ T ])))",
        ),
    ] {
        assert_eq!(
            expression(text),
            format!("(Chain a (Brackets [ {expected} ]))"),
            "{text}"
        );
    }
}
