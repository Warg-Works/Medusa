//! Combine syntax and semantic messages once without losing intact bodies.
//! @spec FR-1, FR-3, NFR-2
mod semantics;
mod support;
use semantics::{Example, FILE, body, observe, rejects, save};

use support::Folder;

#[test]
fn damaged_declarations_do_not_hide_earlier_or_later_errors() {
    let example = Example::new(
        "«$[ a ]$»\n\nfn before() -> int = «missing»\nfn damaged():\n    x = «)»\nfn after():\n    n = u8(255) «+» u8(1)\n",
    );
    let folder = Folder::new();
    save(&folder, &example.source);
    let (plain, values) = observe(&folder, &["check", FILE], 3, 1);
    let mut rest = plain.as_str();
    for (index, code) in ["M1014", "M2002", "M1011", "M2012"].iter().enumerate() {
        example.compare(&plain, &values[index], code, index, &[]);
        rest = rest.split_once(&format!("[{code}]")).unwrap().1;
    }
    assert_eq!(values[0]["severity"], "warning");
    rejects(
        "fn run():\n    x = «lost»\n    y = x.field\n    z = y + 1\n    print(z)\n",
        "M2002",
        &["lost"],
    );
}

#[test]
fn warning_only_still_succeeds() {
    let folder = Folder::new();
    let example = Example::new("«$[ a ]$»\n\nfn f():\n    pass\n");
    save(&folder, &example.source);
    let (plain, values) = observe(&folder, &["check", FILE], 0, 1);
    example.compare(&plain, &values[0], "M1014", 0, &[]);
}

#[test]
fn one_cap_per_severity_across_passes_with_full_totals() {
    let folder = Folder::new();
    let mut marked = String::new();
    for n in 0..102 {
        let value = if n % 2 == 0 { "«)»" } else { "«lost»" };
        marked.push_str(&format!("«$[ a ]$»\n\nfn f{n}():\n    x = {value}\n"));
    }
    let example = Example::new(&marked);
    save(&folder, &example.source);
    let (plain, values) = observe(&folder, &["check", FILE], 102, 102);
    for (i, value) in values.iter().enumerate() {
        let code = match i % 4 {
            0 | 2 => "M1014",
            1 => "M1011",
            _ => "M2002",
        };
        example.compare(&plain, value, code, i, &[]);
    }
    assert!(
        plain.contains("2 more errors") && plain.contains("2 more warnings"),
        "{plain}"
    );
}

#[test]
fn a_damaged_initializer_still_declares_its_name() {
    let values = "values = [10, 20, 30]\n";
    for (source, code) in [
        (
            body(&format!(
                "{values}whole = values[0 «to+»].copy()\nprint(len(whole))"
            )),
            "M1015",
        ),
        (
            body(&format!(
                "{values}whole: int = values[0 «to+»]\nprint(whole)\nnext = whole + 1"
            )),
            "M1015",
        ),
        (
            body("whole = (1 +«)»\nprint(whole)\nnext = whole + 1"),
            "M1012",
        ),
        (
            format!(
                "LIMIT = (1 +«)»\n{}",
                body("print(LIMIT)\nnext = LIMIT + 1")
            ),
            "M1012",
        ),
    ] {
        rejects(&source, code, &[]);
    }

    // A name that no line declares is still reported beside the damaged one.
    let example = Example::new(&body("whole = (1 +«)»\nprint(whole)\nprint(«other»)"));
    let folder = Folder::new();
    save(&folder, &example.source);
    let (plain, values) = observe(&folder, &["check", FILE], 2, 0);
    for (index, code) in ["M1012", "M2002"].iter().enumerate() {
        example.compare(&plain, &values[index], code, index, &[]);
    }
}
