//! `medusa check` finds no fault of grammar in what `medusa fmt` writes, also where a bracket takes no last comma.
//! @spec FR-1

mod support;

use std::fs;
use support::{Folder, diagnostics, run, text};

/// Formats a file, compares it, and expects no second change. `check` finds no fault of grammar
/// (M1000 to M1999) before or after, and the same other codes: names and later forms may be missing.
fn expect_layout(before: &str, after: &str) {
    let folder = Folder::new();
    let file = folder.path().join("main.dusa");
    let codes = |content: &str| {
        let output = run(&folder, &["check", "--json", "main.dusa"]);
        assert_eq!(fs::read_to_string(&file).unwrap(), content, "check");
        let exit = output.status.code().unwrap();
        let codes: Vec<String> = diagnostics(text(&output.stderr), exit)
            .iter()
            .map(|found| found["code"].as_str().unwrap().to_string())
            .collect();
        assert_eq!(
            exit,
            i32::from(!codes.is_empty()),
            "{codes:?} of\n{content}"
        );
        assert!(
            codes.iter().all(|code| !code.starts_with("M1")),
            "{codes:?} of\n{content}"
        );
        codes
    };
    fs::write(&file, before).unwrap();
    let first = codes(before);
    for command in [&["fmt", "main.dusa"][..], &["fmt", "--check", "main.dusa"]] {
        let output = run(&folder, command);
        let errors = text(&output.stderr);
        assert_eq!(fs::read_to_string(&file).unwrap(), after, "{command:?}");
        assert_eq!(errors, "", "{command:?} of\n{after}");
        assert_eq!(output.status.code(), Some(0), "{command:?} of\n{after}");
    }
    assert_eq!(codes(after), first, "check of\n{after}");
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
