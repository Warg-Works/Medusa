//! TYP02 points to the constant being changed, including through its elements.
//! @spec FR-3, NFR-2
mod semantics;
mod support;
use semantics::{accepts, body, rejects};

#[test]
fn typ02_reading_and_converting_are_legal_but_replacement_is_not() {
    accepts(&body(
        "NUM: int = 7\nconverted = f32(NUM)\nprint(NUM, converted)",
    ));
    for rhs in ["f32(NUM)", "7", "NUM + 1"] {
        rejects(
            &body(&format!("‹NUM›: int = 7\n«NUM» = {rhs}")),
            "M2001",
            &["Cannot reassign NUM"],
        );
    }
    rejects(
        "‹LIMIT› = 3\nfn f():\n    «LIMIT» += 1\n",
        "M2001",
        &["LIMIT"],
    );
}

#[test]
fn the_constant_also_protects_its_contents() {
    rejects(
        &body("‹VALUES› = [1, 2]\n«VALUES»[0] = 3"),
        "M2001",
        &["VALUES"],
    );
    rejects(
        &body("‹VALUES› = [1, 2]\n«VALUES».append(3)"),
        "M2001",
        &["VALUES"],
    );
    accepts(&body("values = [1, 2]\nvalues[0] = 3\nvalues.append(3)"));
}
