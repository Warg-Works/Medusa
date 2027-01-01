//! Dev and release must report the same semantic failures and accept the same sources.
//! @spec FR-1, FR-3, FR-4, FR-54, NFR-2
mod semantics;
mod support;
use semantics::{Example, FILE, observe, rejects, save, single};

use serde_json::Value;
use std::path::Path;
use std::process::Command;
use support::{Folder, expect_json, expect_text, run, text};

#[test]
fn num01_and_name_errors_do_not_depend_on_the_profile_or_flag_order() {
    let folder = Folder::new();
    for (marked, code) in [
        ("fn main():\n    x = u8(255) «+» u8(1)\n", "M2012"),
        ("fn main():\n    x = «lost»\n", "M2002"),
        ("fn main():\n    ‹NUM› = 7\n    «NUM» = f32(NUM)\n", "M2001"),
    ] {
        let case = Example::new(marked);
        save(&folder, &case.source);
        let expected = single(&folder, &["check", FILE], &case, code, &[]);
        let plain = run(&folder, &["check", FILE]).stderr;
        for args in [["check", FILE, "--release"], ["check", "--release", FILE]] {
            assert_eq!(single(&folder, &args, &case, code, &[]), expected);
            assert_eq!(run(&folder, &args).stderr, plain);
        }
        for args in [
            ["check", "--json", "--release", FILE],
            ["check", "--release", "--json", FILE],
            ["check", FILE, "--json", "--release"],
            ["check", "--json", FILE, "--release"],
        ] {
            let result = run(&folder, &args);
            assert_eq!(result.status.code(), Some(1));
            assert!(result.stdout.is_empty());
            assert_eq!(
                support::diagnostics(text(&result.stderr), 1),
                std::slice::from_ref(&expected)
            );
        }
    }
}

#[test]
fn successful_checks_do_not_build_and_invalid_switches_are_invocation_errors() {
    let folder = Folder::new();
    save(&folder, "fn main():\n    x = u8(254) + u8(1)\n");
    for args in [
        &["check", FILE][..],
        &["check", "--release", FILE],
        &["check", FILE, "--release"],
    ] {
        observe(&folder, args, 0, 0);
    }
    for args in [
        &["check", FILE, "--release", "--release"][..],
        &["check", "--release", FILE, "--release"],
        &["--release", "check", FILE],
        &["fmt", FILE, "--release"],
    ] {
        expect_text(&run(&folder, args), "M8002", 2, &["--release"]);
        let mut json = args.to_vec();
        json.push("--json");
        expect_json(&run(&folder, &json), "M8002", 2, &["--release"]);
    }
    assert_eq!(folder.names("."), [FILE]);
}

#[test]
fn each_new_code_has_a_meaning_and_an_example_that_check_actually_emits() {
    // The build environment supplies Python's TOML reader. No new CLI dependency.
    let file = Path::new(env!("CARGO_MANIFEST_DIR")).join("../report/codes.toml");
    let output = Command::new("python3")
        .args([
            "-c",
            "import json,sys,tomllib; print(json.dumps(tomllib.load(sys.stdin.buffer)))",
        ])
        .stdin(std::fs::File::open(file).unwrap())
        .output()
        .unwrap();
    assert!(output.status.success(), "{}", text(&output.stderr));
    let catalog: Value = serde_json::from_slice(&output.stdout).unwrap();
    for (code, source) in [
        (
            "M2001",
            "fn main():\n    ‹NUM›: int = 7\n    «NUM» = f32(NUM)\n",
        ),
        ("M2002", "fn get() -> int = «total»\n"),
        ("M2003", "fn ‹f›():\n    pass\nfn «f»():\n    pass\n"),
        ("M2004", "alias ‹A› = «A»\n"),
        ("M2005", "«local» = 1\n"),
        ("M2006", "VALUES = «[1, 2]»\n"),
        ("M2007", "fn main():\n    «values» = []\n"),
        (
            "M2008",
            "fn main():\n    items = []\n    items.append(‹1›)\n    items.append(«True»)\n",
        ),
        (
            "M2009",
            "record Walk:\n    step: int\nfn read(w: Walk) -> int = w.«speed»\n",
        ),
        ("M2010", "fn main():\n    x: u8 = «256»\n"),
        (
            "M2011",
            "fn main():\n    ‹a›: i64 = 1\n    ‹b›: f32 = 2.0\n    c = a «+» b\n",
        ),
        ("M2012", "fn main():\n    x = u8(255) «+» u8(1)\n"),
        ("M2013", "fn main():\n    x = «u8»(256)\n"),
        ("M2014", "fn main():\n    x = 7 «/» 2\n"),
        ("M2015", "fn main():\n    x = 1 «//» 0\n"),
        ("M2016", "fn main():\n    x = u8(1) «<<» 8\n"),
        ("M2017", "fn main():\n    x = 2 «**» -1\n"),
        (
            "M2021",
            "fn main():\n    values = [1, 2]\n    ‹sum› = 0.0\n    result_value = «sum»(values)\n",
        ),
        ("M2022", "fn f(‹a›: int = 1, «b»: bool):\n    pass\n"),
        ("M2023", "fn f(‹n›: int = «True»):\n    pass\n"),
        (
            "M2024",
            "fn f(‹size›: int):\n    pass\nfn main():\n    «f»()\n",
        ),
        (
            "M2025",
            "fn f(‹x›: int):\n    pass\nfn main():\n    f(«True»)\n",
        ),
        ("M2026", "fn f() -> ‹int› = «True»\n"),
        ("M2030", "fn main():\n    ‹n› = 1\n    «n» = True\n"),
        (
            "M2031",
            "fn choose(flag: bool):\n    ‹num› = 7\n    «if» flag:\n        ‹num› = f32(num)\n",
        ),
        ("M2032", "fn main():\n    if «1»:\n        pass\n"),
        ("M2033", "fn main():\n    a = ‹1› if True else «False»\n"),
        ("M8005", "«@proc_macro»\nfn expand():\n    pass\n"),
        ("M8006", "«@vertx»\nfn example():\n    pass\n"),
    ] {
        let actual = rejects(source, code, &[]);
        assert!(
            !catalog[code]["meaning"]
                .as_str()
                .unwrap_or_default()
                .trim()
                .is_empty(),
            "{code}"
        );
        assert_eq!(catalog[code]["example"], actual["message"], "{code}");
    }
}
