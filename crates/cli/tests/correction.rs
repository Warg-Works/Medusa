//! Follow the author from a rejected assignment to a quiet successful recheck.
//! @spec FR-1, FR-3, NFR-2
mod semantics;
mod support;
use semantics::{Example, FILE, observe, save, single, source_in};

use support::{Folder, expect_json, expect_text, run, text};

#[test]
fn correct_a_rejected_program() {
    let folder = Folder::new();
    let args = ["check", FILE];
    expect_text(&run(&folder, &args), "M8004", 2, &[FILE]);
    expect_json(
        &run(&folder, &["check", FILE, "--json"]),
        "M8004",
        2,
        &[FILE],
    );
    assert!(folder.names(".").is_empty());

    let bad = Example::new("fn main():\n    ‹NUM›: int = 7\n    «NUM» = f32(NUM)\n");
    save(&folder, &bad.source);
    let error = single(&folder, &args, &bad, "M2001", &["Cannot reassign NUM"]);
    assert_eq!(error["related"][0]["label"], "declared");
    assert_eq!(error["cause"], "NUM is a constant.");
    assert_eq!(
        error["help"][0]["message"],
        "Use a new variable for f32(NUM)."
    );
    let output = run(&folder, &args);
    assert_eq!(
        text(&output.stderr),
        "error[M2001]: Cannot reassign NUM\n  --> main.dusa:3:5\n   |\n 3 |     NUM = f32(NUM)\n   |     ^^^\n  declared  main.dusa:2:5  NUM: int = 7\n  cause: NUM is a constant.\n  help: Use a new variable for f32(NUM).\n"
    );
    let fixed = source_in(&folder).replace("NUM = f32(NUM)", "converted = f32(NUM)");
    save(&folder, &fixed);
    observe(&folder, &args, 0, 0);
    save(&folder, "");
    observe(&folder, &args, 0, 0);
}
