//! What `medusa fmt` writes is a file that `medusa check` accepts, also where a bracket takes no last comma.
//! @spec FR-1

mod support;

use std::fs;
use support::{Folder, run, text};

/// Checks a file, formats it, compares it, checks it again, and expects no second change.
fn expect_layout(before: &str, after: &str) {
    let folder = Folder::new();
    let file = folder.path().join("main.dusa");
    fs::write(&file, before).unwrap();
    for (command, content) in [
        (&["check", "main.dusa"][..], before),
        (&["fmt", "main.dusa"], after),
        (&["check", "main.dusa"], after),
        (&["fmt", "--check", "main.dusa"], after),
    ] {
        let output = run(&folder, command);
        let errors = text(&output.stderr);
        assert_eq!(fs::read_to_string(&file).unwrap(), content, "{command:?}");
        assert_eq!(errors, "", "{command:?} of\n{content}");
        assert_eq!(output.status.code(), Some(0), "{command:?} of\n{content}");
    }
}

#[test]
fn a_target_policy_gets_no_comma() {
    expect_layout(
        "fn main(target=cpu  # CPU-only example\n):\n    pass\n",
        "fn main(\n    target=cpu  # CPU-only example\n):\n    pass\n",
    );
    expect_layout(
        "fn main( # first\n  target = gpu\n  # last\n):\n    pass\n",
        "fn main(  # first\n    target=gpu\n    # last\n):\n    pass\n",
    );
    expect_layout(
        "fn main(\n    target=hybrid\n):\n    pass\n",
        "fn main(target=hybrid):\n    pass\n",
    );
    // Parameters of the same function do get one.
    expect_layout(
        "fn main(target: int  # note\n):\n    pass\n",
        "fn main(\n    target: int,  # note\n):\n    pass\n",
    );
}

#[test]
fn the_index_of_a_place_gets_no_comma() {
    expect_layout(
        "fn f():\n    on gpu[0  # note\n    ]:\n        pass\n",
        "fn f():\n    on gpu[\n        0  # note\n    ]:\n        pass\n",
    );
    expect_layout(
        "fn f():\n    launch g(a) on gpu[0  # note\n    ] grid=(1, 1, 1)\n",
        "fn f():\n    launch g(a) on gpu[\n        0  # note\n    ] grid=(1, 1, 1)\n",
    );
    expect_layout(
        "fn f():\n    parallel for i in xs on dev.all[0  # note\n    ]:\n        pass\n",
        "fn f():\n    parallel for i in xs on dev.all[\n        0  # note\n    ]:\n        pass\n",
    );
    // An index of a value does get one.
    expect_layout(
        "fn f():\n    x = a[0  # note\n    ]\n",
        "fn f():\n    x = a[\n        0,  # note\n    ]\n",
    );
}

#[test]
fn a_comment_brings_no_comma_into_the_other_brackets_without_one() {
    for (before, after) in [
        (
            "    launch g(a) on gpu grid=(1, 1, 1  # note\n    )\n",
            "    launch g(a) on gpu grid=(\n        1,\n        1,\n        1  # note\n    )\n",
        ),
        (
            "    parallel for i in xs reduce(sum, a.b, c  # note\n    ):\n        pass\n",
            "    parallel for i in xs reduce(\n        sum,\n        a.b,\n        c  # note\n    ):\n        pass\n",
        ),
        (
            "    x = (a  # note\n    )\n",
            "    x = (\n        a  # note\n    )\n",
        ),
        (
            "    x = [i for i in xs  # note\n    ]\n",
            "    x = [\n        i\n        for i in xs  # note\n    ]\n",
        ),
    ] {
        expect_layout(&format!("fn f():\n{before}"), &format!("fn f():\n{after}"));
    }
    expect_layout(
        "alias A = fn(int  # note\n) -> int\n",
        "alias A = fn(\n    int  # note\n) -> int\n",
    );
}
