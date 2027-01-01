//! M26.7.3: nesting is counted as 1.1 says. What stands in the innermost level is none of its
//! own, the right operand of a left associative operator is no level, and `??` counts like `**`.
//! @spec FR-1, NFR-2

mod support;

use support::problems;

/// The files of one test whose messages are not as expected. All are tried.
#[derive(Default)]
struct Wrong(Vec<String>);

impl Wrong {
    fn note(&mut self, name: &str, found: &[String]) {
        let codes: Vec<_> = found.iter().map(|line| line.split(' ').next()).collect();
        self.0.push(format!("{name}: {codes:?}"));
    }

    /// One M1013 for a file.
    fn too_deep(&mut self, name: &str, text: &str) {
        let found = problems(text);
        if found.len() != 1 || !found[0].starts_with("M1013 ") {
            self.note(&format!("{name} should be too deep"), &found);
        }
    }

    fn passes(&mut self, name: &str, text: &str) {
        let found = problems(text);
        if !found.is_empty() {
            self.note(&format!("{name} should pass"), &found);
        }
    }

    fn none(self) {
        assert!(
            self.0.is_empty(),
            "{} wrong:\n{}",
            self.0.len(),
            self.0.join("\n")
        );
    }
}

/// `count` pairs of parentheses around `middle`.
fn wrapped(count: usize, middle: &str) -> String {
    format!("X = {}{middle}{}\n", "(".repeat(count), ")".repeat(count))
}

#[test]
fn the_right_operand_of_a_left_associative_operator_is_no_level() {
    let mut wrong = Wrong::default();
    for operator in ["+", "-", "*", "/", "and", "or", "<<", "|", "@"] {
        let (two, three) = (
            format!("a {operator} b"),
            format!("a {operator} b {operator} c"),
        );
        wrong.passes(&format!("128 around {two}"), &wrapped(128, &two));
        wrong.passes(&format!("128 around {three}"), &wrapped(128, &three));
        wrong.too_deep(&format!("129 around {two}"), &wrapped(129, &two));
    }
    // The call is one level more.
    wrong.passes("127 around a + f()", &wrapped(127, "a + f()"));
    wrong.too_deep("128 around a + f()", &wrapped(128, "a + f()"));
    wrong.none();
}

#[test]
fn the_brackets_of_a_declaration_count() {
    let parameter = |count: usize| {
        format!(
            "fn f(a: {}int{}):\n    pass\n",
            "(".repeat(count),
            ")".repeat(count)
        )
    };
    let attribute = |count: usize| {
        format!(
            "@abc({}1{})\nfn f():\n    pass\n",
            "(".repeat(count),
            ")".repeat(count)
        )
    };
    let mut wrong = Wrong::default();
    wrong.passes("127 in a parameter list", &parameter(127));
    wrong.too_deep("128 in a parameter list", &parameter(128));
    wrong.passes("127 in an attribute", &attribute(127));
    wrong.too_deep("128 in an attribute", &attribute(128));
    wrong.none();
}

/// `a ?? a ?? ... ?? b` with `count` operators.
fn recovery(count: usize) -> String {
    format!("{}b", "a ?? ".repeat(count))
}

#[test]
fn each_recovery_operator_counts() {
    let mut wrong = Wrong::default();
    wrong.passes("128 operators", &format!("X = {}\n", recovery(128)));
    wrong.too_deep("129 operators", &format!("X = {}\n", recovery(129)));
    // Inside of a bracket the chain begins one level deeper. A type list reads its items in
    // the same way.
    for (before, after) in [
        ("X = (", ")"),
        ("X = a[", "]"),
        ("X = G[", "]"),
        ("alias A = G[", "]"),
    ] {
        wrong.passes(
            &format!("127 in {before}"),
            &format!("{before}{}{after}\n", recovery(127)),
        );
        wrong.too_deep(
            &format!("128 in {before}"),
            &format!("{before}{}{after}\n", recovery(128)),
        );
    }
    wrong.none();
}
