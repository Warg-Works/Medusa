//! The target policy of `main` is read the same on one line and on several (1.1, Appendix A).
//! @spec FR-1

mod support;

use support::{outline, problems};

#[test]
fn a_policy_can_stand_on_several_lines() {
    for policy in ["cpu", "gpu", "hybrid"] {
        let expected = outline(&format!("fn main(target={policy}):\n    pass\n"));
        assert_eq!(
            expected,
            format!("(Function fn main (Parameters ( target = {policy} )) (Suite : (Pass pass)))")
        );
        // A line break, an empty line or a comment in each gap between the brackets.
        for gap in [
            "\n",
            "\n\n        ",
            "  # note\n    ",
            "\n    # note\n",
            " #[ note ]# ",
        ] {
            let parts = ["fn main(", "target", "=", policy, "):\n    pass\n"];
            for at in 1..parts.len() {
                let text = format!("{}{gap}{}", parts[..at].concat(), parts[at..].concat());
                assert_eq!(outline(&text), expected, "{text}");
            }
            let text = parts.join(gap);
            assert_eq!(outline(&text), expected, "{text}");
        }
    }
}

#[test]
fn a_mistake_in_a_policy_is_marked_on_its_line() {
    for (text, expected) in [
        ("fn main(target=cpu,):\n    pass\n", "M1012 1:19-1:20"),
        (
            "fn main(\n    target=cpu,\n):\n    pass\n",
            "M1012 2:15-2:16",
        ),
        ("fn main(target=tpu):\n    pass\n", "M1012 1:16-1:19"),
        (
            "fn main(\n    target=tpu\n):\n    pass\n",
            "M1012 2:12-2:15",
        ),
    ] {
        assert_eq!(problems(text), [expected], "{text}");
    }
}

#[test]
fn only_main_has_a_policy_and_target_stays_a_name() {
    assert_eq!(
        problems("fn other(\n    target=cpu\n):\n    pass\n"),
        ["M1012 2:11-2:12"]
    );
    assert_eq!(
        outline("fn main(\n    target: int = 1\n):\n    pass\n"),
        "(Function fn main (Parameters ( (Parameter target : int = 1) )) (Suite : (Pass pass)))"
    );
}
