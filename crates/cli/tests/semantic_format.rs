//! Formatting preserves rejected programs and recalculates semantic positions.
//! @spec FR-1, FR-3, NFR-2
mod semantics;
mod support;
use semantics::{Example, FILE, observe, save, single, source_in};

use support::{Folder, run, text};

#[test]
fn both_modes_use_syntax_only_and_check_uses_the_current_offsets() {
    let folder = Folder::new();
    let before = Example::new("fn main( ):\n    x=«missing»\n");
    let after = Example::new("fn main():\n    x = «missing»\n");
    save(&folder, &before.source);
    single(&folder, &["check", FILE], &before, "M2002", &["missing"]);
    let layout = Example::new("«fn main( ):»\n    x=missing\n");
    single(&folder, &["fmt", "--check", FILE], &layout, "M1019", &[]);
    for _ in 0..2 {
        let output = run(&folder, &["fmt", FILE]);
        assert!(output.status.success(), "{}", text(&output.stderr));
        assert!(output.stdout.is_empty() && output.stderr.is_empty());
        assert_eq!(source_in(&folder), after.source);
        observe(&folder, &["fmt", "--check", FILE], 0, 0);
        single(&folder, &["check", FILE], &after, "M2002", &["missing"]);
    }
}

#[test]
fn neither_mode_rewrites_malformed_input() {
    let folder = Folder::new();
    let broken = Example::new("X=1\nY = «(»\n");
    save(&folder, &broken.source);
    for args in [&["fmt", FILE][..], &["fmt", "--check", FILE]] {
        single(&folder, args, &broken, "M1011", &[]);
    }
}
